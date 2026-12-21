"""Qualify native Windows Live Index without reading or mutating personal files."""

import argparse
from collections import deque
import json
import os
from pathlib import Path
from queue import Empty
import runpy
import time
from types import SimpleNamespace


HARNESS = Path(__file__).with_name("Test-FileIntelligence.py")
fixture = SimpleNamespace(**runpy.run_path(str(HARNESS)))
LIVE_PHASES = {"monitoring", "partial"}
PHASE_TIMEOUT = 20


def await_phase(worker, phases, generation=0, deadline=None):
    deadline = deadline if deadline is not None else time.monotonic() + PHASE_TIMEOUT
    seen = deque(maxlen=8)
    while worker.child.poll() is None and (remaining := deadline - time.monotonic()) > 0:
        try:
            event = worker.events.get(timeout=min(remaining, 0.2))
        except Empty:
            continue
        seen.append((event.get("phase"), event.get("generation")))
        if event.get("phase") in phases and event.get("generation", 0) >= generation:
            return event
    raise RuntimeError(
        f"Watcher did not reach {sorted(phases)} at generation {generation}. "
        f"Last phases: {list(seen)}. Exit: {worker.child.poll()}. "
        f"Diagnostics: {worker.diagnostic[-4:]}"
    )


def policy(workspace, exe, scope, mode):
    response = fixture.invoke(workspace, exe, "monitor", {"scope": scope, "mode": mode})["result"]
    fixture.require(response == {"scope": scope, "monitoring": mode},
                    f"Wrong persisted monitoring mode: {response}")
    saved, _ = fixture.current_scope(workspace, exe, scope)
    fixture.require(saved["monitoring"] == mode, "Independent mode readback disagrees")
    return saved


def stop_worker(worker, scope, by_eof=True):
    started = time.perf_counter()
    if by_eof:
        worker.stop()
    report = worker.finish(timeout=5)
    fixture.require(report["exit"] == 0 and report["result"] == {"scope": scope, "stopped": True},
                    f"Watcher did not stop cleanly: {report['stderr']}")
    return {
        "terminal": report["result"],
        "stop_ms": (time.perf_counter() - started) * 1000,
        "peak_working_set_bytes": report["peak_working_set_bytes"],
    }


def move_directory(workspace, old, new):
    workspace.owned(old)
    workspace.owned(new)
    fixture.require(fixture.identity(old, True) == workspace.directories[old]
                    and not new.exists() and not new.is_relative_to(old),
                    "Owned directory cannot be moved to the requested path")
    # Scope verification and enumeration hold temporary no-rename pins.
    # Count sharing conflicts until the identified fixture can be moved.
    deadline = time.monotonic() + 2
    conflicts = 0
    while True:
        try:
            os.rename(fixture.long_path(old), fixture.long_path(new))
            break
        except PermissionError as error:
            if error.winerror not in (5, 32) or time.monotonic() >= deadline:
                raise
            conflicts += 1
            time.sleep(0.025)
    for entries in (workspace.directories, workspace.files, workspace.links):
        for path, saved_id in list(entries.items()):
            if path.is_relative_to(old):
                entries[new / path.relative_to(old)] = saved_id
                del entries[path]
    fixture.require(fixture.identity(new, True) == workspace.directories[new],
                    "Owned directory move lost identity")
    return conflicts


def readback(workspace, exe, scope, expected):
    result = fixture.invoke(workspace, exe, "search", {"scope": scope, "limit": 200})["result"]
    generation = result["generation"]
    seen = fixture.validate_rows(result, workspace.source, expected,
                                 {"id": scope, "generation": generation}, 200)
    fixture.require(seen == expected.keys(), "Live index did not return every fixture result")
    return result


def wait_for_snapshot(workspace, exe, watcher, scope, generation, began):
    deadline = time.monotonic() + PHASE_TIMEOUT
    reason = "No matching snapshot notification"
    while time.monotonic() < deadline:
        try:
            event = await_phase(watcher, LIVE_PHASES, generation + 1, deadline)
        except RuntimeError as error:
            raise RuntimeError(f"{error} Last independent readback: {reason}") from error
        # Windows directory metadata can remain stale for a hard-link alias.
        # Open the owned fixture names only after the watcher commits so the
        # independent witness cannot refresh NTFS's directory cache in advance.
        expected = fixture.metadata_baseline(workspace.source)
        for name, (kind, extension, size) in expected.items():
            if kind == "file":
                with open(fixture.long_path(workspace.source / name), "rb") as stream:
                    size = os.fstat(stream.fileno()).st_size
                expected[name] = (kind, extension, size)
        unchanged = fixture.source_witness(workspace.source)
        try:
            result = readback(workspace, exe, scope, expected)
        except RuntimeError as error:
            reason = str(error)
            generation = event["generation"]
            continue
        fixture.require(result["generation"] >= event["generation"],
                        "A live notification preceded its committed generation")
        fixture.require(fixture.source_witness(workspace.source) == unchanged,
                        "Watching or searching modified the indexed source")
        return result, {
            "event": event,
            "readback_generation": result["generation"],
            "transition_to_readback_ms": (time.perf_counter() - began) * 1000,
        }
    raise RuntimeError(reason)


def optional_burst(workspace, exe, watcher, scope, previous):
    """Stress the bounded native path. A fast watcher may keep up without a gap."""
    directory = workspace.source / "rapid"
    workspace.mkdir(directory)
    count = 2_500
    started = time.perf_counter()
    for i in range(count):
        workspace.write(directory / (f"burst-{i:04d}-" + "x" * 100 + ".txt"), b"")
    produced_ms = (time.perf_counter() - started) * 1000
    deadline = time.monotonic() + PHASE_TIMEOUT
    generation = previous["generation"]
    while True:
        event = await_phase(watcher, LIVE_PHASES, generation + 1, deadline)
        result = fixture.invoke(workspace, exe, "search", {
            "scope": scope, "name": "burst-", "limit": 30,
        })["result"]
        if result["total"] == count:
            break
        generation = event["generation"]
    evidence = {
        "generated_files": count,
        "producer_ms": produced_ms,
        "native_event": event,
        "readback_total": result["total"],
        "readback_generation": result["generation"],
        "gap_detected": event["gaps"] > previous["gaps"],
        "stale_reported": any(s.get("phase") == "stale" and s.get("generation", 0)
                              >= previous["generation"] for s in watcher.progress),
        "native_overflow_origin_verified": False,
    }
    checks = workspace.report["checks"]
    checks["bounded_rapid_change"] = evidence
    workspace.persist()
    return event


def qualify(workspace, exe, burst):
    checks = workspace.report["checks"]
    source = workspace.source
    left = source / "left"
    right = source / "right"
    subtree = left / "nested"
    for path in (left, right, subtree):
        workspace.mkdir(path)
    first = left / "Résumé-Ω.txt"
    original = left / "shared-original.bin"
    alias = right / "shared-alias.bin"
    workspace.write(first, b"initial content")
    workspace.write(original, b"hard-linked")
    workspace.hardlink(original, alias)
    workspace.write(subtree / "descendant.bin", b"retained nested identity")
    workspace.write(workspace.outside / "sentinel.txt", b"outside control")

    before = fixture.source_witness(source)
    outside = fixture.source_witness(workspace.outside)
    index = fixture.invoke(workspace, exe, "scan", {"root": str(source)})["result"]
    scope = index["id"]
    fixture.require(index["monitoring"] == "disabled", "New scope was opted in automatically")
    policy(workspace, exe, scope, "enabled")
    began = time.perf_counter()
    watch = fixture.Worker(workspace, exe, "watch", {"scope": scope})
    page, checks["registration_catch_up"] = wait_for_snapshot(
        workspace, exe, watch, scope, index["generation"], began,
    )
    fixture.require(fixture.source_witness(source) == before,
                    "Registration or initial indexing modified the fixture")
    duplicate = fixture.invoke(workspace, exe, "watch", {"scope": scope}, success=False)
    fixture.require(any("already has a monitoring worker" in line for line in duplicate["stderr"]),
                    "A duplicate watcher was refused for the wrong reason")
    checks["duplicate_worker_refused"] = True
    idle_start = fixture.sample_worker(watch.child)
    idle_time = time.perf_counter()
    time.sleep(4.2)
    idle_finish = fixture.sample_worker(watch.child)
    idle_scope, _ = fixture.current_scope(workspace, exe, scope)
    fixture.require(idle_scope["generation"] == page["generation"], "Idle scope generated another snapshot")
    checks["idle_worker"] = {
        "sample_ms": (time.perf_counter() - idle_time) * 1000,
        "start": idle_start, "finish": idle_finish,
        "index_logical_bytes": workspace.db.stat().st_size,
        "index_allocated_bytes": fixture.allocation_bytes(workspace.db),
    }
    workspace.persist()

    began = time.perf_counter()
    new = left / "created.log"
    workspace.write(new, b"externally generated")
    page, checks["external_create"] = wait_for_snapshot(
        workspace, exe, watch, scope, page["generation"], began,
    )
    created = checks["external_create"]["event"]
    fixture.require(0 < created["dirty_dirs"] <= 2 and created["events"] > 0,
                    "New file did not take a bounded incremental reconciliation path")

    began = time.perf_counter()
    workspace.overwrite(alias, b"changed through another monitored name" * 3)
    page, checks["hardlink_update"] = wait_for_snapshot(
        workspace, exe, watch, scope, page["generation"], began,
    )
    aliases = [item for item in page["rows"] if item["name"].startswith("shared-")]
    fixture.require(len(aliases) == 2 and aliases[0]["file_id"] and
                    aliases[0]["file_id"] == aliases[1]["file_id"] and
                    aliases[0]["size_bytes"] == aliases[1]["size_bytes"],
                    "Aliases do not report the same known file identity and size")

    began = time.perf_counter()
    renamed = right / "renamed-Ω.txt"
    workspace.move(first, renamed)
    workspace.delete(new)
    page, checks["file_move_rename_and_delete"] = wait_for_snapshot(
        workspace, exe, watch, scope, page["generation"], began,
    )
    began = time.perf_counter()
    conflicts = move_directory(workspace, subtree, right / "moved-nested")
    page, checks["directory_move_and_descendants"] = wait_for_snapshot(
        workspace, exe, watch, scope, page["generation"], began,
    )
    checks["directory_move_and_descendants"]["transient_sharing_conflicts"] = conflicts
    workspace.persist()

    # An already admitted writer can commit before Pause obtains the write
    # transaction. Bind the freeze to the acknowledged, independently read
    # paused generation, not the earlier notification witness.
    paused = policy(workspace, exe, scope, "paused")
    checks["pause"] = stop_worker(watch, scope, by_eof=False)
    checks["pause"]["generation_before_request"] = page["generation"]
    checks["pause"]["acknowledged_generation"] = paused["generation"]
    fixture.require(paused["generation"] >= page["generation"], "Pause lost the committed scope")
    changed_paused = left / "paused-change.txt"
    workspace.write(changed_paused, b"generated while paused")
    workspace.overwrite(original, b"changed through the first alias during pause" * 4)
    still_paused = fixture.invoke(workspace, exe, "search", {
        "scope": scope, "name": changed_paused.name, "exact": True,
    })["result"]
    checks["pause"]["after_change_generation"] = still_paused["generation"]
    checks["pause"]["paused_file_matches"] = still_paused["total"]
    fixture.require(still_paused["generation"] == paused["generation"] and still_paused["total"] == 0,
                    "The acknowledged paused generation or its contents changed")
    policy(workspace, exe, scope, "enabled")
    began = time.perf_counter()
    watch = fixture.Worker(workspace, exe, "watch", {"scope": scope})
    page, checks["resume_caught_paused_change"] = wait_for_snapshot(
        workspace, exe, watch, scope, page["generation"], began,
    )
    checks["eof_stop"] = stop_worker(watch, scope)
    offline = right / "offline-note.txt"
    workspace.write(offline, b"generated while worker was closed")
    began = time.perf_counter()
    watch = fixture.Worker(workspace, exe, "watch", {"scope": scope})
    page, checks["restart_caught_offline_change"] = wait_for_snapshot(
        workspace, exe, watch, scope, page["generation"], began,
    )
    workspace.persist()

    # A same-path replacement must never become the source of the existing scope.
    last_generation = page["generation"]
    relocated = workspace.root / "relocated-original"
    conflicts = move_directory(workspace, source, relocated)
    workspace.mkdir(source)
    replacement = source / "replacement-only.txt"
    workspace.write(replacement, b"another ordinary directory")
    unavailable = await_phase(watch, {"unavailable"}, last_generation)
    manual = fixture.invoke(workspace, exe, "scan", {"root": str(source)}, success=False)
    fixture.require(any("Stop live monitoring before replacing this indexed scope" in line
                        for line in manual["stderr"]),
                    "The manual replacement was refused for the wrong reason")
    frozen = fixture.invoke(workspace, exe, "search", {
        "scope": scope, "name": replacement.name, "exact": True,
    })["result"]
    fixture.require(frozen["total"] == 0 and frozen["generation"] == last_generation,
                    "Replacement directory was mistaken for the original scope")
    replacement_witness = fixture.source_witness(source)
    workspace.write(relocated / "return-note.txt", b"generated outside the original visible path")
    replacement_saved = workspace.root / "relocated-replacement"
    conflicts += move_directory(workspace, source, replacement_saved)
    conflicts += move_directory(workspace, relocated, source)
    began = time.perf_counter()
    page, checks["original_scope_recovered"] = wait_for_snapshot(
        workspace, exe, watch, scope, last_generation, began,
    )
    checks["replacement_rejected"] = {
        "unavailable": unavailable,
        "cached_generation": frozen["generation"],
        "enabled_manual_replacement_refused": manual["exit"] != 0,
        "transient_sharing_conflicts": conflicts,
    }
    fixture.require(fixture.source_witness(replacement_saved) == replacement_witness,
                    "Watcher modified the replacement directory")
    workspace.persist()

    if burst:
        optional_burst(workspace, exe, watch, scope, checks["original_scope_recovered"]["event"])
    policy(workspace, exe, scope, "disabled")
    checks["explicit_stop"] = stop_worker(watch, scope, by_eof=False)
    fixture.invoke(workspace, exe, "watch", {"scope": scope}, success=False)
    preserved = fixture.source_witness(source)
    removal = fixture.invoke(workspace, exe, "remove", {"scope": scope})["result"]
    fixture.require(removal["removed"] is True and
                    not fixture.invoke(workspace, exe, "scopes", {})["result"]["scopes"],
                    "Scope removal did not clear the index")
    fixture.require(fixture.source_witness(source) == preserved and
                    fixture.source_witness(workspace.outside) == outside and
                    fixture.source_witness(replacement_saved) == replacement_witness,
                    "Scope removal changed source, replacement or outside control files")
    checks["scope_removal_preserved_sources"] = True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("--burst", action="store_true",
                        help="Also generate a bounded burst of 2,500 empty files")
    args = parser.parse_args()
    fixture.require(os.name == "nt", "Live Index qualification requires Windows")
    exe = args.exe.resolve(strict=True)
    fixture.require(exe.name.casefold() == "reflexcore.exe", "Unexpected executable")
    workspace = fixture.Workspace()
    workspace.report.update({
        "schema": "reflexcore.file_intelligence.live_qualification.v1",
        "binary_sha256": fixture.sha256(exe),
        "harness_sha256": fixture.sha256(Path(__file__).resolve()),
        "base_harness_sha256": fixture.sha256(HARNESS.resolve()),
    })
    workspace.persist()
    print(f"Owned test root: {workspace.root}\nQualification receipt: {workspace.report_path}", flush=True)
    try:
        qualify(workspace, exe, args.burst)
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
