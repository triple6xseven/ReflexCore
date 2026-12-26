"""Qualify FIDX watch policy, restart, and stale recovery on owned NTFS files."""

import argparse
from contextlib import contextmanager
import json
import os
from pathlib import Path
from queue import Queue
import runpy
import subprocess
from threading import Event, Thread
import time
from types import SimpleNamespace


fresh = SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name("Test-FidxFreshness.py"))))
active, fixture, scope = fresh.active, fresh.fixture, fresh.scope
CONTROL = ".fidx-monitor.log"


class MonitorWorker(fresh.FreshnessWorker):
    def __init__(self, workspace, exe, store, generation, revision, request):
        self.workspace = workspace
        self.events = Queue(maxsize=256)
        self.progress = []
        self.stderr_size = 0
        self.diagnostic = []
        self.output = b""
        self.output_ready = Event()
        self.operation = f"monitor {request}"
        self.started = time.perf_counter()
        self.preexisting_stages = set(store.glob(".reflex-fidx-*.fidx-partial"))
        self.child = subprocess.Popen(
            [str(exe), "monitor-run", str(workspace.source), str(store), str(scope),
             str(generation), str(revision), request],
            cwd=workspace.profile, env=fresh.native.isolated_environment(workspace.profile),
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            creationflags=subprocess.CREATE_NO_WINDOW,
        )
        workspace.active_workers.add(self.child)
        self.stage = store / f".reflex-fidx-{self.child.pid}.fidx-partial"
        self.readers = [Thread(target=self.read_stderr, daemon=True),
                        Thread(target=self.read_stdout, daemon=True)]
        for reader in self.readers:
            reader.start()

    def read_stdout(self):
        first = self.child.stdout.readline(fixture.OUTPUT_LIMIT + 1)
        self.output = first
        self.output_ready.set()
        if len(first) <= fixture.OUTPUT_LIMIT:
            self.output += self.child.stdout.read(fixture.OUTPUT_LIMIT + 1 - len(first))
        if len(self.output) > fixture.OUTPUT_LIMIT:
            while self.child.stdout.read(65536):
                pass

    def await_reply(self):
        fixture.require(self.output_ready.wait(15) and self.output and self.child.poll() is None,
                        f"Run did not acknowledge a live watcher: {self.diagnostic[-4:]}")
        return json.loads(self.output), (time.perf_counter() - self.started) * 1000


@contextmanager
def monitor(workspace, exe, store, generation, revision, request):
    worker = MonitorWorker(workspace, exe, store, generation, revision, request)
    try:
        yield worker
    finally:
        if worker.child.poll() is None:
            worker.stop()
            try:
                worker.child.wait(timeout=5)
            except subprocess.TimeoutExpired:
                worker.child.kill()
                worker.child.wait(timeout=5)
        for reader in worker.readers:
            reader.join(3)
            fixture.require(not reader.is_alive(), "A monitor collector did not stop")
        worker.stop()
        worker.child.stdout.close()
        worker.child.stderr.close()
        workspace.active_workers.discard(worker.child)
        control = store / CONTROL
        if control.exists():
            remember_control(workspace, control)


def verify_status(reply, generation, revision, mode, state, reason=None):
    actual = (reply["scope"], reply["generation"], reply["revision"], reply["mode"], reply["status"])
    fixture.require(actual == (scope, generation, revision, mode, state)
                    and (reason is None or reason == reply["reason"]),
                    f"Unexpected independent lifecycle state: {reply}")


def control(workspace, exe, operation, store, *tail, success=True):
    result = active.command(workspace, exe, f"monitor-{operation}",
                            workspace.source, store, scope, *tail, success=success)
    path = store / CONTROL
    if path.exists():
        remember_control(workspace, path)
    if not success:
        return result
    reply, elapsed_ms = result
    return {"result": reply, "elapsed_ms": elapsed_ms}


def read_status(workspace, exe, store, generation, revision, mode, state, reason=None):
    result = control(workspace, exe, "status", store)
    verify_status(result["result"], generation, revision, mode, state, reason)
    return result


def publish_and_read(workspace, exe, store, worker, generation, revision):
    worker.await_watch(generation)
    stage = worker.checkpoint()
    final = active.generation_path(store, generation + 1)
    fixture.require(not final.exists(), "Monitor exposed a generation before publish authorization")
    worker.permit(stage)
    reply, elapsed_ms = worker.await_reply()
    active.remember_publication(workspace, final, stage)
    verify_status(reply, generation + 1, revision, "enabled", "monitoring", "watching")
    verified = read_status(workspace, exe, store, generation + 1, revision,
                           "enabled", "monitoring", "watching")
    return {"reply": reply, "terminal_ms": elapsed_ms, "stage": stage, "independent": verified}


def protected_pair(workspace, exe, store, current):
    pair, _ = active.read_active(workspace, exe, store, current, current - 1)
    return pair, active.digest_pair(store, current)


def verify_unchanged(workspace, exe, store, generation, pair, source):
    fixture.require(protected_pair(workspace, exe, store, generation) == pair
                    and not active.generation_path(store, generation + 1).exists()
                    and fixture.source_witness(workspace.source) == source,
                    "Lifecycle operation changed the sealed pair or its source")


def remember_control(workspace, file):
    workspace.owned(file)
    fixture.require(file.is_file() and not file.is_symlink(),
                    "Watch policy did not use an ordinary owned control file")
    identity = fixture.identity(file, False)
    fixture.require(workspace.files.get(file, identity) == identity, "Monitor control identity changed")
    workspace.files[file] = identity


def verify_rows(workspace, exe, store, expected):
    return {
        generation: fresh.check_snapshot(workspace, exe, store, generation, rows)
        for generation, rows in expected.items()
    }


def assert_owned_release(worker):
    result = worker.finish(timeout=5)
    fixture.require(worker.child.poll() is not None, "A revoked watcher remained alive")
    return result


def test_lifecycle(workspace, exe, store, expected):
    source = workspace.source
    checks = workspace.report["checks"]
    checks["initial_status"] = read_status(workspace, exe, store, 2, 0, "stopped", "stopped", "operator")
    checks["resume_while_stopped_initial"] = control(workspace, exe, "run", store, 2, 0, "resume", success=False)

    with monitor(workspace, exe, store, 2, 0, "start") as watcher:
        checks["first_start"] = publish_and_read(workspace, exe, store, watcher, 2, 1)
        expected[3] = expected[2].copy()
        checks["second_owner_refused"] = control(workspace, exe, "run", store, 3, 1, "resume", success=False)
        read_status(workspace, exe, store, 3, 1, "enabled", "monitoring", "watching")
        pair = protected_pair(workspace, exe, store, 3)
        fixture.require(watcher.child.poll() is None, "Duplicate request stopped the exact live watcher")
        requested = time.perf_counter()
        checks["pause"] = control(workspace, exe, "pause", store, 1)
        checks["pause_worker_exit"] = assert_owned_release(watcher)
        checks["pause_request_to_exit_ms"] = (time.perf_counter() - requested) * 1000
    checks["paused_restart"] = read_status(workspace, exe, store, 3, 2, "paused", "paused", "operator")
    fixture.require(not workspace.active_workers, "Pause leaked a native owner")
    workspace.overwrite(source / "kept.txt", b"changed during pause")
    workspace.delete(source / "discard.txt")
    workspace.write(source / "paused.txt", b"missed")
    during_pause = fixture.source_witness(source)
    checks["paused_after_source_edit"] = read_status(workspace, exe, store, 3, 2, "paused", "paused", "operator")
    verify_unchanged(workspace, exe, store, 3, pair, during_pause)
    fresh.check_snapshot(workspace, exe, store, 3, expected[3])

    with monitor(workspace, exe, store, 3, 2, "resume") as watcher:
        checks["resume_after_pause"] = publish_and_read(workspace, exe, store, watcher, 3, 3)
        expected[4] = {"kept.txt": 20, "paused.txt": 6}
        fresh.check_snapshot(workspace, exe, store, 4, expected[4])
        fixture.require(fixture.source_witness(source) == during_pause,
                        "Reconciliation modified the indexed source")
        pair = protected_pair(workspace, exe, store, 4)
        watcher.child.kill()
        checks["killed_owner"] = assert_owned_release(watcher)
        fixture.require(checks["killed_owner"]["exit"] != 0, "The terminated owner reported a normal exit")
    checks["stale_after_restart"] = read_status(workspace, exe, store, 4, 3, "enabled", "stale", "owner_lost")
    workspace.move(source / "paused.txt", source / "offline.txt")
    workspace.write(source / "missed-owner.txt", b"unobserved")
    during_loss = fixture.source_witness(source)
    with fresh.worker(workspace, exe, "watch-check", store, 4) as diagnostic:
        diagnostic.await_watch(4)
        checks["idle_restarted_probe"] = diagnostic.finish()
        fresh.check_status(checks["idle_restarted_probe"], 4, "no_hint_observed", "timeout")
    checks["still_stale"] = read_status(workspace, exe, store, 4, 3, "enabled", "stale", "owner_lost")
    verify_unchanged(workspace, exe, store, 4, pair, during_loss)
    fresh.check_snapshot(workspace, exe, store, 4, expected[4])

    with monitor(workspace, exe, store, 4, 3, "resume") as watcher:
        checks["resume_after_owner_loss"] = publish_and_read(workspace, exe, store, watcher, 4, 4)
        expected[5] = {"kept.txt": 20, "offline.txt": 6, "missed-owner.txt": 10}
        fresh.check_snapshot(workspace, exe, store, 5, expected[5])
        pair = protected_pair(workspace, exe, store, 5)
        fixture.require(watcher.child.poll() is None, "Watcher stopped before the external event control")
        workspace.write(source / "native-event.txt", b"changed")
        after_event = fixture.source_witness(source)
        checks["native_event_exit"] = assert_owned_release(watcher)
    checks["stale_after_native_event"] = read_status(workspace, exe, store, 5, 4, "enabled", "stale", "events")
    verify_unchanged(workspace, exe, store, 5, pair, after_event)

    with monitor(workspace, exe, store, 5, 4, "resume") as pending:
        pending.await_watch(5)
        stage = pending.checkpoint()
        checks["staged_resume"] = read_status(workspace, exe, store, 5, 5,
                                             "enabled", "stale", "reconcile_required")
        checks["stop_while_staged"] = control(workspace, exe, "stop", store, 5)
        read_status(workspace, exe, store, 5, 6, "stopped", "stopped", "operator")
        pending.permit(stage)
        refused = pending.finish(timeout=10)
        fixture.require(refused["exit"] != 0 and refused["result"] is None
                        and "The FIDX monitoring request changed before publication" in refused["stderr"]
                        and not pending.stage.exists(), f"Stop failed to revoke an exact pending resume: {refused}")
        checks["revoked_resume"] = refused
    checks["stale_control_refused"] = control(workspace, exe, "pause", store, 5, success=False)
    checks["stopped_restart"] = read_status(workspace, exe, store, 5, 6, "stopped", "stopped", "operator")
    verify_unchanged(workspace, exe, store, 5, pair, after_event)
    fixture.require(not workspace.active_workers, "Stop leaked a native owner")

    workspace.write(source / "while-stopped.txt", b"offline")
    while_stopped = fixture.source_witness(source)
    checks["resume_while_stopped"] = control(workspace, exe, "run", store, 5, 6, "resume", success=False)
    read_status(workspace, exe, store, 5, 6, "stopped", "stopped", "operator")
    verify_unchanged(workspace, exe, store, 5, pair, while_stopped)
    with monitor(workspace, exe, store, 5, 6, "start") as watcher:
        checks["start_after_stop"] = publish_and_read(workspace, exe, store, watcher, 5, 7)
        expected[6] = expected[5] | {"native-event.txt": 7, "while-stopped.txt": 7}
        fresh.check_snapshot(workspace, exe, store, 6, expected[6])
        pair = protected_pair(workspace, exe, store, 6)
        fixture.require(watcher.child.poll() is None, "Watcher stopped before the Stop request")
        requested = time.perf_counter()
        checks["stop_live"] = control(workspace, exe, "stop", store, 7)
        checks["stop_worker_exit"] = assert_owned_release(watcher)
        checks["stop_request_to_exit_ms"] = (time.perf_counter() - requested) * 1000
    checks["stop_live_restart"] = read_status(workspace, exe, store, 6, 8, "stopped", "stopped", "operator")
    verify_unchanged(workspace, exe, store, 6, pair, while_stopped)
    checks["verified_rows"] = verify_rows(workspace, exe, store, expected)

    control_file = store / CONTROL
    alias = source / "owned-control-alias.log"
    workspace.hardlink(control_file, alias)
    pinned_control = fresh.direct.signature(control_file)
    source_with_alias = fixture.source_witness(source)
    checks["control_alias_status_refused"] = control(workspace, exe, "status", store, success=False)
    checks["control_alias_start_refused"] = control(workspace, exe, "run", store, 6, 8, "start", success=False)
    fixture.require(fresh.direct.signature(control_file) == pinned_control
                    and fresh.direct.file_identity(control_file, False) == fresh.direct.file_identity(alias, False),
                    "A hard-linked control mutation changed an indexed source")
    verify_unchanged(workspace, exe, store, 6, pair, source_with_alias)
    workspace.delete(alias)
    read_status(workspace, exe, store, 6, 8, "stopped", "stopped", "operator")
    verify_unchanged(workspace, exe, store, 6, pair, while_stopped)

    old_id = fresh.direct.refresh.directory_identity(source)
    retired = workspace.outside / "retired-source"
    fresh.direct.refresh.move_root(workspace, source, retired)
    workspace.mkdir(source)
    workspace.write(source / "foreign.txt", b"replacement")
    fixture.require(old_id != fresh.direct.refresh.directory_identity(source),
                    "The replacement did not create an independent path identity")
    replacement = fixture.source_witness(source)
    checks["replacement_status"] = read_status(workspace, exe, store, 6, 8, "stopped", "unavailable", "source_changed")
    checks["replacement_start_refused"] = control(workspace, exe, "run", store, 6, 8, "start", success=False)
    verify_unchanged(workspace, exe, store, 6, pair, replacement)

    # Inject a truncated final control record. This models interrupted
    # journal bytes independently from the actual owner-kill test above.
    previous_control = control_file.read_bytes()
    fixture.require(previous_control.endswith(b"\n"), "Expected complete control records before the control test")
    workspace.overwrite(control_file, previous_control + b'{"revision":9')
    interrupted = fresh.direct.signature(control_file)
    refusal = control(workspace, exe, "status", store, success=False)
    fixture.require("Incomplete FIDX monitor control record" in refusal["stderr"]
                    and fresh.direct.signature(control_file) == interrupted,
                    "An incomplete control record was accepted or overwritten")
    checks["incomplete_control_refused"] = refusal
    verify_unchanged(workspace, exe, store, 6, pair, replacement)
    fixture.require(fixture.source_witness(retired) == while_stopped and not workspace.active_workers
                    and not list(fixture.nodes(workspace.profile)) and not workspace.db.exists(),
                    "Lifecycle touched the original files, spawned an orphan, or wrote private profile data")
    checks["source_unchanged_by_fidx"] = True


def qualify(workspace, exe):
    source = workspace.source
    store = workspace.root / "owned-fidx-store"
    checks = workspace.report["checks"]
    workspace.write(source / "kept.txt", b"v1")
    workspace.write(source / "discard.txt", b"unchanged")
    active.initialize(workspace, exe, source, store)
    initial = fixture.source_witness(source)
    checks["bootstrap"] = active.publish(workspace, exe, store, 0)
    fixture.require(fixture.source_witness(source) == initial, "Bootstrap modified its source")
    workspace.overwrite(source / "kept.txt", b"version two")
    second = fixture.source_witness(source)
    checks["second_generation"] = active.publish(workspace, exe, store, 1)
    fixture.require(initial != second and fixture.source_witness(source) == second,
                    "The independent size change was missing or the scan changed its source")
    expected = {1: {"kept.txt": 2, "discard.txt": 9}, 2: {"kept.txt": 11, "discard.txt": 9}}
    verify_rows(workspace, exe, store, expected)
    test_lifecycle(workspace, exe, store, expected)


def qualify_expiry(workspace, exe):
    source = workspace.source
    store = workspace.root / "owned-fidx-store"
    checks = workspace.report["checks"]
    workspace.write(source / "original.txt", b"before")
    active.initialize(workspace, exe, source, store)
    original = fixture.source_witness(source)
    checks["bootstrap"] = active.publish(workspace, exe, store, 0)
    fixture.require(fixture.source_witness(source) == original, "Bootstrap modified its source")
    with monitor(workspace, exe, store, 1, 0, "start") as watcher:
        checks["start"] = publish_and_read(workspace, exe, store, watcher, 1, 1)
        pair = protected_pair(workspace, exe, store, 2)
        checks["expired_exit"] = watcher.finish(timeout=40)
        fixture.require(checks["expired_exit"]["exit"] == 0 and watcher.child.poll() is not None
                        and checks["expired_exit"]["elapsed_ms"] >= 29000,
                        "The quiet watcher did not complete its bounded lifetime")
    checks["expiry_restart"] = read_status(workspace, exe, store, 2, 1, "enabled", "stale", "watch_expired")
    verify_unchanged(workspace, exe, store, 2, pair, original)
    workspace.write(source / "after-expiry.txt", b"offline")
    after_expiry = fixture.source_witness(source)
    checks["expiry_after_edit"] = read_status(workspace, exe, store, 2, 1, "enabled", "stale", "watch_expired")
    verify_unchanged(workspace, exe, store, 2, pair, after_expiry)
    expected = {2: {"original.txt": 6}, 3: {"original.txt": 6, "after-expiry.txt": 7}}
    fresh.check_snapshot(workspace, exe, store, 2, expected[2])
    with monitor(workspace, exe, store, 2, 1, "resume") as watcher:
        checks["resume_after_expiry"] = publish_and_read(workspace, exe, store, watcher, 2, 2)
        checks["stop"] = control(workspace, exe, "stop", store, 2)
        checks["stop_worker_exit"] = assert_owned_release(watcher)
    checks["stopped_restart"] = read_status(workspace, exe, store, 3, 3, "stopped", "stopped", "operator")
    checks["verified_rows"] = verify_rows(workspace, exe, store, expected)
    fixture.require(fixture.source_witness(source) == after_expiry and not workspace.active_workers
                    and not list(fixture.nodes(workspace.profile)) and not workspace.db.exists(),
                    "Expiry qualification changed its source, retained a worker, or wrote private profile data")
    checks["source_unchanged_by_fidx"] = True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--sha256", required=True, help="Expected exact FIDX candidate digest")
    parser.add_argument("--expiry-only", action="store_true", help="Exercise the real bounded idle watch window")
    args = parser.parse_args()
    candidate = args.candidate.resolve(strict=True)
    digest = args.sha256.lower()
    fixture.require(os.name == "nt" and fixture.sha256(candidate) == digest, "Use the pinned Windows candidate")
    workspace = fixture.Workspace()
    schema = ("reflexcore.file_intelligence.fidx_lifecycle_expiry.v1" if args.expiry_only
              else "reflexcore.file_intelligence.fidx_lifecycle.v1")
    workspace.report.update(schema=schema,
                            candidate_sha256=digest, harness_sha256=fixture.sha256(Path(__file__)))
    workspace.persist()
    print(f"Qualification receipt: {workspace.report_path}", flush=True)
    try:
        run = qualify_expiry if args.expiry_only else qualify
        run(workspace, candidate)
        fixture.require(fixture.sha256(candidate) == digest, "Pinned binary changed during the fixture")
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
