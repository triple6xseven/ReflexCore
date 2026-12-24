"""Qualify the framed Windows File Intelligence search worker and measure process reuse."""

import argparse
import ctypes
from contextlib import closing
from ctypes import wintypes
import json
import msvcrt
import os
from pathlib import Path
from queue import Empty, Queue
import runpy
import struct
import sqlite3
import subprocess
from threading import Event, Semaphore, Thread
import time
from types import SimpleNamespace


PREVIEW_HARNESS = Path(__file__).with_name("Test-FileIntelligence-Preview.py")
preview = SimpleNamespace(**runpy.run_path(str(PREVIEW_HARNESS)))
fixture = preview.fixture
FRAME_LIMIT = 8 * 1024 * 1024
REQUEST_LIMIT = 64 * 1024
DIAGNOSTIC_LIMIT = 1024
QUERY_TIMEOUT = 16


def read_exact(stream, length, *, allow_end=False):
    data = bytearray()
    while len(data) < length:
        chunk = stream.read(length - len(data))
        if not chunk:
            if allow_end and not data:
                return None
            raise EOFError("The search response ended inside a frame")
        data.extend(chunk)
    return bytes(data)


def read_frame(stream):
    header = read_exact(stream, 5, allow_end=True)
    if header is None:
        return None
    tag = header[:1]
    fixture.require(tag in (b"P", b"F", b"E"), f"Unexpected response tag: {tag!r}")
    length, = struct.unpack_from("<I", header, 1)
    limit = DIAGNOSTIC_LIMIT if tag == b"E" else FRAME_LIMIT
    fixture.require(0 < length <= limit, "Out-of-bounds search response")
    payload = read_exact(stream, length).decode("utf-8")
    return tag, payload if tag == b"E" else json.loads(payload)


class SearchSession:
    """Own one child and read only when the test releases output pressure."""

    def __init__(self, workspace, exe):
        self.workspace = workspace
        self.responses = Queue(maxsize=1)
        self.release = Semaphore(0)
        self.stopping = Event()
        self.started = time.perf_counter()
        env = os.environ | {key: str(workspace.profile) for key in ("LOCALAPPDATA", "TEMP", "TMP")}
        env.pop("REFLEXCORE_QUEUE_MANIFEST", None)
        self.child = subprocess.Popen(
            [str(exe), "files", "search-session"], cwd=workspace.profile, env=env, bufsize=0,
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
            creationflags=subprocess.CREATE_NO_WINDOW,
        )
        workspace.active_workers.add(self.child)
        self.reader = Thread(target=self.collect, daemon=True)
        self.reader.start()

    def collect(self):
        while self.release.acquire():
            if self.stopping.is_set():
                return
            try:
                frame = read_frame(self.child.stdout)
                self.responses.put((frame, time.perf_counter()))
                if frame is None:
                    return
            except (OSError, EOFError, ValueError, RuntimeError) as error:
                self.responses.put((error, time.perf_counter()))
                return

    def request(self, envelope):
        payload = json.dumps(envelope, ensure_ascii=False).encode("utf-8")
        fixture.require(0 < len(payload) <= REQUEST_LIMIT, "Out-of-bounds fixture request")
        self.send_wire(struct.pack("<I", len(payload)) + payload)

    def send_wire(self, wire):
        remainder = memoryview(wire)
        while remainder:
            count = self.child.stdin.write(remainder)
            fixture.require(count, "Search request pipe stopped accepting bytes")
            remainder = remainder[count:]

    def receive(self):
        self.release.release()
        try:
            frame, received = self.responses.get(timeout=QUERY_TIMEOUT)
        except Empty as error:
            raise RuntimeError("The owned search reader did not receive a frame in time") from error
        if isinstance(frame, BaseException):
            raise frame
        return frame, received

    def blocked_output(self, tag):
        kernel = ctypes.WinDLL("kernel32", use_last_error=True)
        info = kernel.GetNamedPipeInfo
        info.argtypes = [wintypes.HANDLE] + [ctypes.POINTER(wintypes.DWORD)] * 4
        info.restype = wintypes.BOOL
        peek = kernel.PeekNamedPipe
        peek.argtypes = [wintypes.HANDLE, ctypes.c_void_p, wintypes.DWORD,
                         *([ctypes.POINTER(wintypes.DWORD)] * 3)]
        peek.restype = wintypes.BOOL
        pipe = msvcrt.get_osfhandle(self.child.stdout.fileno())
        inbound, outbound = wintypes.DWORD(), wintypes.DWORD()
        if not info(pipe, None, ctypes.byref(outbound), ctypes.byref(inbound), None):
            raise ctypes.WinError(ctypes.get_last_error())
        capacity = max(inbound.value, outbound.value)
        fixture.require(0 < capacity < 32_768, "Unknown Windows pipe allocation")
        prefix = ctypes.create_string_buffer(1)
        available = wintypes.DWORD()
        until = time.monotonic() + 5
        while self.child.poll() is None and time.monotonic() < until:
            if not peek(pipe, prefix, len(prefix), None, ctypes.byref(available), None):
                raise ctypes.WinError(ctypes.get_last_error())
            if available.value > capacity * 2:
                fixture.require(prefix.raw == tag, f"Blocked frame was not {tag!r}")
                return {"capacity_bytes": capacity, "queued_bytes": available.value}
            Event().wait(0.005)
        raise RuntimeError(f"No blocked {tag!r} frame on the owned Windows pipe")

    def close_input(self):
        if not self.child.stdin.closed:
            self.child.stdin.close()

    def close(self):
        self.close_input()
        try:
            self.child.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.child.kill()
            self.child.wait(timeout=5)
            raise RuntimeError("Owned search session did not retire on input closure")
        finally:
            self.stopping.set()
            self.release.release()
            self.reader.join(3)
            if self.child.poll() is not None:
                self.workspace.active_workers.discard(self.child)
            fixture.require(not self.reader.is_alive(), "The owned response reader did not stop")
            self.child.stdout.close()

    def __enter__(self):
        return self

    def __exit__(self, kind, value, trace):
        self.close()


def query(scope, identity, **options):
    return {"query_id": identity,
            "query": {"scope": scope["id"], "generation": scope["generation"], **options}}


def body_pair(session, started):
    first, first_time = session.receive()
    fixture.require(first and first[0] == b"P", f"Expected a provisional page, got {first}")
    terminal, final_time = session.receive()
    fixture.require(terminal and terminal[0] == b"F", f"Expected an exact result, got {terminal}")
    return first[1], terminal[1], (first_time - started) * 1000, (final_time - started) * 1000


def verify_pair(first, terminal, request, expected):
    preview.assert_parity({"exit": 0, "progress": [first], "result": terminal, "stderr": []},
                          first, request, expected)


def expect_refusal(session):
    answer, _ = session.receive()
    fixture.require(answer and answer[0] == b"E" and answer[1].strip(),
                    "A rejected query produced search data")


def reject_wire(workspace, exe, wire, *, disconnect=False):
    with SearchSession(workspace, exe) as session:
        try:
            session.send_wire(wire)
        except BrokenPipeError:
            fixture.require(not disconnect, "The partial frame was refused before EOF")
        if disconnect:
            session.close_input()
        session.child.wait(timeout=5)
        answer, _ = session.receive()
        fixture.require(session.child.returncode != 0 and (answer is None or answer[0] == b"E"),
                        "Broken framing published search data")
        return {"exit": session.child.returncode, "emitted_error": answer is not None}


def cancel_under_pressure(workspace, exe, request, *, terminal=False, deadline=False,
                          pipeline=False, session_factory=None):
    # Both storage backends must pass the same pressure/retirement assertions.
    with (session_factory() if session_factory else SearchSession(workspace, exe)) as session:
        started = time.perf_counter()
        session.request(request)
        if terminal:
            first, _ = session.receive()
            fixture.require(first and first[0] == b"P", "Expected one completed interim frame")
        pipe = session.blocked_output(b"F" if terminal else b"P")
        before_cancel = time.perf_counter()
        if pipeline:
            session.request({**request, "query_id": request["query_id"] + 1})
        elif not deadline:
            session.close_input()
        session.child.wait(timeout=QUERY_TIMEOUT if deadline else 5)
        stop_ms = (time.perf_counter() - (started if deadline else before_cancel)) * 1000
        # The pipe can contain a prefix already delivered before cancellation.
        # If cutoff occurs during that frame, the trusted parser refuses it.
        final_tags = []
        partial = False
        for _ in range(3):
            try:
                answer, _ = session.receive()
            except EOFError:
                partial = True
                break
            if answer is None:
                break
            final_tags.append(answer[0].decode("ascii"))
        fixture.require(session.child.returncode != 0 and "F" not in final_tags,
                        "A pressured session published a complete count or succeeded")
        return {"exit": session.child.returncode, "stop_ms": stop_ms, "deadline": deadline,
                "partial_frame": partial, "complete_frames": final_tags, "blocked_pipe": pipe}


def verify_reader_admission(workspace, exe):
    """Neither transport may bootstrap a profile after a stale selection."""
    db = workspace.db
    fixture.require(not any(workspace.profile.iterdir()), "Expected a new profile")
    request = {"scope": 1, "generation": 1}

    def unchanged(empty):
        if not empty:
            fixture.require(not any(workspace.profile.iterdir()), "Read created the index directory")
        else:
            fixture.require(fixture.identity(db, False) == identity and db.stat().st_size == 0
                            and list(db.parent.iterdir()) == [db], "Read changed an empty index")

    with SearchSession(workspace, exe) as worker:
        for serial, empty in enumerate((False, True), 1):
            if empty:
                db.parent.mkdir(parents=True)
                db.touch(exist_ok=False)
                identity = fixture.identity(db, False)
            page = {"query_id": serial, "query": request}
            worker.request(page)
            expect_refusal(worker)
            unchanged(empty)
            for verb, body in (("search", request), ("search-preview", page),
                               ("inspect", dict(request, id=1)), ("storage", {"scope": 1}),
                               ("delta", dict(request, action="status", baseline=None)),
                               ("monitor", {"scope": 1, "mode": "paused"}), ("watch", {"scope": 1}),
                               ("scan", {"unexpected": True}), ("scan", {"root": str(workspace.source / "absent")})):
                fixture.invoke(workspace, exe, verb, body, success=False)
                unchanged(empty)
            removed = fixture.invoke(workspace, exe, "remove", {"scope": 1}, success=not empty)
            listed = fixture.invoke(workspace, exe, "agent-scopes", {}, success=not empty)
            if not empty:
                fixture.require(removed["result"] == {"removed": False} and listed["result"] == {"scopes": []},
                                "A missing index must have no scope to remove or offer the Agent")
            unchanged(empty)
            scopes = fixture.invoke(workspace, exe, "scopes", {}, success=not empty)
            if not empty:
                fixture.require(scopes["result"] == {"scopes": [], "index_bytes": 0, "cache": "snapshot"},
                                "Missing profile did not return the empty scope list")
            unchanged(empty)
    workspace.report["checks"]["read_only_admission"] = {
        "absent_profile_unchanged": True, "empty_file_unchanged": True,
    }
    workspace.persist()


def qualify(workspace, candidate):
    verify_reader_admission(workspace, candidate)
    preview.create_source(workspace)
    prior = fixture.source_witness(workspace.source)
    outside = fixture.source_witness(workspace.outside)
    scope = fixture.invoke(workspace, candidate, "scan", {"root": str(workspace.source)})["result"]
    original_monitor = scope["monitoring"]
    checks = workspace.report["checks"]
    on_disk = {"name": "RÉSUMÉ-ω.pdf", "exact": True}
    idle = SearchSession(workspace, candidate)

    with idle:
        started = time.perf_counter()
        pid = idle.child.pid
        for serial, options in enumerate((on_disk, {"name": "missing-only-owned-file"},
                                          {"name": "same", "sort": "path", "offset": 1}), 1):
            request = query(scope, serial, **options)
            expected = fixture.invoke(workspace, candidate, "search", request["query"])["result"]
            idle.request(request)
            first, terminal, _, _ = body_pair(idle, started)
            verify_pair(first, terminal, request, expected)
            fixture.require(idle.child.pid == pid and idle.child.poll() is None,
                            "One completed query retired the process")

        # A stale query remains unequivocally an error on the same connection.
        idle.request(query(scope, 4, generation=scope["generation"] + 1))
        expect_refusal(idle)
        idle.request(query(scope, 5, unknown=True))
        expect_refusal(idle)
        idle.send_wire(struct.pack("<I", 2) + b"{]")
        expect_refusal(idle)
        request = query(scope, 6, **on_disk)
        expected = fixture.invoke(workspace, candidate, "search", request["query"])["result"]
        idle.request(request)
        first, terminal, _, _ = body_pair(idle, started)
        verify_pair(first, terminal, request, expected)
        fixture.require(terminal["total"] == 1 and terminal["rows"][0]["name"] == "Résumé-Ω.PDF",
                        "An independently known exact result changed")
        checks["same_pid_admissions"] = {"pid": pid, "accepted": 4, "refused": 3}

        # Request-owned pins must be released before a completed response.
        # Move only this fixture's index away; the idle process must neither
        # keep reading the old identity nor recreate a missing directory.
        parent = workspace.db.parent
        offline = parent.with_name("file-intelligence-offline")
        workspace.verify_root()
        fixture.check_parents(parent)
        fixture.require(parent.is_relative_to(workspace.profile) and not offline.exists(),
                        "Expected an owned directory and unused offline path")
        index_identity = fixture.identity(parent, True)
        db_identity = fixture.identity(workspace.db, False)
        fixture.require(fixture.entry_stat(workspace.db).st_nlink == 1,
                        "Expected a private database fixture")
        os.rename(fixture.long_path(parent), fixture.long_path(offline))
        try:
            idle.request(query(scope, 7, **on_disk))
            expect_refusal(idle)
            fixture.require(not parent.exists(), "Read recreated an absent index directory")
        finally:
            workspace.verify_root()
            fixture.require(not parent.exists() and fixture.identity(offline, True) == index_identity,
                            "Offline directory identity changed or restore path occupied")
            os.rename(fixture.long_path(offline), fixture.long_path(parent))
        fixture.require(fixture.identity(parent, True) == index_identity
                        and fixture.identity(workspace.db, False) == db_identity,
                        "Restored directory or file identity changed")
        request = query(scope, 8, **on_disk)
        idle.request(request)
        first, terminal, _, _ = body_pair(idle, started)
        verify_pair(first, terminal, request, expected)

        # Fresh admission must validate both header values on every request.
        # A corrupt header may not produce a provisional or terminal result.
        def open_owned_db():
            workspace.verify_root()
            fixture.check_parents(parent)
            fixture.require(fixture.identity(parent, True) == index_identity
                            and fixture.identity(workspace.db, False) == db_identity
                            and fixture.entry_stat(workspace.db).st_nlink == 1,
                            "Database fixture identity changed")
            return sqlite3.connect(workspace.db.as_uri() + "?mode=rw", uri=True, isolation_level=None)

        for serial, pragma, original, bad in ((9, "application_id", 0x52434649, 0),
                                               (10, "user_version", 1, 999)):
            with closing(open_owned_db()) as db:
                fixture.require(db.execute(f"PRAGMA {pragma}").fetchone()[0] == original,
                                "Unexpected starting schema header")
                db.execute(f"PRAGMA {pragma}={bad}")
            try:
                idle.request(query(scope, serial, **on_disk))
                expect_refusal(idle)
                with closing(open_owned_db()) as db:
                    fixture.require(db.execute(f"PRAGMA {pragma}").fetchone()[0] == bad,
                                    "A read repaired an unsupported schema header")
            finally:
                with closing(open_owned_db()) as db:
                    db.execute(f"PRAGMA {pragma}={original}")
        request = query(scope, 11, **on_disk)
        idle.request(request)
        first, terminal, _, _ = body_pair(idle, started)
        verify_pair(first, terminal, request, expected)
        fixture.require(idle.child.pid == pid and idle.child.poll() is None,
                        "Fresh admission did not recover in the same process")
        checks["same_pid_fresh_admission"] = {"pid": pid, "missing_index_refused": True,
                                              "invalid_headers_refused": 2,
                                              "restored_index_accepted": True}

        # Run the rest while the previously used worker is idle.
        idle_at = time.perf_counter()
        idle_start_cpu = fixture.sample_worker(idle.child)["cpu_ms"]
        filters = {"name": "barrier", "limit": 35}
        barrier = query(scope, 12, **filters)
        expected = fixture.invoke(workspace, candidate, "search", barrier["query"])["result"]
        with SearchSession(workspace, candidate) as worker:
            worker.request(barrier)
            pipe = worker.blocked_output(b"P")
            workspace.write(workspace.source / "barrier-during-session.txt", b"Fixture writer")
            next_scope = fixture.invoke(workspace, candidate, "scan",
                                        {"root": str(workspace.source)})["result"]
            first, terminal, _, _ = body_pair(worker, worker.started)
            verify_pair(first, terminal, barrier, expected)
            fixture.require(terminal["total"] == 45 and next_scope["generation"] > scope["generation"],
                            "The admitted search did not preserve its older generation")
            worker.request(query(scope, 13, **filters))
            expect_refusal(worker)
            newest = query(next_scope, 14, **filters)
            readback = fixture.invoke(workspace, candidate, "search", newest["query"])["result"]
            worker.request(newest)
            first, terminal, _, _ = body_pair(worker, worker.started)
            verify_pair(first, terminal, newest, readback)
            fixture.require(terminal["total"] == 46, "The same process did not read the new snapshot")
        checks["wal_snapshot"] = {"old_generation": scope["generation"], "old_total": 45,
                                  "new_generation": next_scope["generation"], "new_total": 46,
                                  "blocked_pipe": pipe}
        workspace.persist()

        checks["framing_refusals"] = {
            "zero": reject_wire(workspace, candidate, struct.pack("<I", 0)),
            "oversize": reject_wire(workspace, candidate, struct.pack("<I", REQUEST_LIMIT + 1)),
            "partial_header": reject_wire(workspace, candidate, b"\x10\x00", disconnect=True),
            "partial_body": reject_wire(workspace, candidate, struct.pack("<I", 32) + b"{",
                                        disconnect=True),
        }

        # Superseding an unfinished search retires the session before a new one starts.
        checks["superseded_queries"] = [
            cancel_under_pressure(workspace, candidate, query(next_scope, serial, **filters))
            for serial in range(20, 23)
        ]
        checks["pipelining_refused"] = cancel_under_pressure(
            workspace, candidate, query(next_scope, 30, **filters), pipeline=True)
        checks["terminal_output_deadline"] = cancel_under_pressure(
            workspace, candidate, query(next_scope, 23, **filters), terminal=True, deadline=True)
        workspace.persist()

        with SearchSession(workspace, candidate) as crashed:
            crashed.request(query(next_scope, 24, **filters))
            crashed.blocked_output(b"P")
            crashed.child.kill()
            crashed.child.wait(timeout=5)
            retired_pid = crashed.child.pid
        with SearchSession(workspace, candidate) as recovered:
            request = query(next_scope, 25, **filters)
            recovered.request(request)
            first, terminal, _, _ = body_pair(recovered, recovered.started)
            verify_pair(first, terminal, request, readback)
            fixture.require(recovered.child.pid != retired_pid and terminal["total"] == 46,
                            "A new search did not recover from the dead process")
            checks["process_loss"] = {"retired_pid": retired_pid, "next_pid": recovered.child.pid,
                                      "recovered_total": terminal["total"]}

        idle.child.wait(timeout=max(5, 40 - (time.perf_counter() - idle_at)))
        elapsed = (time.perf_counter() - idle_at) * 1000
        fixture.require(idle.child.returncode == 0 and not idle.child.stdin.closed
                        and elapsed >= 25_000,
                        "Idle timeout must retire without requiring an input close")
        idle_end = fixture.sample_worker(idle.child)["cpu_ms"]
        checks["idle_retirement"] = {"observed_upper_bound_ms": elapsed,
                                     "native_idle_cpu_ms": None if None in (idle_start_cpu, idle_end)
                                     else idle_end - idle_start_cpu}

    after = fixture.source_witness(workspace.source)
    fixture.require(all(after[key] == value for key, value in prior.items())
                    and len(after) == len(prior) + 1
                    and fixture.source_witness(workspace.outside) == outside,
                    "Unexpected changes to a fixture source or outside control")
    retained, _ = fixture.current_scope(workspace, candidate, scope["id"])
    fixture.require(retained["generation"] == next_scope["generation"]
                    and retained["monitoring"] == original_monitor,
                    "Session lifecycle changed the saved snapshot or monitoring")
    checks["source_preserved"] = True
    checks["monitoring_preference_preserved"] = True
    with SearchSession(workspace, candidate) as worker:
        worker.close_input()
        worker.child.wait(timeout=5)
        fixture.require(worker.child.returncode == 0, "Owner EOF during idle did not retire cleanly")
        checks["owner_eof"] = {"exit": worker.child.returncode}
    workspace.persist()


def native_metrics(process, before_cpu=0):
    measurements = fixture.sample_worker(process)
    fixture.require(all(value is not None for value in measurements.values()),
                    "Windows did not provide CPU and working-set measurements")
    return {"cpu_ms": measurements["cpu_ms"] - before_cpu,
            "native_lifetime_peak_working_set_bytes": measurements["peak_working_set_bytes"]}


def measure_session(session, request, expected, *, cold=False):
    before_cpu = 0 if cold else fixture.sample_worker(session.child)["cpu_ms"]
    fixture.require(before_cpu is not None, "Warm process CPU accounting is missing")
    started = session.started if cold else time.perf_counter()
    session.request(request)
    first, terminal, first_ms, count_ms = body_pair(session, started)
    measurements = native_metrics(session.child, before_cpu)
    verify_pair(first, terminal, request, expected)
    return {"first_page_ms": first_ms, "terminal_count_ms": count_ms,
            "page_engine_ms": terminal["page_elapsed_ms"],
            "count_engine_ms": terminal["count_elapsed_ms"], **measurements}


def measure_one_shot(workspace, exe, request, expected):
    worker = fixture.Worker(workspace, exe, "search-preview", request)
    first, first_ms = preview.await_preview(worker)
    run = worker.finish(timeout=QUERY_TIMEOUT)
    verify_pair(first, run["result"], request, expected)
    fixture.require(run["exit"] == 0 and run["cpu_ms"] is not None
                    and run["peak_working_set_bytes"] is not None, "Incomplete prior process witness")
    terminal = run["result"]
    return {"first_page_ms": first_ms, "terminal_count_ms": run["elapsed_ms"],
            "page_engine_ms": terminal["page_elapsed_ms"], "count_engine_ms": terminal["count_elapsed_ms"],
            "cpu_ms": run["cpu_ms"], "native_lifetime_peak_working_set_bytes": run["peak_working_set_bytes"]}


def benchmark(workspace, baseline, candidate, rows, samples):
    scope, output = preview.seed_metadata(workspace, candidate, rows)
    workspace.report["benchmark"] = output
    output["queries"] = {}
    workspace.persist()
    combined = sorted(range(0, rows, 192), key=lambda index: (index % 997, index), reverse=True)
    cases = (
        ("exact", {"name": "rare-record-0000000.PDF", "exact": True}, 1, [0]),
        ("common", {"name": "record"}, rows, list(range(0, 503 * 30, 503))),
        ("no_match", {"name": "no-indexed-item-has-this-text"}, 0, []),
        ("combined", {"extension": "pdf", "path": "group-000", "min_bytes": 16,
                      "created_after_ms": 1_700_000_000_000, "sort": "size", "descending": True},
         len(combined), combined[:30]),
    )
    for ordinal, (label, filters, matches, indexes) in enumerate(cases):
        expected = fixture.invoke(workspace, baseline, "search",
                                  query(scope, 1, limit=30, **filters)["query"])["result"]
        fixture.require(expected["total"] == matches and [row["name"] for row in expected["rows"]]
                        == [preview.synthetic_name(index) for index in indexes],
                        f"Independent synthetic ordering or count failed: {label}")
        modes = ("one_shot", "cold_session", "warm_session")
        values = {mode: [] for mode in modes}
        with SearchSession(workspace, candidate) as warm:
            for iteration in range(samples + 1):
                request = query(scope, 10_000 + ordinal * 128 + iteration, limit=30, **filters)
                order = iteration % len(modes)
                for mode in modes[order:] + modes[:order]:
                    if mode == "one_shot":
                        result = measure_one_shot(workspace, baseline, request, expected)
                    elif mode == "cold_session":
                        with SearchSession(workspace, candidate) as cold:
                            result = measure_session(cold, request, expected, cold=True)
                    else:
                        result = measure_session(warm, request, expected)
                    if iteration:
                        values[mode].append(result)
            fixture.require(warm.child.poll() is None, "Warm worker did not survive matched requests")
            output["queries"][label] = {"matches": matches, "warm_pid": warm.child.pid,
                                       "warmups_per_mode": 1}
        for mode, found in values.items():
            output["queries"][label][mode] = {
                "measurements": found,
                **{field: preview.distribution([item[field] for item in found])
                   for field in found[0]},
            }
        workspace.persist()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--baseline", type=Path, help="Verified one-shot preview executable")
    parser.add_argument("--scale", type=int, choices=(100_000, 1_000_000))
    parser.add_argument("--samples", type=int, default=21)
    args = parser.parse_args()
    fixture.require(os.name == "nt" and 21 <= args.samples <= 63, "Use a bounded Windows run")
    candidate = args.candidate.resolve(strict=True)
    baseline = args.baseline.resolve(strict=True) if args.baseline else candidate
    for path in (baseline, candidate):
        fixture.require(path.name.casefold() == "reflexcore.exe", "Unexpected executable")
    workspace = fixture.Workspace()
    workspace.report.update({
        "schema": "reflexcore.file_intelligence.search_session_qualification.v1",
        "binary_sha256": fixture.sha256(candidate),
        "baseline_sha256": fixture.sha256(baseline),
        "harness_sha256": fixture.sha256(Path(__file__).resolve()),
        "preview_harness_sha256": fixture.sha256(PREVIEW_HARNESS.resolve()),
        "base_harness_sha256": fixture.sha256(preview.HARNESS.resolve()),
        "method": {
            "cache": "Same generated metadata and OS cache. Cold means a new process.",
            "latency": "Initial response readback and terminal exact count; one-shot count follows exit.",
            "resource_boundary": "Native process handle including all threads; the fixture, Studio and any descendants are outside the measurement.",
            "source": "Controlled generated files and SQLite metadata. No real-drive qualification.",
        },
    })
    workspace.persist()
    print(f"Owned test root: {workspace.root}\nQualification receipt: {workspace.report_path}", flush=True)
    try:
        qualify(workspace, candidate)
        if args.scale:
            benchmark(workspace, baseline, candidate, args.scale, args.samples)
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
            workspace.report["cleanup"] = {"removed": False, "reason": str(error),
                                            "retained": str(workspace.root)}
            raise
        finally:
            workspace.persist()
    print(json.dumps(workspace.report["checks"], indent=2, ensure_ascii=True), flush=True)


if __name__ == "__main__":
    main()
