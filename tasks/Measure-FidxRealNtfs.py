"""Measure FIDX link observation on a real, materialized Windows NTFS source tree."""

import argparse
import hashlib
from itertools import permutations
import json
import os
from pathlib import Path
import runpy
import stat
import statistics
import struct
import time
from types import SimpleNamespace


fresh = SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name("Test-FidxFreshness.py"))))
active, fixture, native, direct = fresh.active, fresh.fixture, fresh.native, fresh.direct
corpus = SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name("FidxRealCorpus.py"))))

MODES = {"metadata": "resume", "baseline_link_witness": "advance-changes", "link_witness": "advance-changes"}
HEADER = 124
ROW = 52
ABSENT = 0xFFFF_FFFF
SINGLE_LINK = 1 << 31
DIRECTORY = 1 << 28
PARENT_MASK = DIRECTORY - 1
# These public SDK module names intersect ReflexCore's normal exclusion rule.
EXCLUDED_VENDOR_ROOTS = (
    "cargo-registry/windows-0.62.2/src/Windows/Security/Credentials",
    "cargo-registry/windows-0.62.2/src/Windows/Win32/Security/Credentials",
    "cargo-registry/windows-sys-0.61.2/src/Windows/Win32/Security/Credentials",
)


def u32(blob, offset):
    return struct.unpack_from("<I", blob, offset)[0]


def verify_snapshot(path, receipt, source, root_id, oracle, excluded, witnesses, details=None):
    """Independently verify and normalize the exact sealed observations."""
    data = path.read_bytes()
    magic = b"RCFIDX06" if witnesses else b"RCFIDX05"
    rows, directories, arena_size, _, _, key_size = struct.unpack_from("<6I", data, 24)
    row_start = HEADER + directories * 8 + rows * 4
    arena = row_start + rows * ROW
    end = arena + arena_size
    fixture.require(data[:8] == magic and end + key_size == len(data)
                    and hashlib.sha256(data[:92] + data[HEADER:]).digest() == data[92:HEADER]
                    and data[48:64].hex() == root_id and any(data[76:92])
                    and tuple(struct.unpack_from("<qq", data, 8)) == (active.SCOPE, receipt["generation"])
                    and struct.unpack_from("<q", data, 68)[0] == receipt["observed_utc_ms"]
                    and rows == receipt["rows"] and directories == receipt["dirs"]
                    and u32(data, 64) == {"complete": 1, "partial": 2}[receipt["coverage"]]
                    and Path(receipt["root"]) == source,
                    "Managed NTFS snapshot identity, layout or hash disagrees with the receipt")

    def text(offset):
        start = arena + offset
        fixture.require(arena <= start <= end - 4, "NTFS snapshot string exceeds the arena")
        length = u32(data, start)
        fixture.require(start + 4 + length <= end, "NTFS snapshot string exceeds the arena")
        return data[start + 4:start + 4 + length].decode("utf-8")

    locations = [text(u32(data, HEADER + index * 8)) for index in range(directories)]
    payload = bytearray(data[HEADER:])
    seen_paths = set()
    previous_key_end = 0
    witnessed = singletons = visible_files = 0
    for index in range(rows):
        offset = row_start + index * ROW
        name_offset = u32(data, offset + 32)
        file_id = u32(data, offset + 40)
        flags = u32(data, offset + 44)
        parent = flags & PARENT_MASK
        key_end = u32(data, row_start - rows * 4 + index * 4)
        fixture.require(parent < directories and previous_key_end <= key_end <= key_size,
                        "NTFS snapshot contains an invalid parent or folded key")
        name = (data[end + previous_key_end:end + key_end].decode("utf-8") if name_offset == ABSENT
                else text(name_offset))
        previous_key_end = key_end
        relative = (Path(locations[parent]) / name).as_posix()
        fixture.require(relative not in seen_paths and relative in oracle,
                        "NTFS snapshot reported an unexpected or duplicate source entry")
        seen_paths.add(relative)
        if details is not None:
            row_id, size, created, modified, _, extension, file_id, flags, attributes = struct.unpack_from(
                "<4q5I", data, offset)
            details[relative] = {
                "ordinal": row_id, "position": index, "parent_ordinal": parent, "size": size,
                "created_ms": created, "modified_ms": modified, "attributes": attributes,
                "metadata_flags": flags >> 28, "extension": text(extension),
                "file_id": None if file_id == ABSENT else text(file_id & ~SINGLE_LINK),
            }
        source_row = oracle[relative]
        is_directory = bool(flags & DIRECTORY)
        fixture.require(source_row["directory"] == is_directory, "NTFS row type disagrees with source")
        is_witnessed = file_id != ABSENT and bool(file_id & SINGLE_LINK)
        expected_witness = witnesses and not is_directory and source_row["links"] == 1
        fixture.require(is_witnessed == expected_witness,
                        f"Single-link evidence disagreed with independent readback for {relative}")
        if not is_directory:
            visible_files += 1
            singletons += source_row["links"] == 1
            fixture.require(bool(flags & (1 << 29))
                            and struct.unpack_from("<q", data, offset + 8)[0] == source_row["bytes"],
                            "NTFS row size disagrees with source")
        if is_witnessed:
            witnessed += 1
            struct.pack_into("<I", payload, offset - HEADER + 40, file_id & ~SINGLE_LINK)
    fixture.require(seen_paths == oracle.keys() and rows == len(oracle)
                    and visible_files == receipt["files"] and directories == rows - visible_files + 1
                    and previous_key_end == key_size and receipt["skipped"] == len(excluded)
                    and receipt["coverage"] == ("partial" if excluded else "complete"),
                    "NTFS observation did not match the independently expected path set and coverage")
    allocated = fixture.allocation_bytes(path)
    fixture.require(isinstance(allocated, int) and allocated >= 0,
                    "Windows did not provide snapshot allocation")
    return {
        "metadata_sha256": hashlib.sha256(payload).hexdigest(),
        "logical_bytes": len(data),
        "allocated_bytes": allocated,
        "independent_singletons": singletons,
        "witnessed_singletons": witnessed,
    }


def independent_source(workspace):
    basic = fixture.source_witness(workspace.source)
    oracle = {}
    counts = {"files": 0, "directories": 1, "logical_bytes": 0}
    for path, info in fixture.nodes(workspace.source):
        relative = path.relative_to(workspace.source).as_posix()
        fixture.require(not info.st_file_attributes & fixture.REPARSE, "Materialized corpus contains a reparse point")
        directory = stat.S_ISDIR(info.st_mode)
        oracle[relative] = {"directory": directory, "links": info.st_nlink, "bytes": info.st_size}
        counts["directories" if directory else "files"] += 1
        if not directory:
            counts["logical_bytes"] += info.st_size
    return basic, oracle, counts


def measure(workspace, exe, store, operation, expected):
    target = active.generation_path(store, expected + 1)
    with fresh.worker(workspace, exe, operation, store, expected) as attempt:
        if operation != "advance":
            attempt.await_watch(expected)
        stage = attempt.checkpoint()
        permit_at_ms = (time.perf_counter() - attempt.started) * 1000
        attempt.permit(stage)
        result = attempt.finish(timeout=30)
        terminal = result["result"] or {}
        stage_remains = attempt.stage.exists()
        if (result["exit"] != 0 or terminal.get("generation") != expected + 1 or stage_remains):
            workspace.report["worker_rejection"] = {
                "operation": operation, "store": store.name, "expected_generation": expected + 1,
                "exit": result["exit"], "terminal": terminal,
                "diagnostic": attempt.diagnostic[-4:], "stage_remains": stage_remains,
            }
            raise RuntimeError(f"{operation} did not publish exactly once")
        active.remember_publication(workspace, target, stage)
    elapsed = result["elapsed_ms"]
    scans = [item["elapsed_ms"] for item in result["progress"] if item.get("phase") == "enumerating"]
    fixture.require(scans and elapsed >= permit_at_ms and result["cpu_ms"] is not None
                    and result["peak_working_set_bytes"], "Missing native process measurement")
    metrics = {
        "enumeration_ms": scans[-1],
        "process_ms": round(elapsed, 3),
        "start_to_publish_permit_ms": round(permit_at_ms, 3),
        "publication_and_exit_ms": round(elapsed - permit_at_ms, 3),
        "cpu_ms": round(result["cpu_ms"], 3),
        "peak_working_set_bytes": result["peak_working_set_bytes"],
        "stage_private_commit_bytes": stage["private_commit_bytes"],
        "stage_live_working_set_bytes": stage["working_set_bytes"],
        "stage_page_faults": stage["page_faults"],
    }
    return result["result"], metrics


def clear_store(workspace, store):
    workspace.owned(store)
    fixture.require(fixture.identity(store, True) == workspace.directories[store],
                    "An owned benchmark store changed")
    for path in store.iterdir():
        workspace.delete(path)
    store.rmdir()
    del workspace.directories[store]


def arm_order(executables, index):
    arms = tuple(executables)
    if index < 0:
        start = index % len(arms)
        return arms[start:] + arms[:start]
    orders = tuple(permutations(arms))
    return orders[index % len(orders)]


def compare_pair(workspace, executables, index, root_id, oracle, excluded):
    order = arm_order(executables, index)
    seed_exe = executables.get("baseline_link_witness", executables["metadata"])
    stores = {mode: workspace.root / f"{mode}-{index}" for mode in order}
    initial = {}
    for mode in order:
        store = stores[mode]
        active.initialize(workspace, seed_exe, workspace.source, store)
        initial[mode], _ = measure(workspace, seed_exe, store, "advance", 0)

    results = {mode: measure(workspace, executables[mode], stores[mode], MODES[mode], 1) for mode in order}
    candidate = {}
    predecessor = {}
    receipts = {}
    for mode in order:
        store = stores[mode]
        receipt, metrics = results[mode]
        receipts[mode] = {key: receipt[key] for key in ("coverage", "rows", "files", "dirs", "skipped")}
        predecessor[mode] = verify_snapshot(active.generation_path(store, 1), initial[mode],
                                            workspace.source, root_id, oracle, excluded, False)
        slice_result = verify_snapshot(active.generation_path(store, 2), receipt, workspace.source,
                                       root_id, oracle, excluded, MODES[mode] == "advance-changes")
        if predecessor[mode]["metadata_sha256"] != slice_result["metadata_sha256"]:
            before, after = {}, {}
            verify_snapshot(active.generation_path(store, 1), initial[mode], workspace.source,
                            root_id, oracle, excluded, False, before)
            verify_snapshot(active.generation_path(store, 2), receipt, workspace.source,
                            root_id, oracle, excluded, MODES[mode] == "advance-changes", after)
            fields = {}
            examples = []
            for relative, old_row in before.items():
                changed = {key: [old, after[relative][key]] for key, old in old_row.items()
                           if old != after[relative][key]}
                if changed:
                    for key in changed:
                        fields[key] = fields.get(key, 0) + 1
                    if len(examples) < 8:
                        actual = fixture.entry_stat(workspace.source / relative)
                        examples.append({"relative": relative, "fields": changed,
                                         "readback_modified_ms": actual.st_mtime_ns // 1_000_000,
                                         "readback_created_ms": actual.st_birthtime_ns // 1_000_000,
                                         "readback_attributes": actual.st_file_attributes})
            workspace.report["snapshot_mismatch"] = {
                "pair": index, "arm": mode, "order": order,
                "predecessor_sha256": predecessor[mode]["metadata_sha256"],
                "current_sha256": slice_result["metadata_sha256"],
                "changed_fields": fields, "examples": examples,
            }
            raise RuntimeError("A refresh changed source metadata in the fixed-tree measurement")
        candidate[mode] = metrics | slice_result
    fixture.require(all(receipts[mode] == receipts["metadata"]
                        and predecessor[mode]["metadata_sha256"] == predecessor["metadata"]["metadata_sha256"]
                        and candidate[mode]["metadata_sha256"] == candidate["metadata"]["metadata_sha256"]
                        for mode in order),
                    "Arms did not see identical metadata or begin from equivalent v5 observations")
    for store in stores.values():
        clear_store(workspace, store)
    return {"pair": index, "order": list(order), "observation": receipts["metadata"], "arms": candidate}


def paired_deltas(reference, comparison, label):
    deltas = [b - a for a, b in zip(reference, comparison)]
    return {
        f"{label}_median": round(statistics.median(deltas), 3),
        f"{label}_minimum": round(min(deltas), 3),
        f"{label}_maximum": round(max(deltas), 3),
    }


def summarize(pairs):
    columns = ("enumeration_ms", "process_ms", "publication_and_exit_ms", "cpu_ms",
               "peak_working_set_bytes", "stage_private_commit_bytes", "logical_bytes", "allocated_bytes")
    result = {}
    for column in columns:
        baseline = [pair["arms"]["metadata"][column] for pair in pairs]
        probes = [pair["arms"]["link_witness"][column] for pair in pairs]
        summary = {
            "metadata_median": round(statistics.median(baseline), 3),
            "link_witness_median": round(statistics.median(probes), 3),
            **paired_deltas(baseline, probes, "paired_delta"),
        }
        if "baseline_link_witness" in pairs[0]["arms"]:
            previous = [pair["arms"]["baseline_link_witness"][column] for pair in pairs]
            summary["baseline_link_witness_median"] = round(statistics.median(previous), 3)
            summary.update(paired_deltas(previous, probes, "candidate_vs_baseline_delta"))
        result[column] = summary
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--sha256", required=True, help="Expected FIDX executable digest")
    parser.add_argument("--baseline", type=Path, help="Previous FIDX executable for a matched link-witness arm")
    parser.add_argument("--baseline-sha256", help="Expected baseline FIDX executable digest")
    parser.add_argument("--repository", required=True, type=Path)
    parser.add_argument("--revision", required=True, help="Exact public source commit to materialize")
    parser.add_argument("--profile", choices=("project", "project-deps"), default="project")
    parser.add_argument("--crate-cache", type=Path)
    parser.add_argument("--pairs", type=int, help="2–24 pairs; with a baseline, a multiple of six")
    args = parser.parse_args()
    if (args.baseline is None) != (args.baseline_sha256 is None):
        parser.error("--baseline and --baseline-sha256 must be supplied together")
    paired_with_baseline = args.baseline is not None
    pairs = args.pairs if args.pairs is not None else (18 if paired_with_baseline else 16)
    fixture.require(2 <= pairs <= 24 and (not paired_with_baseline or pairs % 6 == 0),
                    "Use 2–24 pairs, divisible by six for three-arm order balance")
    exe = args.candidate.resolve(strict=True)
    digest = args.sha256.lower()
    fixture.require(os.name == "nt" and fixture.sha256(exe) == digest, "Use a verified Windows executable")
    executables = {"metadata": exe}
    pinned = {exe: digest}
    if paired_with_baseline:
        previous = args.baseline.resolve(strict=True)
        previous_digest = args.baseline_sha256.lower()
        fixture.require(fixture.sha256(previous) == previous_digest, "Baseline Windows executable digest differed")
        executables["baseline_link_witness"] = previous
        pinned[previous] = previous_digest
    executables["link_witness"] = exe
    workspace = fixture.Workspace()
    version = 2 if paired_with_baseline else 1
    workspace.report.update(schema=f"reflexcore.file_intelligence.fidx_real_ntfs.v{version}", binary_sha256=digest,
                            harness_sha256=fixture.sha256(Path(__file__)))
    workspace.persist()
    print(f"Qualification receipt: {workspace.report_path}", flush=True)
    try:
        staging_started = time.perf_counter()
        provenance = corpus.stage(workspace, args.repository, args.revision, args.crate_cache, args.profile)
        staging_ms = round((time.perf_counter() - staging_started) * 1000, 3)
        before, oracle, counts = independent_source(workspace)
        fixture.require(all(counts[key] == provenance[key] for key in counts),
                        "Materialized corpus disagreed with independent directory and size readback")
        excluded = [path for path in EXCLUDED_VENDOR_ROOTS if path in oracle]
        oracle = {path: info for path, info in oracle.items()
                  if not any(path == parent or path.startswith(parent + "/") for parent in excluded)}
        root_id = direct.refresh.directory_identity(workspace.source)[1]
        workspace.report["benchmark"] = {
            "corpus": provenance, "binary_sha256": digest,
            "cache": "fresh processes; filesystem cache not flushed after materialization or between runs",
            "materialization_ms": staging_ms, "expected_excluded_roots": excluded,
            "warmup_pairs": len(executables), "samples": [],
        }
        if paired_with_baseline:
            workspace.report["benchmark"]["baseline_binary_sha256"] = previous_digest
        workspace.persist()
        for index in range(-len(executables), 0):
            compare_pair(workspace, executables, index, root_id, oracle, excluded)
        for index in range(pairs):
            pair = compare_pair(workspace, executables, index, root_id, oracle, excluded)
            workspace.report["benchmark"]["samples"].append(pair)
            workspace.persist()
        workspace.report["benchmark"]["summary"] = summarize(workspace.report["benchmark"]["samples"])
        fixture.require(fixture.source_witness(workspace.source) == before
                        and not list(fixture.nodes(workspace.profile)) and not workspace.db.exists()
                        and all(fixture.sha256(binary) == expected for binary, expected in pinned.items()),
                        "Benchmark mutated its source, created profile state, or lost artifact identity")
        workspace.report["source_unchanged"] = True
        workspace.report["status"] = "passed"
    except BaseException as error:
        workspace.report.update(status="failed", failure=dict(type=type(error).__name__, message=str(error)))
        if "snapshot_mismatch" in workspace.report or "worker_rejection" in workspace.report:
            after = fixture.source_witness(workspace.source)
            changes = sorted(path for path in before.keys() | after.keys() if before.get(path) != after.get(path))
            workspace.report["failure"]["source_changes"] = {
                "count": len(changes), "examples": changes[:8],
            }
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
