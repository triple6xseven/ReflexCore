"""Measure owned Windows SQLite WAL growth under a bundled native reader."""

import argparse
import os
from pathlib import Path
import runpy
import time
from types import SimpleNamespace


preview = SimpleNamespace(**runpy.run_path(
    str(Path(__file__).with_name("Test-FileIntelligence-Preview.py"))
))
fixture = preview.fixture
COMMIT_ROUNDS = 3
EXTRA_FILES = 240


def store_bytes(workspace):
    files = {}
    for suffix in ("", "-wal", "-shm", "-journal"):
        path = workspace.db.with_name(workspace.db.name + suffix)
        try:
            size = fixture.entry_stat(path).st_size
            allocated = fixture.allocation_bytes(path)
        except FileNotFoundError:
            continue
        fixture.require(allocated is not None, f"Allocation readback failed for {path.name}")
        files[path.name] = {"logical_bytes": size, "allocated_bytes": allocated}
    return files


def measured_refresh(workspace, exe):
    worker = fixture.Worker(workspace, exe, "scan", {"root": str(workspace.source)})
    observations = []
    end = time.monotonic() + 5
    while worker.child.poll() is None and time.monotonic() < end:
        observations.append(store_bytes(workspace))
        time.sleep(0.005)
    run = worker.finish(timeout=5)
    fixture.require(run["exit"] == 0 and isinstance(run["result"], dict),
                    f"Native scan failed: {run['stderr']}")
    settled = store_bytes(workspace)
    observations.append(settled)
    sampled_peak = {}
    for name in {name for observation in observations for name in observation}:
        sampled_peak[name] = {
            field: max(sample[name][field] for sample in observations if name in sample)
            for field in ("logical_bytes", "allocated_bytes")
        }
    return run["result"], {"elapsed_ms": run["elapsed_ms"], "samples": len(observations),
                           "sampled_peak_per_file": sampled_peak, "settled": settled}


def query_for(scope, *, generation=True):
    query = {"scope": scope["id"], "name": "barrier", "limit": 35}
    if generation:
        query["generation"] = scope["generation"]
    return query


def reading(workspace, exe, scope, query_id):
    envelope = {"query_id": query_id, "query": query_for(scope)}
    return preview.GatedWorker(workspace, exe, envelope), envelope


def verify(workspace, exe):
    preview.create_source(workspace)
    batch = workspace.source / "batch"
    workspace.mkdir(batch)
    for index in range(EXTRA_FILES):
        workspace.write(batch / f"barrier-batch-{index:04d}.txt", b"Generated metadata fixture")
    initial = fixture.invoke(workspace, exe, "scan", {"root": str(workspace.source)})["result"]
    witness = fixture.source_witness(workspace.source)
    outside = fixture.source_witness(workspace.outside)
    scope, unpinned = measured_refresh(workspace, exe)
    fixture.require(scope["generation"] == initial["generation"] + 1,
                    "Unpinned baseline did not commit exactly one generation")
    fixture.require(fixture.source_witness(workspace.source) == witness,
                    "The native baseline changed generated source")
    checks = workspace.report["checks"]
    checks["unpinned_refresh"] = unpinned

    expected = fixture.invoke(workspace, exe, "search", query_for(scope))["result"]
    fixture.require(expected["total"] == EXTRA_FILES + 45, "Independent initial count differs")
    before = store_bytes(workspace)
    reader, envelope = reading(workspace, exe, scope, 401)
    for_round = []
    try:
        blocked = reader.await_backpressure()
        for ordinal in range(COMMIT_ROUNDS):
            marker = batch / f"barrier-commit-{ordinal}.txt"
            workspace.write(marker, f"Owned generated marker {ordinal}".encode())
            marker_witness = fixture.source_witness(workspace.source)
            committed, measurement = measured_refresh(workspace, exe)
            newest = fixture.invoke(workspace, exe, "search",
                                    query_for(scope, generation=False))["result"]
            fixture.require(reader.child.poll() is None, "Pinned preview ended before writer proof")
            fixture.require(newest["generation"] == committed["generation"] ==
                            scope["generation"] + ordinal + 1 and
                            newest["total"] == expected["total"] + ordinal + 1,
                            "Independent native readback did not witness the expected commit")
            fixture.require(fixture.source_witness(workspace.source) == marker_witness,
                            "Read or write workers modified generated source")
            measurement["generation"] = newest["generation"]
            measurement["matches"] = newest["total"]
            measurement["settled_with_reader"] = store_bytes(workspace)
            for_round.append(measurement)
    finally:
        reader.release.set()
    first, _ = preview.await_preview(reader)
    old = reader.finish(timeout=5)
    preview.assert_parity(old, first, envelope, expected)
    wal = [entry["settled_with_reader"].get("index.sqlite3-wal", {}).get("logical_bytes", 0)
           for entry in for_round]
    fixture.require(wal[0] > before.get("index.sqlite3-wal", {}).get("logical_bytes", 0)
                    and all(a < b for a, b in zip(wal, wal[1:])),
                    "Owned WAL did not grow between commits with the native reader pinned")
    released = store_bytes(workspace)
    checks["native_reader_held_across_writes"] = {
        "before_reader": before, "blocked_pipe": blocked, "commits": for_round,
        "preview_generation": first["generation"], "exact_total_generation": old["result"]["generation"],
        "old_matches": old["result"]["total"], "after_reader_release": released,
        "wal_shrank_after_reader_release": released.get("index.sqlite3-wal", {}).get("logical_bytes", 0) < wal[-1],
    }

    cancelled, _ = reading(workspace, exe, committed, 402)
    try:
        blocked_on_cancel = cancelled.await_backpressure()
        started = time.perf_counter()
        cancelled.stop()
        cancelled.child.wait(timeout=5)
        stopped_ms = (time.perf_counter() - started) * 1000
    finally:
        cancelled.release.set()
    stopped = cancelled.finish(timeout=5)
    fixture.require(stopped["exit"] != 0 and stopped["result"] is None,
                    "Cancelled reader published a terminal result")
    stale = fixture.invoke(workspace, exe, "search", query_for(scope), success=False)
    fixture.require(stale["result"] is None, "Stale generation returned search data")
    reopened = fixture.invoke(workspace, exe, "search", query_for(committed))["result"]
    fixture.require(reopened["generation"] == newest["generation"] and
                    reopened["total"] == newest["total"] and reopened["rows"] == newest["rows"],
                    "Cancellation or stale request affected the latest committed snapshot")
    fixture.require(fixture.source_witness(workspace.source) == marker_witness and
                    fixture.source_witness(workspace.outside) == outside,
                    "Native pressure test modified its generated inputs")
    checks["reader_eof_and_stale_generation"] = {
        "blocked_pipe": blocked_on_cancel, "stop_ms": stopped_ms, "terminal_count": False,
        "stale_refused": True, "reopened_generation": reopened["generation"],
        "reopened_matches": reopened["total"], "store_after_reopen": store_bytes(workspace),
        "sources_preserved": True,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("--sha256", required=True, help="Expected exact native SHA-256")
    args = parser.parse_args()
    fixture.require(os.name == "nt", "The pressure fixture requires Windows")
    exe = args.exe.resolve(strict=True)
    actual_hash = fixture.sha256(exe)
    fixture.require(exe.name.casefold() == "reflexcore.exe" and
                    actual_hash.casefold() == args.sha256.casefold(), "Unexpected native executable")
    workspace = fixture.Workspace()
    workspace.report.update({
        "schema": "reflexcore.file_intelligence.native_wal_pressure.v1",
        "binary_sha256": actual_hash, "harness_sha256": fixture.sha256(Path(__file__).resolve()),
        "method": "Read, writer and reopen use the exact bundled ReflexCore native commands "
                  "with isolated LOCALAPPDATA, TEMP and TMP. A blocked one-shot preview pins the "
                  "SQLite read snapshot. Win32 allocation and logical sizes are sampled per file "
                  "at 5 ms intervals and after commits. Samples do not establish hard upper bounds. "
                  "Sort scratch and disk-full simulation are outside this small fixture.",
    })
    workspace.persist()
    print(f"Owned test root: {workspace.root}", flush=True)
    print(f"Qualification receipt: {workspace.report_path}", flush=True)
    try:
        verify(workspace, exe)
        workspace.report["status"] = "passed"
    except BaseException as error:
        workspace.report["status"] = "failed"
        workspace.report["failure"] = {"type": type(error).__name__, "message": str(error)}
        raise
    finally:
        workspace.persist()
        try:
            fixture.owned_worker_shutdown(workspace)
            workspace.cleanup()
        except BaseException as error:
            workspace.report["cleanup"] = {"removed": False, "reason": str(error), "retained": str(workspace.root)}
            raise
        finally:
            workspace.persist()
    print("Verified native WAL growth, snapshot coherence, cancellation and source preservation.", flush=True)


if __name__ == "__main__":
    main()
