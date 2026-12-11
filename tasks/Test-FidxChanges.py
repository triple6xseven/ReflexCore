"""Qualify native FIDX comparisons against independently witnessed NTFS changes."""

import argparse
import ctypes
from ctypes import wintypes
import json
import os
from pathlib import Path
from queue import Queue
import runpy
import subprocess
from threading import Thread
import time
from types import SimpleNamespace


active = SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name("Test-FidxActiveGeneration.py"))))
fresh = SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name("Test-FidxFreshness.py"))))
direct, fixture, native, scope = active.direct, active.fixture, active.native, active.SCOPE
PAGE_SIZE = 3


def observed(workspace):
    source, outside = workspace.source, workspace.outside
    return {"source": fixture.source_witness(source), "outside": fixture.source_witness(outside)}


def identity(workspace, path):
    return direct.file_identity(workspace.source / path, False)


def change_creation_time(workspace, path, expected_identity):
    workspace.verify_root()
    workspace.owned(path)
    fixture.require(fixture.identity(path, False) == workspace.files[path],
                    "Creation-time control lost its owned file")
    before = fixture.entry_stat(path)
    digest = fixture.sha256(path)
    helper = direct.refresh.recovery
    kernel = helper.kernel
    for function in (kernel.GetFileTime, kernel.SetFileTime):
        function.argtypes = [wintypes.HANDLE] + [ctypes.POINTER(wintypes.FILETIME)] * 3
        function.restype = wintypes.BOOL
    original = wintypes.FILETIME()
    observed = wintypes.FILETIME()
    write_attributes = 0x100
    with helper.file_handle(path, helper.READ_ATTRIBUTES | write_attributes, 0) as handle:
        exact, length = helper.stage_identity(handle)
        fixture.require(exact == ":".join(expected_identity) and length == before.st_size,
                        "Creation-time control did not open the independently verified single link")
        if not kernel.GetFileTime(handle, ctypes.byref(original), None, None):
            raise ctypes.WinError(ctypes.get_last_error())
        original_ticks = (original.dwHighDateTime << 32) | original.dwLowDateTime
        target_ticks = original_ticks + 24 * 60 * 60 * 10_000_000
        target = wintypes.FILETIME(target_ticks & 0xFFFFFFFF, target_ticks >> 32)
        if not kernel.SetFileTime(handle, ctypes.byref(target), None, None):
            raise ctypes.WinError(ctypes.get_last_error())
        if not kernel.GetFileTime(handle, ctypes.byref(observed), None, None):
            raise ctypes.WinError(ctypes.get_last_error())
        fixture.require((observed.dwHighDateTime << 32) | observed.dwLowDateTime == target_ticks,
                        "Setting creation time did not change the pinned object as requested")
    after = fixture.entry_stat(path)
    fixture.require(direct.file_identity(path, False) == expected_identity
                    and after.st_birthtime_ns - before.st_birthtime_ns == 24 * 60 * 60 * 1_000_000_000
                    and after.st_mtime_ns == before.st_mtime_ns and after.st_nlink == 1
                    and fixture.sha256(path) == digest,
                    "The creation-time change replaced the source or altered content or write time")
    return {"first_creation_filetime": original_ticks, "second_creation_filetime": target_ticks,
            "first_creation_ns": before.st_birthtime_ns, "second_creation_ns": after.st_birthtime_ns,
            "file_identity": expected_identity, "single_link": True, "unchanged_content_sha256": digest}


def make_baseline(workspace):
    src = workspace.source
    for name in ("left", "right", "covered-subtree"):
        workspace.mkdir(src / name)
    for name, body in {
        "rename-old.txt": b"same uniquely linked file after rename",
        "left/move.bin": b"same file after moving to the other folder",
        "creation-old.txt": b"same single-linked file with externally changed creation time",
        "alias-primary.txt": b"two names visible in the selected scope",
        "exterior-old.txt": b"one visible name with a second link outside the selected scope",
        "metadata.txt": b"old",
        "missing.txt": b"deleted externally from a complete scope",
        "replace.txt": b"same bytes at a new physical identity",
        "unchanged.txt": b"unchanged",
        "covered-subtree/still-there.txt": b"present below the skipped subtree",
    }.items():
        workspace.write(src / name, body)
    workspace.hardlink(src / "alias-primary.txt", src / "alias-old.txt")
    workspace.hardlink(src / "exterior-old.txt", workspace.outside / "exterior-witness.txt")


def change_sources(workspace):
    src = workspace.source
    paths = ("rename-old.txt", "left/move.bin", "creation-old.txt", "alias-primary.txt", "exterior-old.txt",
             "metadata.txt", "missing.txt", "replace.txt", "unchanged.txt")
    before = {path: identity(workspace, path) for path in paths}
    link_counts = {path: fixture.entry_stat(src / path).st_nlink for path in paths}
    replacement_digest = fixture.sha256(src / "replace.txt")
    original_stat = fixture.entry_stat(src / "replace.txt")
    creation_before_rename = fixture.entry_stat(src / "creation-old.txt").st_birthtime_ns
    outside_witness = workspace.outside / "exterior-witness.txt"
    fixture.require(link_counts["rename-old.txt"] == link_counts["left/move.bin"] == 1
                    and link_counts["exterior-old.txt"] == link_counts["alias-primary.txt"] == 2
                    and direct.file_identity(outside_witness, False) == before["exterior-old.txt"],
                    "The standard-user fixture did not establish the needed NTFS link evidence")

    workspace.move(src / "rename-old.txt", src / "Renamed-\u03a9.txt")
    workspace.move(src / "left/move.bin", src / "right/move.bin")
    workspace.move(src / "creation-old.txt", src / "creation-new.txt")
    creation = change_creation_time(workspace, src / "creation-new.txt", before["creation-old.txt"])
    workspace.hardlink(src / "alias-primary.txt", src / "alias-new.txt")
    workspace.delete(src / "alias-old.txt")
    workspace.hardlink(outside_witness, src / "exterior-new.txt")
    workspace.delete(src / "exterior-old.txt")
    workspace.overwrite(src / "metadata.txt", b"size changed without replacing the file")
    workspace.move(src / "replace.txt", workspace.outside / "retained-original-replacement.txt")
    workspace.write(src / "replace.txt", b"same bytes at a new physical identity")
    new_leaf = src / "replace.txt"
    fixture.require(fixture.identity(new_leaf, False) == workspace.files[new_leaf],
                    "Replacement fixture lost ownership before setting metadata")
    os.utime(fixture.long_path(new_leaf), ns=(original_stat.st_atime_ns, original_stat.st_mtime_ns))
    workspace.write(src / "added.txt", b"new independently allocated file")
    workspace.delete(src / "missing.txt")

    next_paths = ("Renamed-\u03a9.txt", "right/move.bin", "creation-new.txt", "alias-primary.txt", "alias-new.txt",
                  "exterior-new.txt", "metadata.txt", "replace.txt", "unchanged.txt", "added.txt")
    after = {path: identity(workspace, path) for path in next_paths}
    fixture.require(before["rename-old.txt"] == after["Renamed-\u03a9.txt"]
                    and before["left/move.bin"] == after["right/move.bin"]
                    and before["creation-old.txt"] == after["creation-new.txt"]
                    and link_counts["creation-old.txt"] == 1
                    and creation_before_rename == creation["first_creation_ns"]
                    and before["alias-primary.txt"] == after["alias-primary.txt"] == after["alias-new.txt"]
                    and before["exterior-old.txt"] == after["exterior-new.txt"]
                    == direct.file_identity(outside_witness, False)
                    and before["metadata.txt"] == after["metadata.txt"]
                    and before["unchanged.txt"] == after["unchanged.txt"]
                    and before["replace.txt"] != after["replace.txt"]
                    and not {before["replace.txt"], before["missing.txt"]}.intersection(after.values())
                    and fixture.sha256(new_leaf) == replacement_digest
                    and fixture.entry_stat(new_leaf).st_mtime_ns == original_stat.st_mtime_ns
                    and not (src / "missing.txt").exists()
                    and fixture.entry_stat(src / "exterior-new.txt").st_nlink == 2
                    and fixture.entry_stat(src / "alias-new.txt").st_nlink == 2,
                    "Unrelated IDs, equal metadata, alias identity or exact move witness is missing")

    return {"first_file_ids": before, "second_file_ids": after, "first_link_counts": link_counts,
            "outside_alias_identity": direct.file_identity(outside_witness, False),
            "changed_creation_control": creation, "replacement_content_and_mtime_matched": True}


def publish(workspace, exe, store, expected, coverage, *, legacy=False):
    legacy_first_ms = time.time_ns() // 1_000_000
    first_ms = direct.windows_utc_ms()
    source = observed(workspace)
    operation = "advance" if legacy else "advance-changes"
    with fresh.worker(workspace, exe, operation, store, expected) as attempt:
        stage = attempt.checkpoint()
        target = active.generation_path(store, expected + 1)
        fixture.require(not target.exists(), "A stage was visible as a committed generation")
        attempt.permit(stage)
        result = attempt.finish(timeout=20)
        fixture.require(result["exit"] == 0 and not attempt.stage.exists(),
                        f"Fixture scan or publication failed: {result}")
        active.remember_publication(workspace, target, stage)
    final_ms = direct.windows_utc_ms()
    legacy_final_ms = time.time_ns() // 1_000_000
    row = result["result"]
    fixture.require(row["scope"] == scope and row["generation"] == expected + 1
                    and Path(row["root"]) == workspace.source and row["coverage"] == coverage
                    and bool(row["skipped"]) == (coverage == "partial")
                    and first_ms <= row["observed_utc_ms"] <= final_ms
                    and observed(workspace) == source,
                    "The committed observation disagrees with source, time or coverage evidence")
    row["clock_interval"] = {"precise_before_ms": first_ms, "precise_after_ms": final_ms,
                             "legacy_before_ms": legacy_first_ms, "legacy_after_ms": legacy_final_ms,
                             "legacy_contains_observation":
                                 legacy_first_ms <= row["observed_utc_ms"] <= legacy_final_ms}
    row["snapshot_sha256"] = fixture.sha256(target)
    return row


def establish_partial_capture(workspace):
    src = workspace.source
    old_dir = src / "covered-subtree"
    retired = workspace.outside / "same-physical-subtree"
    before = identity(workspace, "covered-subtree/still-there.txt")
    direct.refresh.move_root(workspace, old_dir, retired)
    fixture.require(workspace.junction(retired, old_dir), "Could not create the owned NTFS junction")
    fixture.require(fixture.entry_stat(old_dir).st_file_attributes & fixture.REPARSE
                    and direct.file_identity(retired / "still-there.txt", False) == before
                    and fixture.sha256(old_dir / "still-there.txt") == fixture.sha256(retired / "still-there.txt"),
                    "The skipped subtree did not retain the old visible file behind its junction")
    return {"retained_file_identity": before, "original_path": "covered-subtree/still-there.txt"}


def store_witness(store):
    return {entry.name: direct.signature(entry) for entry in store.iterdir()}

class CompareWorker(fixture.Worker):
    def __init__(self, workspace, exe, store, generation, offset, limit, owner_eof):
        self.workspace = workspace
        self.events = Queue(maxsize=256)
        self.progress = []
        self.stderr_size = 0
        self.diagnostic = []
        self.output = b""
        self.operation = "compare owned FIDX generations"
        self.first_ms = None
        self.started = time.perf_counter()
        self.child = subprocess.Popen(
            [str(exe), "changes", str(store), str(scope), str(generation), str(offset), str(limit)],
            cwd=workspace.profile, env=native.isolated_environment(workspace.profile),
            stdin=subprocess.DEVNULL if owner_eof else subprocess.PIPE,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, creationflags=subprocess.CREATE_NO_WINDOW,
        )
        self.workspace.active_workers.add(self.child)
        self.readers = [Thread(target=self.read_stdout, daemon=True),
                        Thread(target=self.read_stderr, daemon=True)]
        for reader in self.readers:
            reader.start()

    def stop(self):
        if self.child.stdin is not None:
            super().stop()

    def read_stdout(self):
        first = self.child.stdout.readline(fixture.OUTPUT_LIMIT + 1)
        if first:
            self.first_ms = (time.perf_counter() - self.started) * 1000
        self.output = first + self.child.stdout.read(max(0, fixture.OUTPUT_LIMIT + 1 - len(first)))
        if len(self.output) > fixture.OUTPUT_LIMIT:
            while self.child.stdout.read(65536):
                pass


def compare(workspace, exe, store, generation, offset=0, limit=PAGE_SIZE, *, refused=False, eof=False):
    worker = CompareWorker(workspace, exe, store, generation, offset, limit, eof)
    try:
        run = worker.finish(timeout=20)
        if refused or eof:
            fixture.require((eof or run["exit"] != 0) and run["result"] is None
                            and worker.first_ms is None, f"Cancelled or invalid comparison emitted data: {run}")
        else:
            fixture.require(run["exit"] == 0 and isinstance(run["result"], dict)
                            and worker.first_ms is not None, f"Comparison failed: {run}")
        run["first_page_ms"] = worker.first_ms
        return run
    finally:
        if worker.child.poll() is None:
            worker.stop()
            worker.child.kill()
            worker.child.wait(timeout=5)
        for reader in worker.readers:
            reader.join(3)
            fixture.require(not reader.is_alive(), "Owned comparison stream did not end")
        worker.child.stdout.close()
        worker.child.stderr.close()
        workspace.active_workers.discard(worker.child)


def row_key(row):
    # Compare exact path spelling exposed by the native snapshot with a
    # portable separator in the fixture's independent expectations.
    def relative(path):
        return None if path is None else Path(path).as_posix()
    return row["kind"], row.get("reason"), relative(row.get("before")), relative(row.get("after"))


def paged(workspace, exe, store, first, second, comparison):
    result = []
    summary = None
    samples = []
    offset = 0
    while offset is not None:
        fixture.require(len(samples) < 20, "Unbounded pagination on the tiny owned fixture")
        receipt = compare(workspace, exe, store, second["generation"], offset)
        reply = receipt["result"]
        samples.append({key: receipt[key] for key in ("first_page_ms", "elapsed_ms", "peak_working_set_bytes")})
        observations = [reply["previous"], reply["current"]]
        fixture.require(reply["comparison"] == comparison and reply["scope"] == scope
                        and Path(reply["root"]) == workspace.source and reply["offset"] == offset
                        and all(obs is not None and all(obs[k] == sealed[k]
                                for k in ("generation", "observed_utc_ms", "coverage"))
                                for obs, sealed in zip(observations, (first, second)))
                        and 0 <= len(reply["rows"]) <= PAGE_SIZE,
                        f"Comparison lost exact scope, bound observation or page identity: {reply}")
        counts = reply["summary"]
        fixture.require(counts.keys() == {"added", "missing", "moved_or_renamed", "metadata_changed", "uncertain"}
                        and all(isinstance(value, int) and value >= 0 for value in counts.values())
                        and reply["total"] == sum(counts.values())
                        and (summary is None or summary == counts),
                        f"Invalid or changing comparison summary: {counts}")
        summary = counts
        rows = [row_key(row) for row in reply["rows"]]
        result.extend(rows)
        offset_next = offset + len(rows) if offset + len(rows) < reply["total"] else None
        fixture.require(reply["next_offset"] == offset_next and (offset_next is None or rows),
                        f"Comparison pagination skipped or repeated an offset: {reply}")
        offset = offset_next

    fixture.require(len(result) == len(set(result)) == sum(summary.values())
                    and all(sum(row[0] == kind for row in result) == count for kind, count in summary.items()),
                    f"Paged rows and exact category counts disagree: {result}")
    return {"summary": summary, "rows": result, "process_samples": samples}


def qualify(workspace, exe):
    make_baseline(workspace)
    store = workspace.root / "owned-change-store"
    checks = workspace.report["checks"]
    active.initialize(workspace, exe, workspace.source, store)
    initial = publish(workspace, exe, store, 0, "complete")
    checks["generation_1"] = initial
    baseline_missing = compare(workspace, exe, store, 1)["result"]
    fixture.require(baseline_missing["comparison"] == "no_baseline"
                    and baseline_missing["reason"] == "missing_previous"
                    and baseline_missing["previous"] is None and not baseline_missing["rows"],
                    f"A first scan invented comparison rows: {baseline_missing}")
    checks["baseline_missing"] = baseline_missing

    checks["independent_filesystem_evidence"] = change_sources(workspace)
    second = publish(workspace, exe, store, 1, "complete")
    checks["generation_2"] = second
    source = observed(workspace)
    store_before = store_witness(store)
    complete = paged(workspace, exe, store, initial, second, "complete")
    checks["complete_pair"] = complete
    wanted = {
        ("added", None, None, "added.txt"),
        ("missing", None, "missing.txt", None),
        ("moved_or_renamed", None, "rename-old.txt", "Renamed-\u03a9.txt"),
        ("moved_or_renamed", None, "left/move.bin", "right/move.bin"),
        ("uncertain", "creation_time_unproved", "creation-old.txt", None),
        ("uncertain", "creation_time_unproved", None, "creation-new.txt"),
        ("metadata_changed", None, "metadata.txt", "metadata.txt"),
        ("uncertain", "identity_changed", "replace.txt", "replace.txt"),
        ("uncertain", "link_aliases", "alias-old.txt", None),
        ("uncertain", "link_aliases", None, "alias-new.txt"),
        ("uncertain", "single_link_unproved", "exterior-old.txt", None),
        ("uncertain", "single_link_unproved", None, "exterior-new.txt"),
    }
    directory_metadata = {("metadata_changed", None, name, name) for name in ("left", "right")}
    actual = set(complete["rows"])
    fixture.require(wanted <= actual <= wanted | directory_metadata,
                    f"Complete comparison misclassified independently known outcomes: missing {wanted - actual}, extra {actual - wanted}")
    comparison_runs = [compare(workspace, exe, store, 2) for _ in range(3)]
    fixture.require(all(run["result"] == comparison_runs[0]["result"] for run in comparison_runs),
                    "Cold workers disagreed on the first page of the sealed pair")
    checks["first_page_restarts"] = [{key: run[key] for key in (
        "first_page_ms", "elapsed_ms", "peak_working_set_bytes")} for run in comparison_runs]
    checks["invalid_page_limit"] = compare(workspace, exe, store, 2, limit=129, refused=True)
    checks["cancelled_owner_eof"] = compare(workspace, exe, store, 2, eof=True)
    fixture.require(observed(workspace) == source and store_witness(store) == store_before,
                    "Comparison, paging or cancellation changed the source or stored pair")

    # A legacy successor records a true singleton rename without the new NTFS
    # link witness. The same file ID alone must not qualify it as a move.
    src = workspace.source
    prior_id = identity(workspace, "unchanged.txt")
    workspace.move(src / "unchanged.txt", src / "legacy-renamed.txt")
    fixture.require(identity(workspace, "legacy-renamed.txt") == prior_id
                    and fixture.entry_stat(src / "legacy-renamed.txt").st_nlink == 1,
                    "Legacy control did not retain the exact singly linked file")
    third = publish(workspace, exe, store, 2, "complete", legacy=True)
    checks["generation_3_legacy"] = third
    legacy = paged(workspace, exe, store, second, third, "complete")
    checks["legacy_comparison"] = legacy
    fixture.require(set(legacy["rows"]) == {
        ("uncertain", "single_link_unproved", "unchanged.txt", None),
        ("uncertain", "single_link_unproved", None, "legacy-renamed.txt"),
    }, f"A legacy row was upgraded to certain link continuity: {legacy}")
    checks["superseded_page_refused"] = compare(workspace, exe, store, 2, 3, refused=True)

    # Physically preserve the file, but put the previous path behind an owned
    # junction the scanner must skip. A missing row is unverified.
    checks["partial_filesystem_evidence"] = establish_partial_capture(workspace)
    fourth = publish(workspace, exe, store, 3, "partial")
    checks["generation_4_partial"] = fourth
    source = observed(workspace)
    store_before = store_witness(store)
    partial = paged(workspace, exe, store, third, fourth, "limited_coverage")
    checks["partial_comparison"] = partial
    fixture.require(partial["summary"]["missing"] == partial["summary"]["moved_or_renamed"] == 0
                    and ("uncertain", "partial_coverage", "covered-subtree/still-there.txt", None) in partial["rows"]
                    and all(not row[3] or "same-physical-subtree" not in row[3] for row in partial["rows"]),
                    f"An absent observation in a skipped subtree was reported as missing or moved: {partial}")
    fixture.require(observed(workspace) == source and store_witness(store) == store_before
                    and not workspace.active_workers and not list(fixture.nodes(workspace.profile))
                    and not workspace.db.exists(), "The partial comparison changed data or created index/worker state")
    checks["source_unchanged_by_fidx"] = checks["committed_pair_unchanged_by_comparison"] = True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--sha256", required=True, help="Expected exact FIDX candidate digest")
    args = parser.parse_args()
    candidate = args.candidate.resolve(strict=True)
    digest = args.sha256.lower()
    fixture.require(os.name == "nt" and fixture.sha256(candidate) == digest, "Use the pinned Windows candidate")
    workspace = fixture.Workspace()
    workspace.report.update(schema="reflexcore.file_intelligence.fidx_changes.v1",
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
