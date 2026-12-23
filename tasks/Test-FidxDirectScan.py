"""Qualify direct FIDX publication against an owned Windows NTFS observation."""

import argparse
import ctypes
from ctypes import wintypes
import hashlib
from io import BytesIO
import json
import os
from pathlib import Path
from queue import Empty, Queue
import re
import runpy
import subprocess
from threading import Thread
import time
from types import SimpleNamespace


observation = SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name("Test-FidxObservationPair.py"))))
native, fixture, refresh = observation.native, observation.fixture, observation.refresh
wire = native.harness
SCOPE = 17
PAGE_SIZE = 43
TEXT_NAME = "Résumé-Ω.txt"
TEXT_BYTES = "РЕФЛЕКС рефлекс карта. Рефлексы и картами.".encode("utf-8")


def windows_utc_ms():
    # Match the runtime's precise UTC source even under an older Python.
    filetime = wintypes.FILETIME()
    ctypes.windll.kernel32.GetSystemTimePreciseAsFileTime(ctypes.byref(filetime))
    ticks = (filetime.dwHighDateTime << 32) | filetime.dwLowDateTime
    return (ticks - 116_444_736_000_000_000) // 10_000


class ScanWorker(fixture.Worker):
    """Keep the one-shot scanner owner pipe open until its commit barrier."""

    def __init__(self, workspace, exe, profile, source, output, scope, generation, previous):
        self.workspace = workspace
        self.events = Queue(maxsize=256)
        self.progress = []
        self.stderr_size = 0
        self.diagnostic = []
        self.output = b""
        self.operation = "direct FIDX scan"
        args = ["scan", str(source)] if previous is None else ["refresh-scan", str(source), str(previous)]
        workspace.owned(output)
        self.started = time.perf_counter()
        self.child = subprocess.Popen(
            [str(exe), *args, str(output), str(scope), str(generation)],
            cwd=profile, env=native.isolated_environment(profile), stdin=subprocess.PIPE,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, creationflags=subprocess.CREATE_NO_WINDOW,
        )
        workspace.active_workers.add(self.child)
        self.readers = [Thread(target=reader, daemon=True) for reader in (self.read_stdout, self.read_stderr)]
        for reader in self.readers:
            reader.start()

    def await_commit_barrier(self):
        until = time.monotonic() + 15
        while (remaining := until - time.monotonic()) > 0:
            try:
                event = self.events.get(timeout=min(remaining, 0.1))
            except Empty:
                if self.child.poll() is not None and not self.readers[1].is_alive():
                    break
                continue
            if event.get("phase") == "ready_to_publish":
                return event
        raise RuntimeError(f"No live FIDX commit barrier: {self.diagnostic[-4:]}")


def signature(path):
    return fixture.identity(path, False), fixture.sha256(path)


def direct(workspace, exe, profile, source, output, scope, generation, previous=None, *, action="publish"):
    prior = set(output.parent.iterdir())
    legacy_before = time.time_ns() // 1_000_000
    before = windows_utc_ms()
    worker = ScanWorker(workspace, exe, profile, source, output, scope, generation, previous)
    try:
        if action == "early_unbound_permit":
            # The old one-byte permit must never authorize this fresh stage.
            worker.child.stdin.write(b"P")
            worker.child.stdin.flush()
            worker.stop()
        if action in ("publish", "stop"):
            checkpoint = worker.await_commit_barrier()
            challenge = checkpoint.get("challenge")
            fixture.require(isinstance(challenge, str) and re.fullmatch(r"[0-9a-f]{32}", challenge),
                            "Publication did not issue one fresh 128-bit challenge")
            stages = set(output.parent.iterdir()) - prior
            fixture.require(worker.child.poll() is None and not output.exists() and len(stages) == 1,
                            "The commit barrier did not hold one stage and no visible snapshot")
            stage, = stages
            fixture.require(stage.name.endswith(".fidx-partial"), "Publication used an unexpected stage name")
            helper = refresh.recovery
            with helper.file_handle(stage, helper.READ_ATTRIBUTES, helper.SHARE_ALL) as handle:
                stage_id, length = helper.stage_identity(handle)
                state = helper.info(handle, helper.FILE_STANDARD_INFO, helper.StandardInfo())
            stage_info = {"file_identity": stage_id, "logical_bytes": length,
                          "allocated_bytes": state.allocation, **native.counters(worker.child)}
        if action == "publish":
            worker.child.stdin.write(b"P" + bytes.fromhex(challenge))
            worker.child.stdin.flush()
        if action == "stop":
            worker.stop()
        result = worker.finish(timeout=20)
    finally:
        if worker.child.poll() is None:
            worker.stop()
            try:
                worker.child.wait(timeout=5)
            except subprocess.TimeoutExpired:
                worker.child.kill()
                worker.child.wait(timeout=5)
        workspace.active_workers.discard(worker.child)
        if output.exists():
            workspace.files[output] = fixture.identity(output, False)
    after = windows_utc_ms()
    legacy_after = time.time_ns() // 1_000_000

    fixture.require(not list(fixture.nodes(profile)), "Direct scanner wrote hidden profile state")
    if action in ("publish", "stop"):
        result["stage_at_commit_barrier"] = stage_info
    if action != "publish":
        fixture.require(result["exit"] != 0 and result["result"] is None and not output.exists()
                        and set(output.parent.iterdir()) == prior,
                        f"A refused scan published or retained a stage: {result}")
        return result

    receipt = result["result"]
    fixture.require(result["exit"] == 0 and output.exists() and isinstance(receipt, dict)
                    and set(output.parent.iterdir()) == prior | {output},
                    f"Successful scan did not publish exactly one new file: {result}")
    fixture.require((receipt["scope"], receipt["generation"], Path(receipt["root"])) ==
                    (scope, generation, source),
                    "The committed receipt disagrees with the requested scope, generation, or root")
    observed = receipt["observed_utc_ms"]
    fixture.require(before <= observed <= after,
                    f"The committed timestamp {observed} falls outside the precise UTC interval [{before}, {after}]")
    result["clock_interval"] = dict(precise_before_ms=before, precise_after_ms=after,
                                    legacy_before_ms=legacy_before, legacy_after_ms=legacy_after,
                                    legacy_contains_observation=legacy_before <= observed <= legacy_after)
    if not result["clock_interval"]["legacy_contains_observation"]:
        print(f"Legacy Python UTC interval missed the committed observation: {result['clock_interval']}", flush=True)
    published_identity = ":".join(file_identity(output, False))
    fixture.require(published_identity == stage_info["file_identity"],
                    "Published snapshot is a different file from the exact synchronized stage")
    verify_header(output, refresh.directory_identity(source), receipt)
    result["snapshot"] = native.file_sizes([output])[output.name]
    return result


def verify_header(path, identity, receipt):
    with path.open("rb") as stream:
        header = stream.read(108)
        checksum = hashlib.sha256(header[:76])
        while chunk := stream.read(1024 * 1024):
            checksum.update(chunk)
    fields = [int.from_bytes(header[start:end], "little", signed=signed)
              for start, end, signed in ((8, 16, True), (16, 24, True), (24, 28, False), (68, 76, True))]
    fixture.require(header[:8] == b"RCFIDX04" and header[48:64].hex() == identity[1]
                    and int.from_bytes(header[64:68], "little") == {"complete": 1, "partial": 2}[receipt["coverage"]]
                    and fields == [receipt[key] for key in ("scope", "generation", "rows", "observed_utc_ms")]
                    and header[76:] == checksum.digest(),
                    "FIDX file did not bind the exact observation and independent root identity")


def file_identity(path, directory):
    helper = refresh.recovery
    with helper.file_handle(path, helper.READ_ATTRIBUTES, helper.SHARE_ALL, directory=directory) as handle:
        identity = helper.info(handle, helper.FILE_ID_INFO, helper.FileId())
        return f"{identity.volume:016x}", bytes(identity.file).hex()


def page_without_local_id(row):
    return {field: value for field, value in row.items() if field != "id"}


def verify_rows(workspace, baseline, candidate, profile, root, snapshot, receipt, oracle, generation):
    reference = fixture.invoke(workspace, baseline, "scan", {"root": str(root)})["result"]
    fixture.require(reference["generation"] == generation and reference["coverage"] == receipt["coverage"]
                    and receipt["rows"] == len(oracle), "Direct/reference coverage or row count differs")
    scope = {"id": receipt["scope"], "generation": receipt["generation"]}
    seen = {}
    local_ids = set()
    with native.SnapshotSession(workspace, candidate, snapshot, profile) as reader:
        for i, offset in enumerate(range(0, len(oracle), PAGE_SIZE)):
            expected = fixture.page(workspace, baseline, reference, {}, offset=offset, limit=PAGE_SIZE)["result"]
            request = wire.query(scope, i + 1, limit=PAGE_SIZE, offset=offset)
            reader.request(request)
            first, final, _, _ = wire.body_pair(reader, time.perf_counter())
            fixture.require(first.get("total") is None and first["rows"] == final["rows"]
                            and all((page["scope"], page["generation"], page["query_id"],
                                     page["offset"], page["limit"]) ==
                                    (scope["id"], scope["generation"], i + 1, offset, PAGE_SIZE)
                                    for page in (first, final)), "FIDX changed the paged response identity")
            seen_page = fixture.validate_rows(final, root, oracle, scope, PAGE_SIZE)
            fixture.require(seen_page.isdisjoint(seen) and
                            len(seen_page) == min(PAGE_SIZE, len(oracle) - offset),
                            "Missing or duplicate path in FIDX page")
            fixture.require([page_without_local_id(row) for row in final["rows"]] ==
                            [page_without_local_id(row) for row in expected["rows"]],
                            "Direct FIDX changed the ordered reference paths or metadata")
            for row in final["rows"]:
                key = fixture.normalize_path(row["path"], root)
                physical = file_identity(root / key, row["kind"] == "directory")
                fixture.require(row["id"] > 0 and row["id"] not in local_ids
                                and (row["volume_id"], row["file_id"]) == physical,
                                f"Direct FIDX lost the exact physical object: {key}")
                seen[key] = row
                local_ids.add(row["id"])
    fixture.require(seen.keys() == oracle.keys(), "Direct FIDX scan differs from the independent disk traversal")
    return seen


def make_source(workspace, count):
    source = workspace.source
    for name in ("inbox", "archive", "empty"):
        workspace.mkdir(source / name)
    archive, inbox = (source / name for name in ("archive", "inbox"))
    for directory in (inbox, archive):
        workspace.write(directory / "same-name.PDF", directory.name.encode())
    workspace.write(inbox / TEXT_NAME, TEXT_BYTES)
    workspace.write(inbox / "alias-source.bin", b"physical hard link")
    workspace.hardlink(inbox / "alias-source.bin", archive / "alias-peer.bin")
    workspace.write(inbox / "replace-me.old", b"old bytes")
    workspace.write(inbox / "remove-me.txt", b"removed externally")
    long = archive
    for i in range(3):
        long /= f"long-path-{i}-" + "a" * 59
        workspace.mkdir(long)
    long_file = long / "long-path-report.txt"
    workspace.write(long_file, b"long file")
    fixture.require(len(str(long_file)) > 260, "Missing long-path control")
    for i in range(count):
        parent = (inbox, archive)[i % 2]
        workspace.write(parent / f"report-{i:04}.txt", bytes([i % 251]) * (19 + i % 99))
    workspace.write(workspace.outside / "outside-only.txt", b"out of scope")


def verify_session_transport(workspace, candidate, profile, snapshot, receipt):
    scope = {"id": receipt["scope"], "generation": receipt["generation"]}
    request = wire.query(scope, 71, limit=200)
    before = signature(snapshot)

    def session_factory():
        return native.SnapshotSession(workspace, candidate, snapshot, profile)

    # Read a healthy page first to witness the exact preserved generation and
    # to determine whether this optional fixture is large enough for pressure.
    with session_factory() as session:
        session.request(request)
        page, final, _, _ = wire.body_pair(session, session.started)
        fixture.require(final["total"] == receipt["rows"] and
                        page["rows"] == final["rows"] and
                        final["generation"] == scope["generation"],
                        "FIDX framed session lost its pinned observation")
        session.request(wire.query(scope, 72, generation=scope["generation"] + 1))
        wire.expect_refusal(session)
        session.request(request)
        _, reopened, _, _ = wire.body_pair(session, session.started)
        fixture.require(reopened["rows"] == final["rows"],
                        "A refused query invalidated the immutable session")

    checks = {"same_generation": True, "refusal_then_recovery": True}
    # The common helper bounds the real Windows pipe capacity below 32 KiB.
    # Default CI fixtures easily exceed it; smaller developer fixtures may not.
    if len(json.dumps(page, ensure_ascii=False, separators=(",", ":")).encode("utf-8")) >= 32_768:
        for name, options in [
            ("preview_eof", {}),
            ("terminal_eof", {"terminal": True}),
            ("pipeline", {"pipeline": True}),
        ]:
            checks[name] = wire.cancel_under_pressure(
                workspace, candidate, request, session_factory=session_factory, **options)
        with session_factory() as session:
            session.request(request)
            _, recovered, _, _ = wire.body_pair(session, session.started)
            fixture.require(recovered["rows"] == final["rows"],
                            "Retired FIDX sessions did not reopen the pinned snapshot")
    else:
        checks["pressure_skipped"] = "requested fixture too small to guarantee pipe saturation"
    fixture.require(signature(snapshot) == before,
                    "Session retirement modified the sealed snapshot")
    return checks


def verify_content(workspace, candidate, profile, snapshot, receipt, rows):
    row = rows[f"inbox/{TEXT_NAME}"]
    query = {"scope": receipt["scope"], "generation": receipt["generation"],
             "ids": [row["id"]], "terms": ["рефлекс", "карта"]}
    env = native.isolated_environment(profile)

    def invoke(request):
        payload = json.dumps(request, ensure_ascii=False).encode("utf-8")
        result = refresh.invoke(workspace, candidate, env, "content", snapshot,
                                len(payload).to_bytes(4, "little") + payload)
        stream = BytesIO(result.stdout)
        reply = wire.read_frame(stream)
        fixture.require(result.returncode == 0 and reply and reply[0] == b"F"
                        and wire.read_frame(stream) is None,
                        f"Directly indexed content did not return one verified frame: {result.stderr!r}")
        return reply[1]

    expected = {"id": row["id"], "sha256": hashlib.sha256(TEXT_BYTES).hexdigest(),
                "terms": [{"term": "карта", "count": 1}, {"term": "рефлекс", "count": 2}], "matched": True}
    body = invoke(query)
    fixture.require((body["scope"], body["generation"]) == (query["scope"], query["generation"])
                    and body["files"] == [expected] and body["skipped_before_date"] == 0,
                    "Selected direct-scan content or its independent hash/keywords are incorrect")
    cutoff = invoke(dict(query, modified_since_utc_ms=row["modified_utc_ms"] + 1))
    fixture.require(cutoff["files"] == [] and cutoff["skipped_before_date"] == 1,
                    "Date cutoff read or reported content older than the requested boundary")
    return {"selected_files": 1, "term_counts": [2, 1], "independent_hash_match": True, "before_date_skips": 1}


def replaced_root_control(workspace, candidate, profile, snapshots):
    root, retired = (workspace.outside / name for name in ("replace-root", "retired-root"))
    workspace.mkdir(root)
    workspace.write(root / "owned.txt", b"before replacement")
    prior = snapshots / "other-1.rcidx"
    current = snapshots / "other-2.rcidx"
    previous = direct(workspace, candidate, profile, root, prior, SCOPE + 1, 1)
    workspace.overwrite(root / "owned.txt", b"second generation")
    current_run = direct(workspace, candidate, profile, root, current, SCOPE + 1, 2, prior)
    exact = [signature(prior), signature(current)]
    old_id = refresh.directory_identity(root)
    refresh.move_root(workspace, root, retired)
    workspace.mkdir(root)
    workspace.write(root / "owned.txt", b"second generation")
    new_id = refresh.directory_identity(root)
    fixture.require(old_id[0] == new_id[0] and old_id[1] != new_id[1],
                    "The replacement root must have a different identity on the same volume")
    replacement_witness = fixture.source_witness(root)
    refused = direct(workspace, candidate, profile, root, snapshots / "other-3.rcidx",
                     SCOPE + 1, 3, current, action="refuse")
    pair = observation.pair(workspace, candidate, native.isolated_environment(profile), current, prior)
    fixture.require("ready_to_publish" not in [event.get("phase") for event in refused["progress"]]
                    and pair["comparison"] == "complete"
                    and pair["current"]["observed_utc_ms"] == current_run["result"]["observed_utc_ms"]
                    and pair["previous"]["observed_utc_ms"] == previous["result"]["observed_utc_ms"]
                    and [signature(prior), signature(current)] == exact
                    and fixture.source_witness(root) == replacement_witness,
                    "Same-path replacement changed or invalidated the last committed pair")
    return {"original_root": old_id, "replacement_root": new_id, "failure": refused["stderr"],
            "last_pair_reopened": True}


def qualify(workspace, candidate, baseline, count):
    source = workspace.source
    profile, snapshots = (workspace.root / name for name in ("direct-profile", "committed"))
    workspace.mkdir(profile)
    workspace.mkdir(snapshots)
    make_source(workspace, count)
    outside = fixture.source_witness(workspace.outside)
    phases, checks = {}, workspace.report["checks"]
    workspace.report["generations"] = phases
    old, new, partial = (snapshots / f"generation-{generation}.rcidx" for generation in range(1, 4))
    original = fixture.source_witness(source)
    oracle1 = fixture.metadata_baseline(source)
    phases["1"] = direct(workspace, candidate, profile, source, old, SCOPE, 1)
    fixture.require(not workspace.db.exists() and fixture.source_witness(source) == original,
                    "First direct publication depended on a SQLite fixture or modified source files")
    old_stamp = signature(old)
    rows1 = verify_rows(workspace, baseline, candidate, profile, source, old, phases["1"]["result"], oracle1, 1)
    checks["framed_session"] = verify_session_transport(workspace, candidate, profile, old, phases["1"]["result"])
    checks["direct_content"] = verify_content(workspace, candidate, profile, old, phases["1"]["result"], rows1)

    inbox, archive = (source / name for name in ("inbox", "archive"))
    workspace.move(inbox / "replace-me.old", archive / "moved-renamed.old")
    workspace.write(inbox / "replace-me.old", b"new physical object")
    workspace.delete(inbox / "remove-me.txt")
    workspace.write(inbox / "added.txt", b"created externally")
    workspace.overwrite(inbox / "alias-source.bin", b"metadata changes through both alias paths")
    after = fixture.source_witness(source)
    oracle2 = fixture.metadata_baseline(source)
    phases["2"] = direct(workspace, candidate, profile, source, new, SCOPE, 2, old)
    rows2 = verify_rows(workspace, baseline, candidate, profile, source, new, phases["2"]["result"], oracle2, 2)
    moved_id = rows1["inbox/replace-me.old"]["file_id"]
    fixture.require(moved_id == rows2["archive/moved-renamed.old"]["file_id"]
                    and moved_id != rows2["inbox/replace-me.old"]["file_id"]
                    and "inbox/remove-me.txt" not in rows2 and "inbox/added.txt" in rows2,
                    "The direct refresh lost an independently controlled move/replacement/add/remove")
    for rows in (rows1, rows2):
        a, b = rows["inbox/alias-source.bin"], rows["archive/alias-peer.bin"]
        fixture.require(a["id"] != b["id"] and a["file_id"] == b["file_id"]
                        and a["file_id"] == rows1["inbox/alias-source.bin"]["file_id"]
                        and a["size_bytes"] == b["size_bytes"], "FIDX merged or split the wrong hard-link identities")
    fixture.require(fixture.source_witness(source) == after, "Direct refresh changed its source")

    env = native.isolated_environment(profile)
    pair = observation.pair(workspace, candidate, env, new, old)
    new_stamp = signature(new)
    fixture.require(pair["comparison"] == "complete" and pair["scope"] == SCOPE
                    and Path(pair["root"]) == source, "Independent FIDX reader rejected the committed pair")
    stopped = direct(workspace, candidate, profile, source, partial, SCOPE, 3, new, action="stop")
    fixture.require(any(item.get("phase") == "ready_to_publish" for item in stopped["progress"])
                    and observation.pair(workspace, candidate, env, new, old) == pair
                    and signature(old) == old_stamp and signature(new) == new_stamp
                    and fixture.source_witness(source) == after,
                    "Owner EOF at the commit barrier changed the committed pair or source")
    checks["stop_at_publish_barrier"] = stopped

    early_attempt = direct(workspace, candidate, profile, source, partial, SCOPE, 3, new,
                           action="early_unbound_permit")
    fixture.require(observation.pair(workspace, candidate, env, new, old) == pair
                    and signature(old) == old_stamp and signature(new) == new_stamp
                    and fixture.source_witness(source) == after,
                    "An unbound early permit changed the last committed pair or source")
    checks["early_unbound_permit_refused"] = early_attempt

    fixture.require(workspace.junction(workspace.outside, source / "excluded-junction"),
                    "Owned junction could not establish partial coverage")
    after_junction = fixture.source_witness(source)
    phases["3"] = direct(workspace, candidate, profile, source, partial, SCOPE, 3, new)
    rows3 = verify_rows(workspace, baseline, candidate, profile, source, partial,
                        phases["3"]["result"], fixture.metadata_baseline(source), 3)
    coverage = observation.pair(workspace, candidate, env, partial, new)
    fixture.require(coverage["comparison"] == "limited_coverage" and
                    coverage["current"]["coverage"] == "partial" and fixture.source_witness(source) == after_junction
                    and fixture.source_witness(workspace.outside) == outside,
                    "Direct scanner overstated coverage, followed a junction or modified a source")
    checks.update(ordered_rows=[len(rows1), len(rows2), len(rows3)], previous_pair=pair,
                  partial_pair=coverage, sqlite_intermediate_absent=True, hardlink_aliases_preserved=True,
                  source_untouched=True)
    checks["same_path_replacement"] = replaced_root_control(workspace, candidate, profile, snapshots)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("--sha256", required=True, help="Expected exact FIDX candidate digest")
    parser.add_argument("--baseline-sha256", default=native.BASELINE_SHA256,
                        help="Expected SQLite reference digest (defaults to the historical baseline)")
    parser.add_argument("--files", type=int, default=128)
    args = parser.parse_args()
    candidate, baseline = (path.resolve(strict=True) for path in (args.candidate, args.baseline))
    pinned = [(candidate, args.sha256.lower()), (baseline, args.baseline_sha256.lower())]
    fixture.require(os.name == "nt" and 32 <= args.files <= 2048
                    and all(fixture.sha256(path) == digest for path, digest in pinned),
                    "Use exact Windows executables and a bounded owned fixture")
    workspace = fixture.Workspace()
    workspace.report.update(schema="reflexcore.file_intelligence.fidx_direct_scan.v1",
                            candidate_sha256=pinned[0][1], baseline_sha256=pinned[1][1],
                            generated_files=args.files, harness_sha256=fixture.sha256(Path(__file__)))
    workspace.persist()
    print(f"Qualification receipt: {workspace.report_path}", flush=True)
    try:
        qualify(workspace, candidate, baseline, args.files)
        fixture.require(all(fixture.sha256(path) == digest for path, digest in pinned),
                        "A pinned executable changed during the fixture")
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
