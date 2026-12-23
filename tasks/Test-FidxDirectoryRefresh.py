"""Qualify FIDX live directory refresh and compare its full-refresh baseline on NTFS."""

import argparse
from contextlib import contextmanager
import json
import os
from pathlib import Path
from queue import Empty, Queue
import runpy
import subprocess
from threading import Thread
import time
from types import SimpleNamespace


lifecycle = SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name("Test-FidxLifecycle.py"))))
sparse = SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name("Measure-FidxSparseNtfs.py"))))
real = sparse.real
fixture, active, direct, fresh = sparse.fixture, sparse.active, sparse.direct, sparse.fresh


class Monitor(fresh.FreshnessWorker):
    def __init__(self, workspace, exe, store, generation, revision, request):
        self.workspace = workspace
        self.events = Queue(maxsize=256)
        self.replies = Queue(maxsize=4)
        self.progress = []
        self.stderr_size = 0
        self.diagnostic = []
        self.output = b""
        self.operation = request
        self.started = time.perf_counter()
        self.preexisting_stages = set(store.glob(".reflex-fidx-*.fidx-partial"))
        self.child = subprocess.Popen(
            [str(exe), "monitor-run", str(workspace.source), str(store), str(active.SCOPE),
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
        while line := self.child.stdout.readline(fixture.OUTPUT_LIMIT + 1):
            received = time.perf_counter()
            self.output += line
            if len(self.output) > fixture.OUTPUT_LIMIT or self.replies.full():
                self.diagnostic.append("Monitoring output exceeded the fixture limit")
                return
            self.replies.put((line, received))

    def event(self, phase):
        until = time.monotonic() + 20
        while (remaining := until - time.monotonic()) > 0:
            try:
                item = self.events.get(timeout=min(remaining, 0.1))
            except Empty:
                if self.child.poll() is not None and not self.readers[0].is_alive():
                    break
                continue
            if item.get("phase") == phase:
                return item
        raise RuntimeError(f"No {phase} in {self.operation}: {self.diagnostic[-6:]}")

    def reply(self, generation):
        until = time.monotonic() + 20
        while (remaining := until - time.monotonic()) > 0:
            try:
                line, received = self.replies.get(timeout=min(remaining, 0.1))
            except Empty:
                if self.child.poll() is not None and not self.readers[1].is_alive():
                    break
                continue
            return self.checked_reply(line, generation), received
        raise RuntimeError(f"No receipt for generation {generation} in {self.operation}: {self.diagnostic[-6:]}")

    def checked_reply(self, line, generation):
        value = json.loads(line)
        fixture.require(value["scope"] == active.SCOPE and value["generation"] == generation
                        and value["mode"] == "enabled", f"Unexpected monitor receipt: {value}")
        return value

    def receipt_or_retry(self, generation):
        until = time.monotonic() + 20
        while (remaining := until - time.monotonic()) > 0:
            try:
                line, received = self.replies.get_nowait()
            except Empty:
                try:
                    event = self.events.get(timeout=min(remaining, 0.05))
                except Empty:
                    if self.child.poll() is not None and not any(reader.is_alive() for reader in self.readers):
                        if self.replies.empty():
                            break
                    continue
                if event.get("phase") == "watch_ready":
                    fixture.require(event.get("generation") == generation - 1,
                                    f"Automatic retry changed its predecessor: {event}")
                    return None
            else:
                return self.checked_reply(line, generation), received
        raise RuntimeError(f"No receipt or retry for generation {generation}: {self.diagnostic[-6:]}")

    def publish(self, store, generation):
        stage = self.checkpoint()
        target = active.generation_path(store, generation)
        fixture.require(not target.exists(), "A staged generation was already visible")
        self.permit(stage)
        receipt, received = self.reply(generation)
        active.remember_publication(self.workspace, target, stage)
        return receipt, received, stage


@contextmanager
def monitor(workspace, exe, store, generation=1, revision=0, request="start-incremental"):
    worker = Monitor(workspace, exe, store, generation, revision, request)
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
            fixture.require(not reader.is_alive(), "A monitor collector remained active")
        worker.stop()
        worker.child.stdout.close()
        worker.child.stderr.close()
        workspace.active_workers.discard(worker.child)
        control = store / lifecycle.CONTROL
        if control.exists():
            lifecycle.remember_control(workspace, control)


def init(workspace, exe, name):
    store = workspace.root / name
    active.initialize(workspace, exe, workspace.source, store)
    real.measure(workspace, exe, store, "advance", 0)
    return store


def active_pair(workspace, exe, store, generation, coverage):
    reply, _ = active.command(workspace, exe, "active", store, active.SCOPE)
    fixture.require(reply["scope"] == active.SCOPE and Path(reply["root"]) == workspace.source
                    and reply["current"]["generation"] == generation
                    and reply["current"]["coverage"] == coverage
                    and reply["previous"]["generation"] == generation - 1
                    and reply["previous"]["coverage"] == coverage
                    and reply["comparison"] == ("complete" if coverage == "complete" else "limited_coverage"),
                    f"The published pair disagreed with its scope, generation, or coverage: {reply}")
    return reply


def verified(workspace, exe, store, generation, excluded=(), oracle=None, witness_parent=None):
    path = active.generation_path(store, generation)
    value, _ = active.command(workspace, exe, "active", store, active.SCOPE)
    current = value["current"]
    if oracle is None:
        _, oracle, _ = real.independent_source(workspace)
    allowed = {name: info for name, info in oracle.items()
               if not any(name == parent or name.startswith(parent + "/") for parent in excluded)}
    receipt = current | {
        "root": value["root"], "rows": len(allowed),
        "dirs": 1 + sum(info["directory"] for info in allowed.values()),
        "files": sum(not info["directory"] for info in allowed.values()), "skipped": len(excluded),
    }
    details = {}
    root_id = direct.refresh.directory_identity(workspace.source)[1]
    fixture.require(current["generation"] == generation, "Independent read opened the wrong generation")
    # The full-scan verifier's "links" input describes expected witness bits
    # here. Keep the independent NTFS counts in allowed and require unknown
    # singleton evidence outside the reobserved directory.
    expected = allowed if witness_parent is None else {
        name: info if name.rpartition("/")[0] == witness_parent else info | {"links": None}
        for name, info in allowed.items()
    }
    real.verify_snapshot(path, receipt, workspace.source, root_id, expected, excluded, True, details)
    return sparse.metadata_rows(details)


def report_scan(progress, phase):
    events = [entry for entry in progress if entry.get("phase") == phase]
    fixture.require(events, f"Native worker did not report progress for {phase}")
    return events[-1]


def live_edit(workspace, exe, store, mutate, strategy, *, coverage="complete", late_mutation=None):
    with monitor(workspace, exe, store) as worker:
        worker.await_watch(1)
        initial, _, _ = worker.publish(store, 2)
        lifecycle.verify_status(initial, 2, 1, "enabled", "monitoring", "watching")
        before = active.digest_pair(store, 2)
        counters = fresh.native.counters(worker.child)
        marker = len(worker.progress)
        started = time.perf_counter()
        mutate()
        selected = worker.event("refresh_selected")
        fixture.require(selected.get("strategy") == strategy and selected.get("generation") == 2,
                        f"Unexpected refresh strategy: {selected}")
        target = active.generation_path(store, 3)
        stage = worker.checkpoint()
        fixture.require(not target.exists(), "A staged generation was already visible")
        phase = "enumerating_affected" if strategy == "directories" else "enumerating"
        traversal = report_scan(worker.progress[marker:], phase)
        retry_marker = len(worker.progress)
        if late_mutation is not None:
            with fresh.worker(workspace, exe, "watch-check", store, 2) as witness:
                witness.await_watch(2)
                late_mutation()
                captured = witness.finish()
                fresh.check_status(captured, 2, "needs_reconciliation", "events")
        worker.permit(stage)
        result = worker.receipt_or_retry(3)
        retry = None
        if result is None:
            fallback = worker.event("refresh_selected")
            fixture.require(fallback.get("strategy") == "full" and fallback.get("generation") == 2
                            and fallback.get("reason") == "late_notification",
                            f"Late changes did not select a single full retry: {fallback}")
            fixture.require(not target.exists() and active.digest_pair(store, 2) == before,
                            "The refused attempt changed the previous committed observation")
            active_pair(workspace, exe, store, 2, coverage)
            final, received, stage = worker.publish(store, 3)
            retry = {"selected": fallback, "traversal": report_scan(worker.progress[retry_marker:], "enumerating"),
                     "refusal_preserved_previous_pair": True}
        else:
            fixture.require(late_mutation is None, "A witnessed late edit was incorrectly published")
            final, received = result
            active.remember_publication(workspace, target, stage)
        fixture.require(final.get("revision") == 1, f"Unexpected revision during continuous refresh: {final}")
        fixture.require(active.digest_pair(store, 2) == before,
                        "Live refresh modified its previous committed observation")
    active_pair(workspace, exe, store, 3, coverage)
    return {"selected": selected, "traversal": traversal, "retry": retry,
            "edit_to_receipt_ms": round((received - started) * 1000, 3),
            "idle_working_set_bytes": counters["working_set_bytes"],
            "stage_working_set_bytes": stage["working_set_bytes"],
            "stage_private_commit_bytes": stage["private_commit_bytes"],
            "stage_lifetime_peak_working_set_bytes": stage["lifetime_peak_working_set_bytes"],
            "edit_to_stage_cpu_ms": round(stage["cpu_ms"] - counters["cpu_ms"], 3)}


def verify_file(workspace, metadata, relative, size):
    path = workspace.source / relative
    row = metadata[relative]
    actual = fixture.entry_stat(path)
    fixture.require(row["file_id"] == direct.file_identity(path, False)[1]
                    and row["size"] == size == actual.st_size
                    and row["modified_ms"] == actual.st_mtime_ns // 1_000_000,
                    f"Committed readback disagreed with the owned file {relative}")


def move_file_parent(workspace, origin, destination):
    direct.refresh.move_root(workspace, workspace.source / origin, workspace.source / destination)


def qualify(workspace, exe):
    source, checks = workspace.source, workspace.report["checks"]
    for directory in ("edited", "quiet"):
        workspace.mkdir(source / directory)
    target = source / "edited" / "note.txt"
    quiet = source / "quiet" / "stable.txt"
    workspace.write(target, b"old")
    workspace.write(quiet, b"quiet")
    store = init(workspace, exe, "focused-store")
    immutable_quiet = fixture.source_witness(source)["quiet/stable.txt"]
    checks["focused"] = live_edit(workspace, exe, store,
                                  lambda: workspace.overwrite(target, b"live target"), "directories")
    rows = verified(workspace, exe, store, 3, witness_parent="edited")
    verify_file(workspace, rows, "edited/note.txt", 11)
    verify_file(workspace, rows, "quiet/stable.txt", 5)
    fixture.require(checks["focused"]["traversal"]["files"] == 1
                    and checks["focused"]["traversal"]["dirs"] == 1,
                    "The scoped path read unrelated directories or missed its owned parent")

    store = init(workspace, exe, "late-notification-store")
    checks["late_notification"] = live_edit(
        workspace, exe, store, lambda: workspace.overwrite(target, b"staged first"), "directories",
        late_mutation=lambda: workspace.overwrite(target, b"latest file bytes"),
    )
    rows = verified(workspace, exe, store, 3)
    verify_file(workspace, rows, "edited/note.txt", 17)
    fixture.require(target.read_bytes() == b"latest file bytes"
                    and checks["late_notification"]["retry"]["refusal_preserved_previous_pair"],
                    "The full retry did not record the independently witnessed late edit")

    alias = source / "quiet" / "note-alias.txt"
    workspace.hardlink(target, alias)
    store = init(workspace, exe, "alias-store")
    checks["hardlink"] = live_edit(workspace, exe, store,
                                  lambda: workspace.overwrite(target, b"shared hardlink"), "full")
    rows = verified(workspace, exe, store, 3)
    verify_file(workspace, rows, "edited/note.txt", 15)
    verify_file(workspace, rows, "quiet/note-alias.txt", 15)
    fixture.require(rows["edited/note.txt"]["file_id"] == rows["quiet/note-alias.txt"]["file_id"],
                    "Hard-link readback lost exact identity")
    workspace.delete(alias)

    store = init(workspace, exe, "moved-store")
    checks["directory_move"] = live_edit(workspace, exe, store,
                                         lambda: move_file_parent(workspace, "edited", "moved"), "full")
    rows = verified(workspace, exe, store, 3)
    fixture.require("edited" not in rows and "edited/note.txt" not in rows,
                    "The directory movement left a stale row")
    verify_file(workspace, rows, "moved/note.txt", 15)

    store = init(workspace, exe, "replacement-store")
    replaced = source / "moved" / "note.txt"
    replacement = workspace.outside / "replacement-note.txt"
    workspace.write(replacement, b"new file ID now")
    original_identity = direct.file_identity(replaced, False)
    incoming_identity = direct.file_identity(replacement, False)
    fixture.require(original_identity != incoming_identity,
                    "The replacement case did not allocate a different identity")

    def replace_owned_file():
        workspace.owned(replaced)
        workspace.owned(replacement)
        fixture.require(fixture.identity(replaced, False) == workspace.files[replaced]
                        and fixture.identity(replacement, False) == workspace.files[replacement],
                        "A replacement operand is no longer fixture-owned")
        os.replace(fixture.long_path(replacement), fixture.long_path(replaced))
        workspace.files[replaced] = workspace.files.pop(replacement)

    checks["same_name_replacement"] = live_edit(workspace, exe, store, replace_owned_file, "full")
    rows = verified(workspace, exe, store, 3)
    verify_file(workspace, rows, "moved/note.txt", 15)
    fixture.require(direct.file_identity(replaced, False) == incoming_identity,
                    "The reopened replacement did not retain the owned incoming identity")

    store = init(workspace, exe, "gap-store")
    with monitor(workspace, exe, store) as worker:
        worker.await_watch(1)
        initial, _, _ = worker.publish(store, 2)
        lifecycle.verify_status(initial, 2, 1, "enabled", "monitoring", "watching")
        previous = active.digest_pair(store, 2)
        worker.child.kill()
        worker.child.wait(timeout=5)
        fixture.require(worker.child.returncode != 0, "The owner loss was not witnessed")
    lifecycle.read_status(workspace, exe, store, 2, 1, "enabled", "stale", "owner_lost")
    mutated = source / "moved" / "note.txt"
    workspace.overwrite(mutated, b"offline changes")
    expected = fixture.source_witness(source)
    fixture.require(active.digest_pair(store, 2) == previous, "An offline change altered the cached pair")
    with monitor(workspace, exe, store, 2, 1, "resume-incremental") as worker:
        worker.await_watch(2)
        initial, _, _ = worker.publish(store, 3)
        lifecycle.verify_status(initial, 3, 2, "enabled", "monitoring", "watching")
        traversal = report_scan(worker.progress, "enumerating")
        fixture.require(traversal["files"] == 2 and traversal["dirs"] == 3,
                        "Restart did not perform a full traversal across the continuity gap")
        lifecycle.control(workspace, exe, "stop", store, 2)
        worker.child.wait(timeout=5)
    checks["owner_gap"] = {"before_generation": 2, "after_generation": 3, "traversal": traversal}
    rows = verified(workspace, exe, store, 3)
    verify_file(workspace, rows, "moved/note.txt", 15)
    fixture.require(fixture.source_witness(source) == expected
                    and expected["quiet/stable.txt"] == immutable_quiet,
                    "A native worker changed the independent source witness")


    store = init(workspace, exe, "stop-store")
    with monitor(workspace, exe, store) as worker:
        worker.await_watch(1)
        initial, _, _ = worker.publish(store, 2)
        lifecycle.verify_status(initial, 2, 1, "enabled", "monitoring", "watching")
        previous = active.digest_pair(store, 2)
        workspace.overwrite(mutated, b"pending new bytes")
        selected = worker.event("refresh_selected")
        fixture.require(selected.get("strategy") == "directories" and selected.get("generation") == 2,
                        f"Stop fixture did not prepare a directory refresh: {selected}")
        stage = worker.checkpoint()
        stopped = lifecycle.control(workspace, exe, "stop", store, 1)
        lifecycle.verify_status(stopped["result"], 2, 2, "stopped", "stopped", "operator")
        try:
            worker.permit(stage)
        except BrokenPipeError:
            pass
        worker.child.wait(timeout=10)
        fixture.require(not worker.stage.exists() and not active.generation_path(store, 3).exists()
                        and active.digest_pair(store, 2) == previous,
                        "Stop did not preserve the previous pair and retire the uncommitted stage")
    checks["stop_staged"] = stopped
    fixture.require(mutated.read_bytes() == b"pending new bytes"
                    and fixture.source_witness(source)["quiet/stable.txt"] == immutable_quiet,
                    "Stop changed an observed fixture file")


def benchmark(workspace, exe, full, arguments):
    corpus = real.corpus.stage(workspace, arguments.repository, arguments.revision, arguments.crate_cache,
                               arguments.profile)
    source = workspace.source
    baseline, oracle, _ = real.independent_source(workspace)
    target = source / sparse.EDIT_PATH
    original = target.read_bytes()
    original_stat = fixture.entry_stat(target)
    excluded = tuple(path for path in real.EXCLUDED_VENDOR_ROOTS if path in baseline)
    coverage = "partial" if excluded else "complete"
    strategy = "full" if excluded else "directories"
    samples = []
    workspace.report["benchmark"] = {"corpus": corpus, "coverage": coverage, "strategy": strategy,
                                     "pairs": samples}
    for group in range(-2, arguments.pairs):
        candidate_store = init(workspace, exe, f"focused-{group}")
        full_store = init(workspace, full, f"full-{group}")
        real.measure(workspace, full, full_store, "advance-changes", 1)
        previous = active.digest_pair(full_store, 2)
        focused = live_edit(workspace, exe, candidate_store,
                            lambda: workspace.overwrite(target, original + sparse.EDIT_BYTES),
                            strategy, coverage=coverage)
        _, full_result = real.measure(workspace, full, full_store, "advance-changes", 2)
        edited = oracle | {sparse.EDIT_PATH: oracle[sparse.EDIT_PATH] | {"bytes": len(original) + len(sparse.EDIT_BYTES)}}
        full_rows = verified(workspace, full, full_store, 3, excluded, edited)
        witness_parent = "" if strategy == "directories" else None
        focused_rows = verified(workspace, exe, candidate_store, 3, excluded, edited, witness_parent)
        verify_file(workspace, focused_rows, sparse.EDIT_PATH, len(original) + len(sparse.EDIT_BYTES))
        witness = fixture.source_witness(source)
        fixture.require(focused_rows == full_rows
                        and active.digest_pair(full_store, 2) == previous
                        and {path for path in baseline.keys() | witness.keys()
                             if baseline.get(path) != witness.get(path)} == {sparse.EDIT_PATH}
                        and target.read_bytes() == original + sparse.EDIT_BYTES,
                        "The measured paths, unchanged prior, or independent source readback disagreed")
        if group >= 0:
            comparison = "clean" if focused["retry"] is None else "post_refusal_full_retry"
            samples.append({"group": group, "classification": comparison,
                            "live": focused, "new_process_full": full_result})
            workspace.persist()
        real.clear_store(workspace, full_store)
        real.clear_store(workspace, candidate_store)
        workspace.overwrite(target, original)
        os.utime(fixture.long_path(target), ns=(original_stat.st_atime_ns, original_stat.st_mtime_ns))
        fixture.require(fixture.entry_stat(target).st_mtime_ns == original_stat.st_mtime_ns,
                        "The fixture reset did not restore the original write time")
    fixture.require(fixture.source_witness(source) == baseline and not list(fixture.nodes(workspace.profile)),
                    "Owned benchmark source or profile did not return to its starting state")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--sha256", required=True, help="Expected native candidate digest")
    parser.add_argument("--baseline", type=Path, help="Exact previous binary for a paired real-tree run")
    parser.add_argument("--baseline-sha256", help="Expected previous binary digest")
    parser.add_argument("--repository", type=Path)
    parser.add_argument("--revision", help="Exact corpus revision")
    parser.add_argument("--profile", default="project", choices=("project", "project-deps"))
    parser.add_argument("--crate-cache", type=Path)
    parser.add_argument("--pairs", type=int, default=8, help="Measured pairs after two warmup pairs")
    arguments = parser.parse_args()
    exe = arguments.candidate.resolve(strict=True)
    digest = arguments.sha256.lower()
    fixture.require(os.name == "nt" and fixture.sha256(exe) == digest, "Use a pinned Windows candidate")
    full = arguments.baseline
    if full is not None:
        full = full.resolve(strict=True)
        fixture.require(arguments.repository and arguments.revision and arguments.baseline_sha256
                        and 2 <= arguments.pairs <= 16
                        and fixture.sha256(full) == arguments.baseline_sha256.lower(),
                        "Use a pinned previous binary, repository, revision and bounded pair count")
    workspace = fixture.Workspace()
    workspace.report.update(schema="reflexcore.file_intelligence.fidx_directory_refresh.v1",
                            candidate_sha256=digest, harness_sha256=fixture.sha256(Path(__file__)))
    workspace.persist()
    print(f"Qualification receipt: {workspace.report_path}", flush=True)
    try:
        if full is None:
            qualify(workspace, exe)
        else:
            workspace.report["baseline_sha256"] = arguments.baseline_sha256.lower()
            benchmark(workspace, exe, full, arguments)
        fixture.require(fixture.sha256(exe) == digest
                        and (full is None or fixture.sha256(full) == arguments.baseline_sha256.lower()),
                        "A pinned executable changed during the fixture")
        workspace.report["source_unchanged_by_fidx"] = True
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
