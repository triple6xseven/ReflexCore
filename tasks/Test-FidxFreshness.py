"""Qualify FIDX watch hints and resume from a cached generation on owned NTFS files."""

import argparse
from contextlib import contextmanager
import os
from pathlib import Path
from queue import Empty, Queue
import runpy
import subprocess
from threading import Thread
import time
from types import SimpleNamespace


active = SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name("Test-FidxActiveGeneration.py"))))
direct, fixture, native, scope = active.direct, active.fixture, active.native, active.SCOPE


class FreshnessWorker(active.AdvanceWorker):
    def __init__(self, workspace, exe, operation, store, generation):
        self.workspace = workspace
        self.events = Queue(maxsize=256)
        self.progress = []
        self.stderr_size = 0
        self.diagnostic = []
        self.output = b""
        self.operation = operation
        self.started = time.perf_counter()
        self.preexisting_stages = set(store.glob(".reflex-fidx-*.fidx-partial"))
        self.child = subprocess.Popen(
            [str(exe), operation, str(workspace.source), str(store), str(scope), str(generation)],
            cwd=workspace.profile, env=native.isolated_environment(workspace.profile),
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            creationflags=subprocess.CREATE_NO_WINDOW,
        )
        workspace.active_workers.add(self.child)
        self.stage = store / f".reflex-fidx-{self.child.pid}.fidx-partial"
        self.readers = [Thread(target=self.read_stderr, daemon=True),
                        Thread(target=self.read_stdout, daemon=True)]
        for reader in self.readers:
            reader.start()

    def await_watch(self, generation):
        deadline = time.monotonic() + 10
        while (remaining := deadline - time.monotonic()) > 0:
            try:
                event = self.events.get(timeout=min(remaining, 0.1))
            except Empty:
                if self.child.poll() is not None and not self.readers[0].is_alive():
                    break
                continue
            if event.get("phase") == "watch_ready":
                fixture.require(event.get("generation") == generation and self.child.poll() is None,
                                f"Watcher was not live at the expected generation: {event}")
                return event
        raise RuntimeError(f"No native watcher barrier for {self.operation}: {self.diagnostic[-4:]}")


@contextmanager
def worker(workspace, exe, operation, store, generation):
    attempt = FreshnessWorker(workspace, exe, operation, store, generation)
    try:
        yield attempt
    finally:
        if attempt.child.poll() is None:
            attempt.stop()
            try:
                attempt.child.wait(timeout=5)
            except subprocess.TimeoutExpired:
                attempt.child.kill()
                attempt.child.wait(timeout=5)
        for reader in attempt.readers:
            reader.join(3)
            fixture.require(not reader.is_alive(), f"Output collector for {operation} did not end")
        attempt.child.stdout.close()
        attempt.child.stderr.close()
        workspace.active_workers.discard(attempt.child)


def check_status(run, generation, freshness, reason):
    value = run["result"]
    fixture.require(run["exit"] == 0 and isinstance(value, dict)
                    and (value["generation"], value["freshness"], value["reason"])
                    == (generation, freshness, reason), f"Unexpected watcher status: {run}")


def check_snapshot(workspace, exe, store, generation, expected):
    snapshot = active.generation_path(store, generation)
    request = direct.wire.query({"id": scope, "generation": generation}, 1, limit=30)
    with native.SnapshotSession(workspace, exe, snapshot, workspace.profile) as reader:
        reader.request(request)
        first, final, _, _ = direct.wire.body_pair(reader, time.perf_counter())
    names_and_sizes = {row["name"]: row["size_bytes"] for row in final["rows"]}
    fixture.require(first["rows"] == final["rows"]
                    and first["freshness"] == final["freshness"] == "cached"
                    and final["generation"] == generation and final["scope"] == scope
                    and final["query_id"] == 1 and final["total"] == len(final["rows"]) == len(expected)
                    and names_and_sizes == expected
                    and all(Path(row["path"]) == workspace.source / row["name"] for row in final["rows"]),
                    f"Unexpected cached rows at generation {generation}: {final}")
    return names_and_sizes


def check_published(workspace, store, generation, attempt, stage, run):
    target = active.generation_path(store, generation + 1)
    fixture.require(run["exit"] == 0 and run["result"]["generation"] == generation + 1
                    and not attempt.stage.exists(), f"Resume did not publish exactly once: {run}")
    active.remember_publication(workspace, target, stage, run["result"])
    run["stage"] = stage
    return run


def resume(workspace, exe, store, generation):
    before_source = fixture.source_witness(workspace.source)
    with worker(workspace, exe, "resume", store, generation) as attempt:
        attempt.await_watch(generation)
        stage = attempt.checkpoint()
        fixture.require(not active.generation_path(store, generation + 1).exists(),
                        "Resume stage was selected before its publish challenge was answered")
        attempt.permit(stage)
        result = check_published(workspace, store, generation, attempt, stage, attempt.finish(timeout=20))
    fixture.require(fixture.source_witness(workspace.source) == before_source,
                    "Resume changed its source files")
    return result


def qualify(workspace, exe):
    source = workspace.source
    store = workspace.root / "owned-fidx-store"
    checks = workspace.report["checks"]
    workspace.write(source / "kept.txt", b"old")
    workspace.write(source / "removed.txt", b"discard")
    active.initialize(workspace, exe, source, store)
    initial = fixture.source_witness(source)
    checks["initial_publish"] = active.publish(workspace, exe, store, 0)
    fixture.require(fixture.source_witness(source) == initial, "Initial scan modified the source")
    expected = {1: {"kept.txt": 3, "removed.txt": 7}}
    first = active.generation_path(store, 1)
    first_stamp = direct.signature(first)
    check_snapshot(workspace, exe, store, 1, expected[1])

    # Native delivery is synchronized by the actual registered change request.
    with worker(workspace, exe, "watch-check", store, 1) as watch:
        watch.await_watch(1)
        workspace.write(source / "event.txt", b"seen")
        expected_after_write = fixture.source_witness(source)
        checks["live_create"] = watch.finish()
        check_status(checks["live_create"], 1, "needs_reconciliation", "events")
    fixture.require(fixture.source_witness(source) == expected_after_write
                    and active.read_active(workspace, exe, store, 1, None)[0]["current"]["generation"] == 1
                    and direct.signature(first) == first_stamp
                    and not active.generation_path(store, 2).exists(),
                    "A hint modified the source or published a generation")
    checks["resume_after_hint"] = resume(workspace, exe, store, 1)
    expected[2] = expected[1] | {"event.txt": 4}
    check_snapshot(workspace, exe, store, 2, expected[2])

    # The paused interval has no live watcher. A new idle registration
    # cannot discover the missed mutations or make the cached rows current.
    fixture.require(not workspace.active_workers, "Pause fixture still has a live listener")
    pair_before_pause = active.digest_pair(store, 2)
    workspace.overwrite(source / "kept.txt", b"changed-size")
    workspace.delete(source / "removed.txt")
    workspace.move(source / "event.txt", source / "renamed.txt")
    expected_after_pause = fixture.source_witness(source)
    with worker(workspace, exe, "watch-check", store, 2) as watch:
        watch.await_watch(2)
        checks["idle_after_pause"] = watch.finish()
        check_status(checks["idle_after_pause"], 2, "no_hint_observed", "timeout")
    fixture.require(active.digest_pair(store, 2) == pair_before_pause
                    and fixture.source_witness(source) == expected_after_pause,
                    "Idle restart rewrote source files or the active pair")
    check_snapshot(workspace, exe, store, 2, expected[2])
    checks["resume_after_pause"] = resume(workspace, exe, store, 2)
    expected[3] = {"kept.txt": 12, "renamed.txt": 4}
    checks["reopened_pause_pair"] = active.read_active(workspace, exe, store, 3, 2)[0]
    for generation in (2, 3):
        check_snapshot(workspace, exe, store, generation, expected[generation])

    # Kill the exact child after its OS notification request was armed.
    # An external edit after confirmed exit has no possible continuity.
    pair_before_loss = active.digest_pair(store, 3)
    with worker(workspace, exe, "watch-check", store, 3) as watch:
        watch.await_watch(3)
        watch.child.kill()
        lost = watch.finish()
        fixture.require(lost["exit"] != 0 and lost["result"] is None,
                        f"Interrupted monitoring emitted an authoritative receipt: {lost}")
    workspace.write(source / "missed.txt", b"offline")
    fixture.require(active.digest_pair(store, 3) == pair_before_loss
                    and not active.generation_path(store, 4).exists(),
                    "The interrupted listener or offline edit changed the active pair")
    checks["interrupted_listener"] = lost
    checks["resume_after_listener_loss"] = resume(workspace, exe, store, 3)
    expected[4] = expected[3] | {"missed.txt": 7}
    for generation in (3, 4):
        check_snapshot(workspace, exe, store, generation, expected[generation])

    pair_before_conflict = active.digest_pair(store, 4)
    retained = active.read_active(workspace, exe, store, 4, 3)[0]
    with worker(workspace, exe, "resume", store, 4) as attempt:
        attempt.await_watch(4)
        stage = attempt.checkpoint()
        with worker(workspace, exe, "watch-check", store, 4) as witness:
            witness.await_watch(4)
            workspace.write(source / "while-reconciling.txt", b"too late")
            expected_after_conflict = fixture.source_witness(source)
            delivery = witness.finish()
            check_status(delivery, 4, "needs_reconciliation", "events")
        attempt.permit(stage)
        refused = attempt.finish(timeout=20)
        fixture.require(refused["exit"] != 0 and refused["result"] is None
                        and any("Source changes arrived while reconciling; previous generation retained"
                                in line for line in refused["stderr"])
                        and not attempt.stage.exists(),
                        f"Resume did not preserve the old generation on a delivered change: {refused}")
    fixture.require(fixture.source_witness(source) == expected_after_conflict
                    and active.read_active(workspace, exe, store, 4, 3)[0] == retained
                    and active.digest_pair(store, 4) == pair_before_conflict
                    and not active.generation_path(store, 5).exists(),
                    "A refused reconciliation touched the source or replaced the active pair")
    checks["resume_change_refused"] = {"independent_delivery": delivery, "resume": refused}

    with worker(workspace, exe, "resume", store, 4) as older:
        older.await_watch(4)
        stale_stage = older.checkpoint()
        checks["resume_after_change_refusal"] = resume(workspace, exe, store, 4)
        newest = active.read_active(workspace, exe, store, 5, 4)[0]
        newest_stamp = active.digest_pair(store, 5)
        older.permit(stale_stage)
        stale = older.finish(timeout=20)
        fixture.require(stale["exit"] != 0 and stale["result"] is None and not older.stage.exists()
                        and active.read_active(workspace, exe, store, 5, 4)[0] == newest
                        and active.digest_pair(store, 5) == newest_stamp
                        and fixture.source_witness(source) == expected_after_conflict,
                        f"A superseded resume advanced the generation or touched the source: {stale}")
    checks["superseded_resume_refused"] = stale
    expected[5] = expected[4] | {"while-reconciling.txt": 8}
    for generation in (4, 5):
        check_snapshot(workspace, exe, store, generation, expected[generation])

    old_id = direct.refresh.directory_identity(source)
    retired = workspace.outside / "retired-source"
    direct.refresh.move_root(workspace, source, retired)
    workspace.mkdir(source)
    workspace.write(source / "different-owner.txt", b"replacement")
    fixture.require(old_id != direct.refresh.directory_identity(source), "Replacement reused the root identity")
    replacement_witness = fixture.source_witness(source)
    original_witness = fixture.source_witness(retired)
    with worker(workspace, exe, "watch-check", store, 5) as watch:
        closed = watch.finish()
        check_status(closed, 5, "unavailable", "source_changed")
    blocked = active.command(workspace, exe, "resume", source, store, scope, 5, success=False)
    fixture.require("The bound FIDX source directory changed" in blocked["stderr"]
                    and active.read_active(workspace, exe, store, 5, 4)[0] == newest
                    and active.digest_pair(store, 5) == newest_stamp
                    and not active.generation_path(store, 6).exists()
                    and fixture.source_witness(source) == replacement_witness
                    and fixture.source_witness(retired) == original_witness
                    and not list(fixture.nodes(workspace.profile)) and not workspace.db.exists(),
                    f"Root replacement changed the active pair, sources, or isolated app state: {blocked}")
    checks["replaced_source"] = {"watch": closed, "resume": blocked}
    checks["verified_rows"] = expected
    checks["source_unchanged_by_fidx"] = True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--sha256", required=True, help="Expected exact FIDX candidate digest")
    args = parser.parse_args()
    candidate = args.candidate.resolve(strict=True)
    digest = args.sha256.lower()
    fixture.require(os.name == "nt" and fixture.sha256(candidate) == digest, "Use the pinned Windows candidate")
    workspace = fixture.Workspace()
    workspace.report.update(schema="reflexcore.file_intelligence.fidx_freshness.v1",
                            candidate_sha256=digest, harness_sha256=fixture.sha256(Path(__file__)))
    workspace.persist()
    print(f"Qualification receipt: {workspace.report_path}", flush=True)
    try:
        qualify(workspace, candidate)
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
