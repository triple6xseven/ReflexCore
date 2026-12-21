"""Compare v149 FIDX and the qualified native engine on one owned NTFS scan."""

import argparse
from contextlib import closing
import hashlib
import os
from pathlib import Path
import runpy
import sqlite3
import subprocess
import time
from types import SimpleNamespace


native = SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name(
    "Measure-FileIntelligence-Native.py"))))
fixture, wire = native.fixture, native.harness
FIDX_SHA256 = "abfdb4fc6e278af9204e04cb9673c8c15146285f39ced80e7e75c97ba8240083"


def build_refuses(workspace, candidate, profile, frozen, snapshot):
    output = workspace.root / "truncated.rcidx"
    before = set(workspace.root.iterdir())
    digest = fixture.sha256(snapshot)
    with frozen.open("rb") as stream:
        prefix = stream.readline() + stream.readline() + stream.readline()
    run = subprocess.run(
        [str(candidate), "build", str(output)], cwd=profile,
        env=native.isolated_environment(profile), input=prefix, capture_output=True,
        timeout=20, creationflags=subprocess.CREATE_NO_WINDOW,
    )
    fixture.require(
        run.returncode == 1 and not run.stdout and b"ended early" in run.stderr,
        "An incomplete native import was not refused",
    )
    fixture.require(set(workspace.root.iterdir()) == before and fixture.sha256(snapshot) == digest,
                    "An incomplete import exposed output or changed the previous snapshot")
    return run.stderr.decode().strip()


def root_replacement(workspace, baseline):
    root, retired = (workspace.root / name for name in ("replace-root", "retired-root"))
    workspace.mkdir(root)
    workspace.write(root / "retained.txt", b"first")
    workspace.write(root / "control.txt", b"second")
    scope = fixture.invoke(workspace, baseline, "scan", {"root": str(root)})["result"]
    first = fixture.page(workspace, baseline, scope, {"name": "retained.txt", "exact": True})["result"]
    workspace.owned(root)
    workspace.owned(retired)
    old = fixture.identity(root, True)
    fixture.require(old == workspace.directories[root] and not retired.exists(),
                    "Replacement fixture root changed before rename")
    os.rename(fixture.long_path(root), fixture.long_path(retired))
    workspace.directories[retired] = workspace.directories.pop(root)
    for name in ("retained.txt", "control.txt"):
        workspace.files[retired / name] = workspace.files.pop(root / name)
        fixture.require(fixture.identity(retired / name, False) == workspace.files[retired / name],
                        "A moved fixture file changed identity")
    workspace.mkdir(root)
    fixture.require(fixture.identity(root, True) != old, "Synthetic replacement reused the original identity")
    workspace.write(root / "retained.txt", b"first")
    inspected = fixture.invoke(workspace, baseline, "inspect", {
        "scope": scope["id"], "generation": scope["generation"], "id": first["rows"][0]["id"],
    }, success=False)
    fixture.require(any("indexed folder was replaced" in part.lower() for part in inspected["stderr"]),
                    "Refusal did not establish root replacement")
    return {"guard": "existing native inspection rejects replacement; no equivalent gate stored in FIDX v2",
            "native_diagnostic": inspected["stderr"]}


def qualify(workspace, candidate, baseline):
    junction = fixture.generate_fixture(workspace, 240)
    fixture.require(junction, "Owned reparse fixture was unavailable")
    source_before = fixture.source_witness(workspace.source)
    outside_before = fixture.source_witness(workspace.outside)
    scan_run = fixture.invoke(workspace, baseline, "scan", {"root": str(workspace.source)})
    scope = scan_run["result"]
    with closing(sqlite3.connect(workspace.db.as_uri() + "?mode=ro", uri=True)) as db:
        root_volume, root_file = db.execute(
            "SELECT root_volume,root_file FROM scope WHERE id=? AND generation=?",
            (scope["id"], scope["generation"]),
        ).fetchone()
    fixture.require(scope["coverage"] == "partial" and scope["skipped"] >= 1 and
                    root_volume and root_file, "NTFS root identity or partial coverage missing")
    native_results = {}
    expected_requests = (
        ("unicode_exact", {"name": "réSUMÉ-ω.pdF", "exact": True}, {}, 30, 0),
        ("same_name", {"name": "same-survey.pdf", "exact": True}, {}, 30, 0),
        ("hard_links", {"name": "hardlink-"}, {}, 30, 0),
        ("long_path", {"name": "long-path-report", "extension": "txt"}, {}, 30, 0),
        ("directory", {"kind": "directory", "name": "empty-directory"}, {}, 30, 0),
        ("filtered_rank", {"extension": "txt", "min_bytes": 25}, {"sort": "size", "descending": True}, 30, 0),
        ("later_page", {"name": "sample-"}, {"sort": "path"}, 30, 12),
        ("excluded_junction", {"name": "outside-only-sentinel"}, {}, 30, 0),
        ("miss", {"name": "there-is-no-such-fixture-file"}, {}, 30, 0),
    )
    for query_id, (label, filters, options, limit, offset) in enumerate(expected_requests, 1):
        oracle = fixture.metadata_baseline(workspace.source, **filters)
        call = wire.query(scope, query_id * 100, limit=limit, offset=offset, **filters, **options)
        expected = fixture.page(workspace, baseline, scope, filters, limit=limit,
                                offset=offset, **options)["result"]
        entries = fixture.validate_rows(expected, workspace.source, oracle, scope, limit)
        fixture.require(len(entries) == min(limit, max(0, len(oracle) - offset)),
                        f"Independent oracle returned a different page length: {label}")
        native_results[label] = call, expected

    aliases = native_results["hard_links"][1]["rows"]
    fixture.require(len(aliases) == 2 and aliases[0]["id"] != aliases[1]["id"] and
                    aliases[0]["file_id"] and aliases[0]["file_id"] == aliases[1]["file_id"] and
                    fixture.identity(workspace.source / "inbox/hardlink-original.bin", False) ==
                    fixture.identity(workspace.source / "archive/hardlink-alias.bin", False),
                    "The hard-link witnesses did not establish distinct indexed paths with one file identity")
    rows = native_results["unicode_exact"][1]["rows"]
    fixture.require(len(rows) == 1 and rows[0]["created_utc_ms"] is not None and
                    rows[0]["modified_utc_ms"] is not None,
                    "Expected real filesystem timestamps")

    profile = workspace.root / "fidx"
    workspace.mkdir(profile)
    frozen = workspace.root / "scanner-export.jsonl"
    workspace.owned(frozen)
    export_at = time.perf_counter()
    with frozen.open("xb") as stream:
        workspace.files[frozen] = fixture.identity(frozen, False)
        native.export_generation(workspace.db, scope, stream, hashlib.sha256())
    export_ms = (time.perf_counter() - export_at) * 1000
    snapshot = workspace.root / "scanner-generation.rcidx"
    imported = native.build_snapshot(workspace, candidate, snapshot, profile, scope, frozen_export=frozen)
    fixture.require(imported["fixture_export_sha256"] == fixture.sha256(frozen), "Frozen input digest disagreement")
    baseline_disk = native.file_sizes(path for path in native.sqlite_files(workspace.db) if path.exists())
    factories = {
        "sqlite": lambda: wire.SearchSession(workspace, baseline),
        "fidx": lambda: native.SnapshotSession(workspace, candidate, snapshot, profile),
    }
    comparisons = {}
    for label, (request, expected) in native_results.items():
        comparisons[label] = {"total": expected["total"],
                              "warm": native.warm_series(factories, request, expected, 6)}
        if label in ("unicode_exact", "filtered_rank"):
            comparisons[label]["cold_process"] = native.cold_series(factories, request, expected, 4)
    request, expected = native_results["unicode_exact"]
    for factory in factories.values():
        native.refuse_stale(factory, request, expected)
    native.prove_separate(workspace, factories["fidx"], request, expected)
    truncated = build_refuses(workspace, candidate, profile, frozen, snapshot)
    with factories["fidx"]() as reader:
        native.measure(reader, request, expected)
    fixture.require(fixture.source_witness(workspace.source) == source_before and
                    fixture.source_witness(workspace.outside) == outside_before,
                    "Actual scanner and reader changed generated source metadata or content")

    workspace.report.update(
        scan={"rows": scope["files"] + scope["dirs"], "covered": scope["coverage"],
              "skipped": scope["skipped"], "generation": scope["generation"], "scope": scope["id"],
              "root_file": root_file, "root_volume": root_volume,
              "scan_ms": scan_run["elapsed_ms"], "export_ms": export_ms,
              "export": native.file_sizes([frozen])[frozen.name]},
        sqlite_allocation=baseline_disk, import_result=imported, comparisons=comparisons,
    )
    workspace.report["checks"].update(
        source_preserved=True, hard_link_identity=True, unicode_timestamps=True, skipped_junction=True,
        stale_generation_refused=True, independent_fidx_read_without_sqlite=True,
        incomplete_import_refused=truncated, previous_snapshot_unchanged=True,
        root_replacement=root_replacement(workspace, baseline),
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("baseline", type=Path)
    args = parser.parse_args()
    candidate, baseline = (path.resolve(strict=True) for path in (args.candidate, args.baseline))
    fixture.require(os.name == "nt" and fixture.sha256(candidate) == FIDX_SHA256 and
                    fixture.sha256(baseline) == native.BASELINE_SHA256,
                    "Use the exact qualified Windows v149 and v144 binaries")
    workspace = fixture.Workspace()
    workspace.report.update(schema="reflexcore.file_intelligence.scanner_fidx_parity.v1",
                            candidate_sha256=FIDX_SHA256, baseline_sha256=native.BASELINE_SHA256,
                            harness_sha256=fixture.sha256(Path(__file__)))
    workspace.persist()
    print(f"Qualification receipt: {workspace.report_path}", flush=True)
    try:
        qualify(workspace, candidate, baseline)
        workspace.report["status"] = "passed"
    except BaseException as error:
        workspace.report.update(status="failed", failure={"type": type(error).__name__, "message": str(error)})
        raise
    finally:
        try:
            workspace.cleanup()
        except BaseException as error:
            workspace.report.update(status="failed", cleanup={"removed": False, "error": str(error)})
            raise
        finally:
            workspace.persist()
    print("Verified 9 real Windows scan-to-FIDX parity cases.", flush=True)


if __name__ == "__main__":
    main()
