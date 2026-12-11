"""Measure full FIDX refresh after one external edit to owned Windows NTFS files."""

import argparse
import hashlib
import os
from pathlib import Path
import runpy
import statistics
import time
from types import SimpleNamespace


real = SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name("Measure-FidxRealNtfs.py"))))
fixture, active, direct, fresh = real.fixture, real.active, real.direct, real.fresh
EDIT_PATH = "README.md"
EDIT_BYTES = b"\n<!-- ReflexCore owned NTFS refresh fixture -->\n"
OPERATIONS = {"metadata": "resume", "link_witness": "advance-changes"}


def measure_refresh(workspace, exe, store, operation, previous_bytes):
    target = active.generation_path(store, 2)
    with fresh.worker(workspace, exe, operation, store, 1) as attempt:
        attempt.await_watch(1)
        stage = attempt.checkpoint()
        fixture.require(not target.exists(), "A refresh was visible before the owner permit")
        permit_ms = (time.perf_counter() - attempt.started) * 1000
        attempt.permit(stage)
        result = attempt.finish(timeout=30)
        receipt = result["result"]
        if result["exit"] != 0 or not receipt or receipt["generation"] != 2 or attempt.stage.exists():
            workspace.report["worker_rejection"] = {
                "operation": operation, "exit": result["exit"], "stderr": result["stderr"],
                "receipt_present": receipt is not None, "stage_remains": attempt.stage.exists(),
            }
            raise RuntimeError(f"{operation} did not publish exactly one new observation")
        active.remember_publication(workspace, target, stage)
    progress = [item for item in result["progress"] if item.get("phase") == "enumerating"]
    fixture.require(progress and all(progress[-1][field] == receipt[field]
                                     for field in ("files", "dirs", "skipped")),
                    "Refresh did not report complete traversal counters")
    fixture.require(result["peak_working_set_bytes"] and result["cpu_ms"] is not None,
                    "Refresh process counters are unavailable")
    return receipt, {
        "enumeration_ms": progress[-1]["elapsed_ms"],
        "enumerated_files": progress[-1]["files"],
        "enumerated_directories": progress[-1]["dirs"],
        "process_ms": round(result["elapsed_ms"], 3),
        "start_to_publish_permit_ms": round(permit_ms, 3),
        "publication_and_exit_ms": round(result["elapsed_ms"] - permit_ms, 3),
        "cpu_ms": round(result["cpu_ms"], 3),
        "peak_working_set_bytes": result["peak_working_set_bytes"],
        "private_commit_at_barrier_bytes": stage["private_commit_bytes"],
        "stage_allocation_bytes": stage["stage_bytes"],
        "scope_snapshot_allocation_at_barrier_bytes": previous_bytes + stage["stage_bytes"],
    }


def verify_active(workspace, exe, store, previous, current=None):
    value, _ = active.command(workspace, exe, "active", store, active.SCOPE)
    selected, predecessor = (current, previous) if current else (previous, None)
    comparison = {"complete": "complete", "partial": "limited_coverage"}[selected["coverage"]]
    fields = ("generation", "observed_utc_ms", "coverage")

    def observation(receipt):
        return {key: receipt[key] for key in fields} if receipt else None

    fixture.require(value["scope"] == active.SCOPE and Path(value["root"]) == workspace.source
                    and value["current"] == observation(selected) and value["previous"] == observation(predecessor)
                    and value["comparison"] == (comparison if current else "no_baseline"),
                    "A fresh active read opened the wrong scope, observation or coverage")


def metadata_rows(details):
    # These three fields are snapshot-local positions, not source metadata.
    positions = {"ordinal", "position", "parent_ordinal"}
    return {path: {key: value for key, value in row.items() if key not in positions}
            for path, row in details.items()}


def readback(workspace, exe, store, prior, receipt, current_oracle, excluded, root_id, witnesses,
             identity, modified_ms):
    target = active.generation_path(store, 2)
    details = {}
    check = real.verify_snapshot(target, receipt, workspace.source, root_id, current_oracle,
                                 excluded, witnesses, details)
    expected = prior["metadata"].copy()
    old = expected[EDIT_PATH]
    fixture.require(old["file_id"] == identity and old["modified_ms"] != modified_ms,
                    "Predecessor did not contain the exact unedited file")
    expected[EDIT_PATH] = old | {"size": current_oracle[EDIT_PATH]["bytes"], "modified_ms": modified_ms}
    actual = metadata_rows(details)
    changed = [path for path, row in actual.items() if row != expected[path]]
    if changed:
        workspace.report["readback_mismatch"] = {
            "paths": changed[:8], "count": len(changed),
            "details": {path: {"expected": expected[path], "actual": actual[path]} for path in changed[:8]},
        }
        raise RuntimeError("Published metadata disagreed with the one-edit oracle")
    fixture.require(direct.signature(active.generation_path(store, 1)) == prior["signature"],
                    "Refresh changed bytes or identity of the previous committed observation")
    verify_active(workspace, exe, store, prior["receipt"], receipt)
    return check


def compare(workspace, exe, group, baseline, oracle, excluded, root_id, original, original_stat, identity):
    order = tuple(OPERATIONS)
    if group % 2:
        order = order[::-1]
    stores = {arm: workspace.root / f"{arm}-{group}" for arm in order}
    previous = {}
    for arm, store in stores.items():
        workspace.report["trial"] = {"group": group, "arm": arm, "phase": "predecessor"}
        active.initialize(workspace, exe, workspace.source, store)
        receipt, _ = real.measure(workspace, exe, store, "advance", 0)
        first = active.generation_path(store, 1)
        details = {}
        snapshot = real.verify_snapshot(first, receipt, workspace.source, root_id, oracle, excluded,
                                        False, details)
        metadata = metadata_rows(details)
        fixture.require(metadata[EDIT_PATH]["file_id"] == identity
                        and metadata[EDIT_PATH]["modified_ms"] == baseline[EDIT_PATH][5] // 1_000_000,
                        "The predecessor did not report the independent file identity and write time")
        if previous:
            fixture.require(metadata == next(iter(previous.values()))["metadata"],
                            "Both arms must start from equivalent source observations")
        previous[arm] = {"receipt": receipt, "snapshot": snapshot, "metadata": metadata,
                         "signature": direct.signature(first)}

    target = workspace.source / EDIT_PATH
    workspace.report["trial"] = {"group": group, "phase": "owned_external_edit"}
    with fresh.worker(workspace, exe, "watch-check", stores[order[0]], 1) as watch:
        watch.await_watch(1)
        workspace.overwrite(target, original + EDIT_BYTES)
        # Separate the old and edited write times even when the workers run within the same tick.
        os.utime(fixture.long_path(target), ns=(original_stat.st_atime_ns, original_stat.st_mtime_ns + 2_000_000_000))
        witness = watch.finish()
        fresh.check_status(witness, 1, "needs_reconciliation", "events")
    current = fixture.source_witness(workspace.source)
    changed = {path for path in current.keys() | baseline.keys() if current.get(path) != baseline.get(path)}
    fixture.require(changed == {EDIT_PATH} and direct.file_identity(target, False)[1] == identity
                    and current[EDIT_PATH][0:4] == baseline[EDIT_PATH][0:4]
                    and current[EDIT_PATH][4] == len(original) + len(EDIT_BYTES)
                    and current[EDIT_PATH][6] == 1
                    and current[EDIT_PATH][-1] == hashlib.sha256(original + EDIT_BYTES).hexdigest(),
                    "External mutation did not change exactly one owned file in place")
    modified_ms = current[EDIT_PATH][5] // 1_000_000
    current_oracle = oracle | {EDIT_PATH: oracle[EDIT_PATH] | {"bytes": current[EDIT_PATH][4]}}

    for arm in order:
        store = stores[arm]
        verify_active(workspace, exe, store, previous[arm]["receipt"])
        fixture.require(not active.generation_path(store, 2).exists(),
                        "The change hint published a generation without reconciliation")
    results = {}
    for arm in order:
        workspace.report["trial"] = {"group": group, "arm": arm, "phase": "refresh"}
        store = stores[arm]
        prior = previous[arm]
        receipt, metrics = measure_refresh(workspace, exe, store, OPERATIONS[arm],
                                           prior["snapshot"]["allocated_bytes"])
        workspace.report["trial"]["phase"] = "readback"
        started = time.perf_counter()
        checked = readback(workspace, exe, store, prior, receipt, current_oracle, excluded, root_id,
                           arm == "link_witness", identity, modified_ms)
        metrics["verification_ms"] = round((time.perf_counter() - started) * 1000, 3)
        results[arm] = metrics | {key: checked[key] for key in ("logical_bytes", "allocated_bytes",
                                                                "witnessed_singletons")}
    fixture.require(fixture.source_witness(workspace.source) == current,
                    "The native workers changed source bytes, identity or metadata")
    for store in stores.values():
        real.clear_store(workspace, store)
    workspace.overwrite(target, original)
    os.utime(fixture.long_path(target), ns=(original_stat.st_atime_ns, original_stat.st_mtime_ns))
    fixture.require(fixture.entry_stat(target).st_mtime_ns == original_stat.st_mtime_ns
                    and direct.file_identity(target, False)[1] == identity
                    and fixture.sha256(target) == baseline[EDIT_PATH][-1],
                    "The disposable edit did not restore its starting contents, time and identity")
    return {"group": group, "order": list(order), "arms": results}


def summarize(groups):
    result = {}
    for field in groups[0]["arms"]["metadata"]:
        baseline = [group["arms"]["metadata"][field] for group in groups]
        witnesses = [group["arms"]["link_witness"][field] for group in groups]
        result[field] = {
            "metadata_median": round(statistics.median(baseline), 3),
            "link_witness_median": round(statistics.median(witnesses), 3),
            **real.paired_deltas(baseline, witnesses, "paired_delta"),
        }
    return result


def qualify(workspace, exe, args):
    started = time.perf_counter()
    corpus = real.corpus.stage(workspace, args.repository, args.revision, args.crate_cache, args.profile)
    materialization_ms = round((time.perf_counter() - started) * 1000, 3)
    baseline, oracle, counts = real.independent_source(workspace)
    fixture.require(all(counts[key] == corpus[key] for key in counts), "Independent corpus counts disagree")
    excluded = [path for path in real.EXCLUDED_VENDOR_ROOTS if path in oracle]
    oracle = {path: info for path, info in oracle.items()
              if not any(path == prefix or path.startswith(prefix + "/") for prefix in excluded)}
    root_id = direct.refresh.directory_identity(workspace.source)[1]
    target = workspace.source / EDIT_PATH
    fixture.require(EDIT_PATH in oracle and not oracle[EDIT_PATH]["directory"]
                    and oracle[EDIT_PATH]["links"] == 1 and oracle[EDIT_PATH]["bytes"] <= 1 << 20,
                    "The selected fixture file must be a small regular singleton")
    original, original_stat = target.read_bytes(), fixture.entry_stat(target)
    identity = direct.file_identity(target, False)[1]
    benchmark = {
        "corpus": corpus, "materialization_ms": materialization_ms, "expected_excluded_roots": excluded,
        "edit_path": EDIT_PATH, "added_content_bytes": len(EDIT_BYTES), "warmup_groups": 2, "samples": [],
        "cache": "fresh workers; filesystem cache not flushed after materialization or between groups",
        "scope_disk_boundary": "prior generation and exact stage at owner barrier; excludes control files and other stores",
    }
    workspace.report["benchmark"] = benchmark
    workspace.persist()
    for group in range(-2, args.pairs):
        sample = compare(workspace, exe, group, baseline, oracle, excluded, root_id, original, original_stat, identity)
        if group >= 0:
            benchmark["samples"].append(sample)
            workspace.persist()
    benchmark["summary"] = summarize(benchmark["samples"])
    fixture.require(fixture.source_witness(workspace.source) == baseline
                    and not list(fixture.nodes(workspace.profile)) and not workspace.db.exists(),
                    "Owned fixture source or isolated profile did not return to its initial state")
    workspace.report.pop("trial", None)
    workspace.report["source_unchanged_by_fidx"] = True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--sha256", required=True, help="Expected FIDX executable digest")
    parser.add_argument("--repository", required=True, type=Path)
    parser.add_argument("--revision", required=True, help="Exact public source commit to materialize")
    parser.add_argument("--profile", choices=("project", "project-deps"), default="project")
    parser.add_argument("--crate-cache", type=Path)
    parser.add_argument("--pairs", type=int, default=12, help="Even number of measured groups, from 2 to 24")
    args = parser.parse_args()
    exe = args.candidate.resolve(strict=True)
    digest = args.sha256.lower()
    fixture.require(os.name == "nt" and 2 <= args.pairs <= 24 and args.pairs % 2 == 0
                    and fixture.sha256(exe) == digest, "Use a pinned Windows executable and balanced pairs")
    workspace = fixture.Workspace()
    workspace.report.update(schema="reflexcore.file_intelligence.fidx_sparse_ntfs.v1",
                            binary_sha256=digest, harness_sha256=fixture.sha256(Path(__file__)))
    workspace.persist()
    print(f"Qualification receipt: {workspace.report_path}", flush=True)
    try:
        qualify(workspace, exe, args)
        fixture.require(fixture.sha256(exe) == digest, "Measured executable digest changed")
        workspace.report["status"] = "passed"
    except BaseException as error:
        workspace.report.update(status="failed", failure=dict(type=type(error).__name__, message=str(error)))
        raise
    finally:
        workspace.persist()
        try:
            fixture.owned_worker_shutdown(workspace)
            workspace.cleanup()
        except BaseException as error:
            workspace.report.update(status="failed", cleanup=dict(removed=False, reason=str(error),
                                                                    retained=str(workspace.root)))
            raise
        finally:
            workspace.persist()


if __name__ == "__main__":
    main()
