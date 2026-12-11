"""Compare native snapshot layouts with the exact v144 Windows engine."""

import argparse
from contextlib import ExitStack, closing
import ctypes
from ctypes import wintypes
import hashlib
from itertools import chain, islice
import json
import os
from pathlib import Path
from queue import Queue
import runpy
import shutil
import sqlite3
import subprocess
import sys
from threading import Event, Semaphore, Thread
import time
from types import SimpleNamespace


harness = SimpleNamespace(**runpy.run_path(str(
    Path(__file__).with_name("Test-FileIntelligence-SearchSession.py")
)))
fixture = harness.fixture
preview = harness.preview
BASELINE_SHA256 = "74f43154b2d77aa91ea9e82621505eac9032a907be8c0c4d5dbc18cef9d36d9a"
NATIVE_REFERENCE_LABELS = {
    "c7e44297017322a87e6ee58843ae113e9a23deece10653574f39bc6577fd2ead": "fidx-v1",
    "86504acd5c9600d795d8ed65d92f304fd289bdf265d63c65123f6728e3f06a70": "fidx-v146",
}
DIAGNOSTIC_LIMIT = 8192
SQLITE_SUFFIXES = ("", "-wal", "-shm", "-journal")


def isolated_environment(root):
    env = os.environ | {name: str(root) for name in ("LOCALAPPDATA", "TEMP", "TMP")}
    env.pop("REFLEXCORE_QUEUE_MANIFEST", None)
    return env


class SnapshotSession(harness.SearchSession):
    """Use the same framed reader against the separately owned experiment."""

    def __init__(self, workspace, exe, snapshot, profile, mode="serve"):
        self.workspace = workspace
        self.responses = Queue(maxsize=1)
        self.release = Semaphore(0)
        self.stopping = Event()
        self.started = time.perf_counter()
        self.child = subprocess.Popen(
            [str(exe), mode, str(snapshot)], cwd=profile, env=isolated_environment(profile),
            bufsize=0, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
            creationflags=subprocess.CREATE_NO_WINDOW,
        )
        workspace.active_workers.add(self.child)
        self.reader = Thread(target=self.collect, daemon=True)
        self.reader.start()


def counters(process):
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    get_memory = ctypes.WinDLL("psapi", use_last_error=True).GetProcessMemoryInfo
    get_memory.argtypes = [wintypes.HANDLE, ctypes.POINTER(fixture.ProcessMemory), wintypes.DWORD]
    get_memory.restype = wintypes.BOOL
    handle = wintypes.HANDLE(int(process._handle))
    memory = fixture.ProcessMemory()
    memory.cb = ctypes.sizeof(memory)
    fixture.require(get_memory(handle, ctypes.byref(memory), memory.cb),
                    "Windows did not provide process memory counters")
    times = (wintypes.FILETIME * 4)()
    get_times = kernel.GetProcessTimes
    get_times.argtypes = [wintypes.HANDLE, *([ctypes.POINTER(wintypes.FILETIME)] * 4)]
    get_times.restype = wintypes.BOOL
    fixture.require(get_times(handle, *(ctypes.byref(item) for item in times)),
                    "Windows did not provide process CPU counters")
    ticks = sum((item.dwHighDateTime << 32) + item.dwLowDateTime for item in times[2:])
    return {"working_set_bytes": memory.WorkingSetSize,
            "lifetime_peak_working_set_bytes": memory.PeakWorkingSetSize,
            "private_commit_bytes": memory.PrivateUsage,
            "lifetime_peak_pagefile_usage_bytes": memory.PeakPagefileUsage,
            "cpu_ms": ticks / 10_000, "page_faults": memory.PageFaultCount}


def sqlite_files(database):
    return [Path(str(database) + suffix) for suffix in SQLITE_SUFFIXES]


def file_sizes(paths):
    sizes = {}
    for path in paths:
        try:
            metadata = fixture.entry_stat(path)
            allocated = fixture.allocation_bytes(path)
        except OSError:
            # A writer can transiently deny metadata handles. Preserve the gap.
            try:
                metadata = fixture.entry_stat(path)
            except FileNotFoundError:
                continue
            allocated = None
        sizes[path.name] = {"logical_bytes": metadata.st_size, "allocated_bytes": allocated}
    return sizes


def sample_disk(paths, peaks):
    sizes = file_sizes(paths)
    if sizes:
        peaks["logical_bytes"] = max(peaks["logical_bytes"], sum(
            item["logical_bytes"] for item in sizes.values()))
        entries = [item["allocated_bytes"] for item in sizes.values()]
        if any(value is None for value in entries):
            peaks["allocation_sample_gaps"] += 1
        else:
            peaks["allocated_bytes"] = max(peaks["allocated_bytes"] or 0, sum(entries))
    return sizes


def seed_reference(workspace, baseline, rows):
    stopped = Event()
    errors = Queue()
    output = {"logical_bytes": 0, "allocated_bytes": None, "allocation_sample_gaps": 0}
    paths = sqlite_files(workspace.db)

    def sample():
        try:
            while not stopped.is_set():
                sample_disk(paths, output)
                stopped.wait(0.05)
        except Exception as error:
            errors.put(error)

    observer = Thread(target=sample, daemon=True)
    observer.start()
    try:
        scope, seed = preview.seed_metadata(workspace, baseline, rows)
        add_controls(workspace, scope)
    finally:
        stopped.set()
        observer.join(5)
    fixture.require(not observer.is_alive() and errors.empty(),
                    f"SQLite fixture disk sampling failed: {None if errors.empty() else errors.get()}")
    steady = sample_disk(paths, output)
    return scope, {"seed": seed, "steady": steady, "build_peak_observed": output}


def export_generation(database, scope, output, digest):
    # The fixture producer writes SQLite. This exporter only has read access.
    with closing(sqlite3.connect(database.as_uri() + "?mode=ro", uri=True)) as db:
        db.execute("BEGIN")
        root, volume = db.execute(
            "SELECT root,root_volume FROM scope WHERE id=? AND generation=?",
            (scope["id"], scope["generation"]),
        ).fetchone()
        parents = db.execute(
            "SELECT id,relative,path_key FROM directory WHERE scope=? ORDER BY id",
            (scope["id"],),
        ).fetchall()
        indexes = {parent: index for index, (parent, _, _) in enumerate(parents)}
        total, = db.execute("SELECT COUNT(*) FROM entry WHERE scope=?", (scope["id"],)).fetchone()
        header = {"scope": scope["id"], "generation": scope["generation"], "root": root,
                  "volume": volume, "rows": total,
                  "directories": [{"relative": relative, "key": key}
                                  for _, relative, key in parents]}
        output.write(json.dumps(header, ensure_ascii=False, separators=(",", ":")).encode() + b"\n")
        count = 0
        for row in db.execute(
            "SELECT id,parent,name,name_key,extension,is_directory,size,created,modified,attributes,file_id "
            "FROM entry WHERE scope=? ORDER BY name_key,id", (scope["id"],),
        ):
            line = (row[0], indexes[row[1]], *row[2:5], bool(row[5]), *row[6:])
            encoded = json.dumps(line, ensure_ascii=False, separators=(",", ":")).encode() + b"\n"
            digest.update(encoded)
            output.write(encoded)
            count += 1
        fixture.require(count == total, "Synthetic export changed row count")


def build_snapshot(workspace, exe, snapshot, profile, scope, retained=()):
    workspace.verify_root()
    workspace.owned(snapshot)
    fixture.require(not snapshot.exists(), "Owned snapshot destination is occupied")
    started = time.perf_counter()
    child = subprocess.Popen(
        [str(exe), "build", str(snapshot)], cwd=profile, env=isolated_environment(profile),
        bufsize=64 * 1024, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        creationflags=subprocess.CREATE_NO_WINDOW,
    )
    workspace.active_workers.add(child)
    errors = Queue()
    diagnostic = {}
    digest = hashlib.sha256()
    snapshot_peaks = {"logical_bytes": 0, "allocated_bytes": None, "allocation_sample_gaps": 0}
    coexistence_peaks = dict(snapshot_peaks)
    coexistence_paths = [snapshot, *retained, *sqlite_files(workspace.db)]
    process_metrics = None

    def transfer():
        try:
            with child.stdin:
                export_generation(workspace.db, scope, child.stdin, digest)
        except Exception as error:
            errors.put(error)

    def capture(name, stream):
        diagnostic[name] = stream.read(DIAGNOSTIC_LIMIT + 1)

    workers = [Thread(target=transfer, daemon=True),
               Thread(target=capture, args=("stdout", child.stdout), daemon=True),
               Thread(target=capture, args=("stderr", child.stderr), daemon=True)]
    try:
        for thread in workers:
            thread.start()
        deadline = time.monotonic() + 180
        while child.poll() is None:
            fixture.require(time.monotonic() < deadline, "Owned snapshot build timed out")
            sample_disk([snapshot], snapshot_peaks)
            sample_disk(coexistence_paths, coexistence_peaks)
            if child.poll() is None:
                try:
                    process_metrics = counters(child)
                except RuntimeError:
                    if child.poll() is None:
                        raise
            Event().wait(0.05)
        for thread in workers:
            thread.join(5)
        fixture.require(not any(thread.is_alive() for thread in workers),
                        "An owned snapshot build pipe did not drain")
        fixture.require(child.returncode == 0 and errors.empty() and
                        all(len(blob) <= DIAGNOSTIC_LIMIT for blob in diagnostic.values()),
                        f"Snapshot build failed with exit {child.returncode}: "
                        f"{diagnostic.get('stderr', b'').decode('utf-8', errors='replace')} "
                        f"{None if errors.empty() else errors.get()}")
        final = sample_disk([snapshot], snapshot_peaks)
        sample_disk(coexistence_paths, coexistence_peaks)
        fixture.require(snapshot.name in final and final[snapshot.name]["allocated_bytes"] is not None,
                        "Owned snapshot allocation measurement is unavailable")
        try:
            process_metrics = counters(child)
            process_boundary = "Win32 counters at process exit"
        except RuntimeError:
            fixture.require(process_metrics is not None, "No build process counters were available")
            process_boundary = "last live sample; observed lower bound for process peak"
        return {"elapsed_ms": (time.perf_counter() - started) * 1000,
                "process_metrics_boundary": process_boundary,
                "includes": "process start, fixture SQLite export, pipe, persist and process exit",
                "fixture_row_stream_sha256": digest.hexdigest(),
                "snapshot_sha256": fixture.sha256(snapshot), "snapshot": final[snapshot.name],
                "snapshot_peak_observed": snapshot_peaks,
                "coexistence_peak_observed": coexistence_peaks,
                "coexistence_snapshot_files": [path.name for path in (snapshot, *retained)],
                **process_metrics}
    finally:
        if child.poll() is None:
            child.kill()
            child.wait(timeout=5)
        for thread in workers:
            if thread.ident is not None:
                thread.join(5)
        if child.poll() is not None:
            workspace.active_workers.discard(child)
        child.stdout.close()
        child.stderr.close()
        if snapshot.exists():
            workspace.files[snapshot] = fixture.identity(snapshot, False)


def add_controls(workspace, scope):
    with closing(sqlite3.connect(workspace.db)) as db:
        with db:
            root, = db.execute("SELECT root FROM scope WHERE id=?", (scope["id"],)).fetchone()
            parent = db.execute(
                "INSERT INTO directory(scope,relative,path_key) VALUES (?,?,?)",
                (scope["id"], "Δ-Abgleich", root.upper() + "\\Δ-ABGLEICH"),
            ).lastrowid
            # Two paths share an opaque identity and sort by stable row ID when folded keys tie.
            rows = (
                ("Résumé-Ω.pdf", "RÉSUMÉ-Ω.PDF", "PDF", 0, 145, 1_700_000_000_000,
                 1_700_000_000_000, 32, "00112233445566778899aabbccddeeff"),
                ("résumé-Ω.PDF", "RÉSUMÉ-Ω.PDF", "PDF", 0, 145, 1_700_000_000_000,
                 1_700_000_000_000, 32, "00112233445566778899aabbccddeeff"),
                ("no-size.pdf", "NO-SIZE.PDF", "PDF", 0, None, None, None, 32, None),
                ("control-folder", "CONTROL-FOLDER", "", 1, None, None, None, 16, None),
            )
            db.executemany(
                "INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,size,"
                "created,modified,attributes,file_id) VALUES (?,?,?,?,?,?,?,?,?,?,?)",
                ((scope["id"], parent, *row) for row in rows),
            )
            db.execute("UPDATE scope SET files=files+3,dirs=dirs+2 WHERE id=?", (scope["id"],))
        db.execute("PRAGMA wal_checkpoint(TRUNCATE)").fetchall()


def cases(rows, ranked_only=False):
    limit = 30
    rare = range(0, rows, 503)

    def names(indices):
        return [preview.synthetic_name(index) for index in islice(indices, limit)]

    narrow = {"extension": ".pdf", "path": "group-000", "min_bytes": 16,
              "created_after_ms": 1_700_000_000_000, "sort": "size", "descending": True}
    group_zero = range(0, rows, 192)
    by_size = sorted(group_zero, key=lambda index: (index % 997, index), reverse=True)
    rare_first = chain(rare, (i for i in range(rows) if i % 503))
    offset = rows // 2
    late = names(islice(rare_first, offset, None))
    order = ("Résumé-Ω.pdf", "résumé-Ω.PDF")
    original_cases = (
        ("exact", {"name": "rare-record-0000000.PDF", "exact": True}, 1,
         [preview.synthetic_name(0)], True),
        ("common", {"name": "record"}, rows, names(rare), True),
        ("rare", {"name": "rare-record"}, len(rare), names(rare), True),
        ("miss", {"name": "not-a-generated-file"}, 0, [], True),
        ("narrow", narrow, len(group_zero), names(by_size), True),
        ("broad", dict(narrow, path=f"synthetic-{rows}"), rows // 4 + 2, None, True),
        ("short_1", {"name": "Ω"}, 2, list(order), False),
        ("short_2", {"name": ".p"}, rows // 4 + 3, None, False),
        ("unicode_tie_desc", {"name": "réSUMÉ-ω.pdF", "exact": True, "descending": True}, 2,
         list(reversed(order)), False),
        ("nulls_last", {"path": "δ-abgleich", "sort": "size", "descending": True}, 4,
         [*reversed(order), "control-folder", "no-size.pdf"], False),
        ("nested_directory", {"path": "group-003/layer-0", "sort": "path"},
         len(range(3, rows, 192)), None, False),
        ("late_page", {"name": "record", "offset": offset}, rows, late, False),
        ("modified_range", {"modified_after_ms": 1_700_000_000_000,
                            "modified_before_ms": 1_700_000_000_004, "sort": "modified"},
         len(range(0, rows, 89)) + 2, None, False),
        ("directory", {"kind": "directory", "path": "δ-abgleich"}, 1, ["control-folder"], False),
    )
    if not ranked_only:
        return original_cases

    deep_offset = 4_500
    # Size is 16 + (row % 997); PDF rows are divisible by 4, with higher IDs
    # sorting first when sizes tie. The selected deep page precedes the
    # size-145 Unicode controls at both admitted fixture scales.
    def broad_rank():
        for remainder in range(996, -1, -1):
            first = remainder + 997 * (-remainder % 4)
            yield from reversed(range(first, rows, 4 * 997))

    deep_page = list(islice(broad_rank(), deep_offset, deep_offset + limit))
    fixture.require(len(deep_page) == limit and all(index % 997 > 129 for index in deep_page),
                    "The independent deep-page witness overlaps the Unicode size ties")
    largest = range(996, rows, 997)
    largest_name_order = chain((i for i in largest if i % 503 == 0),
                               (i for i in largest if i % 503 != 0))
    ranked_cases = (
        ("broad_deep", dict(narrow, path=f"synthetic-{rows}", offset=deep_offset),
         rows // 4 + 2, names(deep_page), True),
        ("metadata_name", {"min_bytes": 1_012, "sort": "name"},
         len(largest), names(largest_name_order), True),
        ("nulls_last_asc", {"path": "δ-abgleich", "sort": "size"}, 4,
         [*order, "no-size.pdf", "control-folder"], False),
    )
    timed = ("narrow", "broad", "nested_directory", "modified_range")
    return tuple((label, query, total, ordered, label in timed)
                 for label, query, total, ordered, _ in original_cases) + ranked_cases


def measure(session, request, expected, *, cold=False):
    before = {"cpu_ms": 0, "page_faults": 0} if cold else counters(session.child)
    started = session.started if cold else time.perf_counter()
    session.request(request)
    first, terminal, page_ms, total_ms = harness.body_pair(session, started)
    metrics = counters(session.child)
    metrics["cpu_ms"] -= before["cpu_ms"]
    metrics["page_faults"] = (metrics["page_faults"] - before["page_faults"]) & 0xFFFFFFFF
    harness.verify_pair(first, terminal, request, expected)
    return {"first_page_ms": page_ms, "terminal_ms": total_ms,
            "page_engine_ms": terminal["page_elapsed_ms"],
            "count_engine_ms": terminal["count_elapsed_ms"], **metrics}


def summarize(samples):
    return {"raw": samples, "statistics":
            {name: preview.distribution([item[name] for item in samples]) for name in samples[0]}}


def rotation(arms, trial):
    # Each complete rotation puts every arm in each position once.
    # Reverse the next cycle to vary the immediate neighbors as well.
    count = len(arms)
    order = tuple(reversed(arms)) if trial // count % 2 else tuple(arms)
    shift = trial % count
    return order[shift:] + order[:shift]


def warm_series(factories, request, expected, turns):
    samples = {arm: [] for arm in factories}
    with ExitStack() as stack:
        sessions = {arm: stack.enter_context(factory()) for arm, factory in factories.items()}
        for arm, session in sessions.items():
            measure(session, request, expected)
        for trial in range(turns):
            envelope = dict(request, query_id=request["query_id"] + trial + 1)
            for arm in rotation(factories, trial):
                samples[arm].append(measure(sessions[arm], envelope, expected))
        fixture.require(all(session.child.poll() is None for session in sessions.values()),
                        "A warm search process retired during matched measurement")
    return {arm: summarize(values) for arm, values in samples.items()}


def cold_series(factories, request, expected, turns):
    samples = {arm: [] for arm in factories}
    for trial in range(turns):
        envelope = dict(request, query_id=request["query_id"] + trial)
        for arm in rotation(factories, trial):
            with factories[arm]() as session:
                samples[arm].append(measure(session, envelope, expected, cold=True))
    return {arm: summarize(values) for arm, values in samples.items()}


def refuse_stale(factory, request, expected):
    with factory() as worker:
        worker.request(dict(request, query=dict(request["query"],
                                                generation=request["query"]["generation"] + 1)))
        harness.expect_refusal(worker)
        return measure(worker, request, expected)


def prove_separate(workspace, factory, request, expected):
    # Remove the active SQLite filenames from the isolated fixture namespace.
    fixture.require(not workspace.active_workers, "A fixture process still owns the reference store")
    parent = workspace.db.parent
    fixture.check_parents(parent)
    workspace.directories[parent] = fixture.identity(parent, True)
    originals = [path for path in sqlite_files(workspace.db) if path.exists()]
    fixture.require(workspace.db in originals, "The fixture SQLite reference was already missing")
    moved = []
    try:
        for path in originals:
            workspace.files[path] = fixture.identity(path, False)
            displaced = workspace.outside / ("held-" + path.name)
            workspace.move(path, displaced)
            moved.append((displaced, path))
        fixture.require(not any(path.exists() for path in sqlite_files(workspace.db)),
                        "SQLite default artifacts are still visible")
        with factory() as worker:
            return measure(worker, request, expected, cold=True)
    finally:
        for displaced, path in reversed(moved):
            workspace.move(displaced, path)


def qualify(workspace, baseline, candidate, rows, samples, cold_samples, native_reference=None,
            candidate_mode="serve", reference_mode="serve", ranked_only=False):
    fixture_budget = rows * (1536 if native_reference else 1280) + 1_073_741_824
    fixture.require(shutil.disk_usage(workspace.base).free >= fixture_budget,
                    "Insufficient fixture capacity for reference, export and reserve")
    source = fixture.source_witness(workspace.source)
    candidate_profile = workspace.root / "native"
    workspace.mkdir(candidate_profile)
    snapshot = workspace.root / "generation.rcidx"
    fixture.invoke(workspace, baseline, "scan", {"root": str(workspace.source)})
    scope, report = seed_reference(workspace, baseline, rows)
    workspace.report["sqlite"] = report
    digest = fixture.sha256(workspace.db)
    factories = {"baseline": lambda: harness.SearchSession(workspace, baseline)}
    if native_reference is not None:
        reference_profile = workspace.root / "native-reference"
        workspace.mkdir(reference_profile)
        reference_snapshot = workspace.root / "generation-reference.rcidx"
        workspace.report["native_reference"] = build_snapshot(
            workspace, native_reference, reference_snapshot, reference_profile, scope,
        )
        factories["native_reference"] = lambda: SnapshotSession(
            workspace, native_reference, reference_snapshot, reference_profile, reference_mode,
        )
        workspace.persist()
    workspace.report["native"] = build_snapshot(
        workspace, candidate, snapshot, candidate_profile, scope,
        retained=(reference_snapshot,) if native_reference is not None else (),
    )
    factories["candidate"] = lambda: SnapshotSession(
        workspace, candidate, snapshot, candidate_profile, candidate_mode,
    )
    if native_reference is not None:
        fixture.require(workspace.report["native_reference"]["fixture_row_stream_sha256"] ==
                        workspace.report["native"]["fixture_row_stream_sha256"],
                        "Native formats were not built from identical fixture rows")
        if workspace.report["native_reference_label"] == "fidx-v146":
            fixture.require(workspace.report["native_reference"]["snapshot_sha256"] ==
                            workspace.report["native"]["snapshot_sha256"],
                            "The candidate changed the frozen FIDX v146 snapshot bytes")
            workspace.report["checks"]["snapshot_bytes_match_v146"] = True
    fixtures = []
    for ordinal, (label, query, count, ordered, measured) in enumerate(cases(rows, ranked_only), 1):
        request = harness.query(scope, ordinal * 1000, limit=30, **query)
        expected = fixture.invoke(workspace, baseline, "search", request["query"])["result"]
        fixture.require(expected["total"] == count, f"Independent count failed for {label}")
        if ordered is not None:
            fixture.require([row["name"] for row in expected["rows"]] == ordered,
                            f"Independent known order failed for {label}")
        if label == "unicode_tie_desc":
            fixture.require(len({row["id"] for row in expected["rows"]}) == 2 and
                            len({row["file_id"] for row in expected["rows"]}) == 1 and
                            expected["rows"][0]["file_id"], "Synthetic alias witness changed")
        fixtures.append((label, request, expected, measured))
    aa_cases = ("narrow", "broad", "broad_deep") if ranked_only else ("common", "miss", "narrow")
    for label, request, expected, _ in fixtures:
        if label in aa_cases:
            for arm, record in (("baseline", "a_a"), ("native_reference", "native_reference_a_a")):
                if arm in factories:
                    factory = factories[arm]
                    workspace.report[record][label] = warm_series(
                        {"first": factory, "second": factory}, request, expected, min(samples, 7),
                    )
                    workspace.persist()
    for label, request, expected, measured in fixtures:
        turns = samples if measured else 1
        result = {"total": expected["total"], "ordered_rows": len(expected["rows"]),
                  **warm_series(factories, request, expected, turns)}
        if native_reference is not None:
            result["warm_order"] = [rotation(factories, trial) for trial in range(turns)]
        cold_cases = ("exact", "common", "miss", "narrow")
        if native_reference is not None:
            cold_cases += ("rare", "broad")
        if cold_samples and ((measured or label == "exact") if ranked_only else label in cold_cases):
            result["cold_process"] = cold_series(factories, request, expected, cold_samples)
            if native_reference is not None:
                result["cold_order"] = [rotation(factories, trial) for trial in range(cold_samples)]
        workspace.report["a_b"][label] = result
        workspace.persist()
    _, request, expected, _ = fixtures[0]
    for arm, factory in factories.items():
        if arm != "baseline":
            refuse_stale(factory, request, expected)
            prove_separate(workspace, factory, request, expected)
    fixture.require(fixture.sha256(workspace.db) == digest, "The fixture reference changed after export")
    profiles = [candidate_profile]
    if native_reference is not None:
        profiles.append(reference_profile)
    fixture.require(all(not list(fixture.nodes(profile)) for profile in profiles),
                    "A native reader created profile state")
    fixture.require(fixture.source_witness(workspace.source) == source, "Synthetic source changed")
    workspace.report["checks"].update(source_preserved=True, stale_refused=True,
                                      isolated_without_sqlite_names=True, sqlite_reference_unchanged=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("--native-reference", type=Path, help="exact qualified FIDX v1 or v146 executable")
    parser.add_argument("--candidate-mode", choices=("serve", "serve-remap"), default="serve")
    parser.add_argument("--reference-mode", choices=("serve", "serve-remap"), default="serve")
    parser.add_argument("--ranked-only-measurement", action="store_true",
                        help="Measure the metadata and ranked workloads and retain all parity checks")
    parser.add_argument("--rows", type=int, choices=(100_000, 1_000_000), default=100_000)
    parser.add_argument("--samples", type=int, choices=(3, 11, 21), default=21)
    parser.add_argument("--cold-samples", type=int, choices=(0, 3, 7, 21), default=3)
    args = parser.parse_args()
    baseline, candidate = args.baseline.resolve(strict=True), args.candidate.resolve(strict=True)
    fixture.require(fixture.sha256(baseline) == BASELINE_SHA256, "The baseline is not exact v144")
    native_reference = None
    if args.native_reference is not None:
        native_reference = args.native_reference.resolve(strict=True)
        native_reference_sha256 = fixture.sha256(native_reference)
        native_reference_label = NATIVE_REFERENCE_LABELS.get(native_reference_sha256)
        fixture.require(native_reference_label is not None, "The native reference is not exact v1 or v146")
        fixture.require(args.reference_mode == "serve" or native_reference_label == "fidx-v146",
                        "Only the FIDX v146 reference supports remap mode")
    elif args.reference_mode != "serve":
        parser.error("--reference-mode requires --native-reference")
    workspace = fixture.Workspace()
    workspace.report.update(
        schema=("reflexcore.file_intelligence.native_store_benchmark.v2" if native_reference
                else "reflexcore.file_intelligence.native_store_benchmark.v1"),
        fixture={"main_rows": args.rows, "control_entries": 4,
                 "generated_source_files": 0, "windows": str(sys.getwindowsversion()),
                 "samples": args.samples, "cold_samples": args.cold_samples,
                 "cache": "cold process only; no OS cache flush; interleaved arms",
                 "order": "balanced rotations with alternating direction per cycle",
                 "sample_scope": "child process only; no Studio or Python memory attribution",
                 "page_faults": "all Win32 process page faults; warm delta or cold cumulative",
                 "candidate_mode": args.candidate_mode,
                 "ranked_only_measurement": args.ranked_only_measurement},
        baseline_sha256=BASELINE_SHA256, candidate_sha256=fixture.sha256(candidate),
        harness_sha256=fixture.sha256(Path(__file__)), a_a={}, a_b={},
    )
    if native_reference is not None:
        workspace.report.update(native_reference_sha256=native_reference_sha256,
                                native_reference_label=native_reference_label,
                                native_reference_mode=args.reference_mode, native_reference_a_a={})
    workspace.persist()
    print(f"Qualification receipt: {workspace.report_path}", flush=True)
    try:
        qualify(workspace, baseline, candidate, args.rows, args.samples, args.cold_samples,
                native_reference, args.candidate_mode, args.reference_mode, args.ranked_only_measurement)
        workspace.report["status"] = "passed"
    except BaseException as error:
        workspace.report.update(status="failed", failure={"type": type(error).__name__,
                                                          "message": str(error)})
        raise
    finally:
        workspace.persist()
        try:
            fixture.owned_worker_shutdown(workspace)
            workspace.cleanup()
        except BaseException as error:
            workspace.report["cleanup"] = {"removed": False, "reason": str(error),
                                            "retained": str(workspace.root)}
            raise
        finally:
            workspace.persist()
    arms = 3 if native_reference is not None else 2
    print(f"Verified {len(workspace.report['a_b'])} matched native search cases across {arms} arms.",
          flush=True)


if __name__ == "__main__":
    main()
