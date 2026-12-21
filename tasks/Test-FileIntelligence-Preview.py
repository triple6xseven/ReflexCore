"""Verify Windows ordered previews, exact counts, WAL snapshot identity and cancellation."""

import argparse
from contextlib import closing
import ctypes
from ctypes import wintypes
import json
import math
import msvcrt
import os
from pathlib import Path
from queue import Empty
import runpy
import shutil
import sqlite3
import statistics
from threading import Event
import time
from types import SimpleNamespace


HARNESS = Path(__file__).with_name("Test-FileIntelligence.py")
fixture = SimpleNamespace(**runpy.run_path(str(HARNESS)))
WAIT_SECONDS = 15
PAGE_FIELDS = ("scope", "generation", "rows", "freshness")


class GatedWorker(fixture.Worker):
    """Keep the Windows progress pipe unread without blocking stdout or stdin."""

    def __init__(self, workspace, exe, request):
        self.release = Event()
        super().__init__(workspace, exe, "search-preview", request)

    def read_stderr(self):
        self.release.wait(WAIT_SECONDS)
        super().read_stderr()

    def await_backpressure(self):
        kernel = ctypes.WinDLL("kernel32", use_last_error=True)
        info = kernel.GetNamedPipeInfo
        info.argtypes = [wintypes.HANDLE] + [ctypes.POINTER(wintypes.DWORD)] * 4
        info.restype = wintypes.BOOL
        peek = kernel.PeekNamedPipe
        peek.argtypes = [wintypes.HANDLE, ctypes.c_void_p, wintypes.DWORD,
                         *([ctypes.POINTER(wintypes.DWORD)] * 3)]
        peek.restype = wintypes.BOOL
        handle = msvcrt.get_osfhandle(self.child.stderr.fileno())
        inbound, outbound = wintypes.DWORD(), wintypes.DWORD()
        if not info(handle, None, ctypes.byref(outbound), ctypes.byref(inbound), None):
            raise ctypes.WinError(ctypes.get_last_error())
        capacity = max(inbound.value, outbound.value)
        fixture.require(0 < capacity < 32_768, "Unrecognized bounded Windows pipe capacity")

        deadline = time.monotonic() + 5
        prefix = ctypes.create_string_buffer(1)
        available = wintypes.DWORD()
        while self.child.poll() is None and time.monotonic() < deadline:
            if not peek(handle, prefix, len(prefix), None, ctypes.byref(available), None):
                raise ctypes.WinError(ctypes.get_last_error())
            if available.value > capacity * 2:
                fixture.require(prefix.raw == b"{", "Expected an initial JSON preview")
                return {"capacity_bytes": capacity, "queued_bytes": available.value}
            # Peek checks the producer boundary without consuming its bytes.
            Event().wait(0.005)
        raise RuntimeError(f"No blocked preview frame on the owned Windows pipe: {available.value} bytes")


def await_preview(worker):
    until = time.monotonic() + WAIT_SECONDS
    while (remaining := until - time.monotonic()) > 0:
        try:
            observation = worker.events.get(timeout=min(remaining, 0.1))
        except Empty:
            if worker.child.poll() is not None and not worker.readers[1].is_alive():
                break
            continue
        if observation.get("phase") == "first_page":
            return observation, (time.perf_counter() - worker.started) * 1000
    raise RuntimeError(f"Native preview never published a first page: {worker.diagnostic[-4:]}")


def assert_parity(run, preview, query, expected):
    fixture.require(run["exit"] == 0 and isinstance(run["result"], dict),
                    f"Preview worker failed: {run['stderr']}")
    terminal = run["result"]
    frames = [event for event in run["progress"] if event.get("phase") == "first_page"]
    fixture.require(frames == [preview], "Expected exactly one first-page publication")
    fixture.require(preview.get("total") is None, "A preview cannot claim an exact count")
    for frame in (preview, terminal):
        for field in PAGE_FIELDS:
            fixture.require(frame[field] == expected[field], f"Preview disagrees on {field}")
        for field, value in (("query_id", query["query_id"]),
                             ("offset", query["query"].get("offset", 0)),
                             ("limit", query["query"].get("limit", 50))):
            fixture.require(frame[field] == value, f"Preview failed to echo {field}")
    fixture.require(terminal["total"] == expected["total"], "Exact count changed")
    for milliseconds in (preview["elapsed_ms"], terminal["elapsed_ms"],
                         terminal["page_elapsed_ms"], terminal["count_elapsed_ms"]):
        fixture.require(math.isfinite(milliseconds) and milliseconds >= 0,
                        "Timing is outside the measurement protocol")


def verified_search(workspace, baseline, candidate, scope, query_id, filters, **options):
    query = {"scope": scope["id"], "generation": scope["generation"], **filters, **options}
    old = fixture.invoke(workspace, baseline, "search", query)
    fixture.require(not old["progress"] and "query_id" not in old["result"],
                    "Legacy search published a preview or changed its response")
    envelope = {"query_id": query_id, "query": query}
    worker = fixture.Worker(workspace, candidate, "search-preview", envelope)
    preview, first_ms = await_preview(worker)
    run = worker.finish(timeout=WAIT_SECONDS)
    assert_parity(run, preview, envelope, old["result"])
    return old, run, first_ms


def create_source(workspace):
    inbox, archive = [workspace.source / name for name in ("inbox", "archive")]
    workspace.mkdir(inbox)
    workspace.mkdir(archive)
    workspace.write(inbox / "Résumé-Ω.PDF", b"x" * 91)
    workspace.write(inbox / "same-survey.pdf", b"x" * 41)
    workspace.write(archive / "same-survey.pdf", b"x" * 67)
    workspace.write(workspace.outside / "outside-control.txt", b"Outside source control")
    directory = archive
    for depth in range(3):
        directory /= f"long-path-{depth}-" + "a" * 95
        workspace.mkdir(directory)
    for index in range(45):
        workspace.write(directory / (f"barrier-{index:02}-" + "z" * 135 + ".txt"),
                        bytes([index]) * (120 + index))


def verify_snapshot(workspace, candidate, snapshot):
    filters = {"scope": snapshot["id"], "name": "barrier", "limit": 35}
    expected = fixture.invoke(workspace, candidate, "search", filters)["result"]
    query = {"query_id": 301, "query": {**filters, "generation": snapshot["generation"]}}
    worker = GatedWorker(workspace, candidate, query)
    try:
        pipe = worker.await_backpressure()
        workspace.write(workspace.source / "barrier-inserted-during-preview.txt", b"New generation")
        committed = fixture.invoke(workspace, candidate, "scan",
                                   {"root": str(workspace.source)})["result"]
        newest = fixture.invoke(workspace, candidate, "search", filters)["result"]
        fixture.require(newest["generation"] == committed["generation"] > expected["generation"]
                        and newest["total"] == expected["total"] + 1,
                        "The independent writer did not change generation and count")
        fixture.require(worker.child.poll() is None, "Preview terminated while holding delivery")
    finally:
        worker.release.set()
    initial, _ = await_preview(worker)
    run = worker.finish(timeout=WAIT_SECONDS)
    assert_parity(run, initial, query, expected)
    return {
        "blocked_pipe": pipe,
        "preview_generation": initial["generation"],
        "count_generation": run["result"]["generation"],
        "old_total": expected["total"],
        "new_generation": newest["generation"],
        "new_total": newest["total"],
        "source_addition": "fixture-only",
    }, committed


def verify_cancel(workspace, candidate, scope):
    query = {"scope": scope["id"], "name": "barrier", "limit": 35,
             "generation": scope["generation"]}
    worker = GatedWorker(workspace, candidate, {"query_id": 302, "query": query})
    try:
        pipe = worker.await_backpressure()
        before = time.perf_counter()
        worker.stop()
        worker.child.wait(timeout=5)
        stopped_ms = (time.perf_counter() - before) * 1000
    finally:
        worker.release.set()
    result = worker.finish(timeout=5)
    fixture.require(result["exit"] != 0 and result["result"] is None,
                    "Cancellation published an exact count")
    retained, _ = fixture.current_scope(workspace, candidate, scope["id"])
    fixture.require(retained["generation"] == scope["generation"],
                    "Cancellation changed the committed generation")
    recovered = fixture.invoke(workspace, candidate, "search", query)["result"]
    fixture.require(recovered["total"] == 46, "Cancellation prevented a fresh search")
    return {"cancel_before_drain": True, "cancel_ms": stopped_ms, "blocked_pipe": pipe,
            "stdout_count": False, "recovered_total": recovered["total"]}


def qualify(workspace, baseline, candidate):
    create_source(workspace)
    prior = fixture.source_witness(workspace.source)
    outside = fixture.source_witness(workspace.outside)
    scope = fixture.invoke(workspace, candidate, "scan", {"root": str(workspace.source)})["result"]
    checks = workspace.report["checks"]
    runs = []
    for index, (filters, options, total, expected_paths) in enumerate((
        ({"name": "RÉSUMÉ-ω.pdf", "exact": True}, {"limit": 1}, 1, ["inbox/Résumé-Ω.PDF"]),
        ({"name": "Ω"}, {"limit": 4}, 1, ["inbox/Résumé-Ω.PDF"]),
        ({"name": "ré"}, {}, 1, ["inbox/Résumé-Ω.PDF"]),
        ({"name": "unmatched-unique"}, {}, 0, []),
        ({"name": "same"}, {"sort": "path", "descending": True, "offset": 1, "limit": 1},
         2, ["archive/same-survey.pdf"]),
        ({"extension": ".PDF", "path": "inbox", "min_bytes": 60},
         {"sort": "size", "descending": True, "limit": 9}, 1, ["inbox/Résumé-Ω.PDF"]),
        ({"name": "barrier"}, {"sort": "created", "descending": True, "offset": 12, "limit": 11},
         45, None),
    ), 1):
        _, run, first_ms = verified_search(workspace, baseline, candidate, scope, index,
                                           filters, **options)
        result = run["result"]
        fixture.require(result["total"] == total, "Independent fixture cardinality disagrees")
        if expected_paths is not None:
            paths = [fixture.normalize_path(row["path"], workspace.source) for row in result["rows"]]
            fixture.require(paths == expected_paths, "Independent fixture path order disagrees")
        runs.append({"query_id": index, "matches": total, "rows": len(result["rows"]),
                     "first_page_received_ms": first_ms, "complete_process_ms": run["elapsed_ms"]})
    for query in (
        {"query_id": 0, "query": {"scope": scope["id"]}},
        {"query_id": 98, "query": {"scope": scope["id"], "generation": scope["generation"] + 1}},
        {"query_id": 99, "query": {"scope": scope["id"], "limit": 0}},
        {"query_id": 100, "query": {"scope": scope["id"], "unknown": True}},
    ):
        invalid = fixture.invoke(workspace, candidate, "search-preview", query, success=False)
        fixture.require(invalid["result"] is None and not invalid["progress"],
                        "An invalid preview emitted data")
    fixture.require(fixture.source_witness(workspace.source) == prior, "Search modified its source")
    checks["legacy_order_count_and_validation"] = {"cases": runs, "invalid_inputs_refused": 4}
    checks["same_snapshot_under_writer"], scope = verify_snapshot(workspace, candidate, scope)
    expected_source = fixture.source_witness(workspace.source)
    fixture.require(all(expected_source[name] == value for name, value in prior.items())
                    and len(expected_source) == len(prior) + 1,
                    "Unexpected fixture mutation during concurrent publication")
    checks["eof_at_blocked_publication"] = verify_cancel(workspace, candidate, scope)
    fixture.require(fixture.source_witness(workspace.source) == expected_source
                    and fixture.source_witness(workspace.outside) == outside,
                    "Cancellation or readback changed source files")
    checks["source_preserved"] = True
    workspace.persist()
    return scope


def distribution(values):
    ordered = sorted(values)
    return {"samples": len(values), "p50": statistics.median(values),
            "p95": ordered[math.ceil(0.95 * len(values)) - 1]}


def synthetic_extension(index):
    return ("pdf", "txt", "json", "zip")[index % 4]


def synthetic_name(index):
    family = "rare-record" if index % 503 == 0 else "record"
    return f"{family}-{index:07}.{synthetic_extension(index)}"


def seed_metadata(workspace, candidate, rows):
    """Serialize a deterministic multi-depth synthetic scope into a private fixture store."""
    workspace.verify_root()
    fixture.require(not workspace.active_workers, "Worker owns the private benchmark store")
    fixture.require(shutil.disk_usage(workspace.base).free >= 1024 * rows,
                    "Insufficient free space for owned database and WAL")
    fixture.require(fixture.entry_stat(workspace.db).st_nlink == 1, "Fixture index has a file alias")
    root = workspace.source / f"synthetic-{rows}"
    fixture.require(not root.exists(), "Synthetic benchmark unexpectedly has source files")
    rounds, remainder = divmod(rows, 997)
    logical = 16 * rows + rounds * 996 * 997 // 2 + remainder * (remainder - 1) // 2
    observed_store_peak = 0

    def store_sizes():
        return {path.name: path.stat().st_size
                for path in workspace.db.parent.glob("index.sqlite3*")}

    with closing(sqlite3.connect(workspace.db)) as db:
        fixture.require(db.execute("PRAGMA application_id").fetchone()[0] == 0x52434649
                        and db.execute("PRAGMA user_version").fetchone()[0] == 1,
                        "Private store uses an incompatible schema")
        db.execute("PRAGMA foreign_keys=ON")
        begin = time.perf_counter()
        with db:
            scope_id = db.execute(
                "INSERT INTO scope(root,generation,files,dirs,skipped,coverage,scanned_ms,"
                "elapsed_ms,logical) VALUES (?,1,?,192,0,'complete',?,0,?)",
                (str(root), rows, int(time.time() * 1000), logical),
            ).lastrowid
            parents = []
            for index in range(192):
                relative = "\\".join([f"group-{index:03}", *(f"layer-{i}" for i in range(index % 5))])
                parents.append(db.execute(
                    "INSERT INTO directory(scope,relative,path_key) VALUES (?,?,?)",
                    (scope_id, relative, str(root / relative).upper()),
                ).lastrowid)
            sql = ("INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,size,"
                   "created,modified,attributes) VALUES(?,?,?,?,?,0,?,?,?,32)")
            for first in range(0, rows, 5_000):
                batch = []
                for index in range(first, min(first + 5_000, rows)):
                    name = synthetic_name(index)
                    date = 1_700_000_000_000 + index % 89 * 86_400_000
                    batch.append((scope_id, parents[index % 192], name, name.upper(),
                                  synthetic_extension(index).upper(), 16 + index % 997,
                                  date, date + index % 5))
                db.executemany(sql, batch)
                if first % 50_000 == 0:
                    observed_store_peak = max(observed_store_peak, sum(store_sizes().values()))
        size = store_sizes()
        observed_store_peak = max(observed_store_peak, sum(size.values()))
        db.execute("PRAGMA wal_checkpoint(TRUNCATE)").fetchall()
    scope, readback = fixture.current_scope(workspace, candidate, scope_id)
    fixture.require(scope["files"] == rows and not root.exists(), "Synthetic scope differs")
    return scope, {"rows": rows, "seed_ms": (time.perf_counter() - begin) * 1000,
                   "database_allocated_bytes": fixture.allocation_bytes(workspace.db),
                   "index_bytes_at_load": readback["result"]["index_bytes"],
                   "store_files_after_seed_before_checkpoint": size,
                   "observed_peak_store_logical_bytes": observed_store_peak}


def benchmark(workspace, baseline, candidate, rows, samples):
    scope, output = seed_metadata(workspace, candidate, rows)
    rare_count = (rows - 1) // 503 + 1
    offset = min(rows // 2, 1_000_000)
    first_rare = list(range(0, min(rows, 503 * 30), 503))
    combined = sorted(range(0, rows, 192), key=lambda index: (index % 997, index), reverse=True)

    def name_ids(first):
        indexes = []
        for rank in range(first, min(first + 30, rows)):
            if rank < rare_count:
                indexes.append(rank * 503)
            else:
                group, within = divmod(rank - rare_count, 502)
                indexes.append(group * 503 + within + 1)
        return indexes

    cases = (
        ("exact", {"name": "rare-record-0000000.PDF", "exact": True}, {}, 1, [0]),
        ("one_character", {"name": "r"}, {}, rows, name_ids(0)),
        ("two_characters", {"name": "re"}, {}, rows, name_ids(0)),
        ("rare", {"name": "rare-record"}, {}, rare_count, first_rare),
        ("common", {"name": "record"}, {}, rows, name_ids(0)),
        ("no_match", {"name": "no-indexed-item-has-this-text"}, {}, 0, []),
        ("combined", {"extension": "pdf", "path": "group-000", "min_bytes": 16,
                      "created_after_ms": 1_700_000_000_000},
         {"sort": "size", "descending": True}, len(combined), combined[:30]),
        ("deep", {"name": "record"}, {"offset": offset}, rows, name_ids(offset)),
    )
    output["queries"] = {}
    for ordinal, (label, filters, options, matches, indexes) in enumerate(cases):
        expected_names = [synthetic_name(index) for index in indexes]
        sample = {"legacy_engine_ms": [], "legacy_process_ms": [], "preview_engine_ms": [],
                  "preview_process_ms": [], "count_engine_ms": [], "complete_process_ms": [],
                  "complete_engine_ms": [], "candidate_cpu_ms": [],
                  "candidate_peak_working_set_bytes": []}
        for iteration in range(samples + 1):
            old, run, first = verified_search(workspace, baseline, candidate, scope,
                                              10_000 + ordinal * 128 + iteration,
                                              filters, limit=30, **options)
            result = run["result"]
            fixture.require(result["total"] == matches and
                            [row["name"] for row in result["rows"]] == expected_names,
                            f"Independent synthetic count or order disagrees for {label}")
            if not iteration:
                continue
            for field, value in (
                ("legacy_engine_ms", old["result"]["elapsed_ms"]),
                ("legacy_process_ms", old["elapsed_ms"]),
                ("preview_engine_ms", result["page_elapsed_ms"]),
                ("preview_process_ms", first),
                ("count_engine_ms", result["count_elapsed_ms"]),
                ("complete_engine_ms", result["elapsed_ms"]),
                ("complete_process_ms", run["elapsed_ms"]),
                ("candidate_cpu_ms", run["cpu_ms"]),
                ("candidate_peak_working_set_bytes", run["peak_working_set_bytes"]),
            ):
                if value is not None:
                    sample[field].append(value)
        output["queries"][label] = {"matches": matches, **{
            field: distribution(value) for field, value in sample.items() if value
        }}
    fixture.require(fixture.invoke(workspace, candidate, "remove", {"scope": scope["id"]})
                    ["result"]["removed"], "Synthetic scope cleanup failed")
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--baseline", type=Path, help="Verified legacy executable for comparisons")
    parser.add_argument("--scale", type=int, choices=(100_000, 1_000_000, 3_600_000, 5_000_000),
                        action="append", default=[], help="Optional synthetic metadata row count")
    parser.add_argument("--samples", type=int, default=21)
    args = parser.parse_args()
    fixture.require(os.name == "nt" and 21 <= args.samples <= 100, "Use a bounded Windows run")
    candidate = args.candidate.resolve(strict=True)
    baseline = args.baseline.resolve(strict=True) if args.baseline else candidate
    for path in (baseline, candidate):
        fixture.require(path.name.casefold() == "reflexcore.exe", "Unexpected executable")

    workspace = fixture.Workspace()
    workspace.report.update({
        "schema": "reflexcore.file_intelligence.preview_qualification.v1",
        "baseline_sha256": fixture.sha256(baseline),
        "binary_sha256": fixture.sha256(candidate),
        "harness_sha256": fixture.sha256(Path(__file__).resolve()),
        "base_harness_sha256": fixture.sha256(HARNESS.resolve()),
        "method": "Preview receipt includes startup and transport; UI render is outside this test.",
    })
    workspace.persist()
    print(f"Owned test root: {workspace.root}\nQualification receipt: {workspace.report_path}", flush=True)
    try:
        qualify(workspace, baseline, candidate)
        if args.scale:
            workspace.report["benchmarks"] = []
            for rows in args.scale:
                workspace.report["benchmarks"].append(
                    benchmark(workspace, baseline, candidate, rows, args.samples))
                workspace.persist()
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
        except BaseException as cleanup_error:
            workspace.report["cleanup"] = {
                "removed": False, "reason": str(cleanup_error), "retained": str(workspace.root),
            }
            raise
        finally:
            workspace.persist()
    print(json.dumps(workspace.report["checks"], indent=2, ensure_ascii=True), flush=True)


if __name__ == "__main__":
    main()
