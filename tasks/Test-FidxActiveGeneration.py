"""Qualify FIDX active generation selection and retention on one owned NTFS scope."""

import argparse
from contextlib import contextmanager, ExitStack
import hashlib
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


direct = SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name("Test-FidxDirectScan.py"))))
fixture, native, observation = direct.fixture, direct.native, direct.observation
SCOPE = 159


def generation_path(store, number):
    return store / f"g-{number:020}.fidx"


def command(workspace, exe, operation, *arguments, success=True):
    started = time.perf_counter()
    result = subprocess.run(
        [str(exe), operation, *map(str, arguments)], cwd=workspace.profile,
        env=native.isolated_environment(workspace.profile), input=b"",
        capture_output=True, timeout=20, creationflags=subprocess.CREATE_NO_WINDOW,
    )
    fixture.require((result.returncode == 0) == success,
                    f"Unexpected {operation} exit {result.returncode}: {result.stderr!r}")
    if not success:
        fixture.require(not result.stdout.strip(), f"Refused {operation} emitted a receipt")
        return {"exit": result.returncode, "stderr": result.stderr.decode("utf-8", "replace").strip()}
    reply = json.loads(result.stdout)
    fixture.require(isinstance(reply, dict), f"{operation} did not return a JSON object")
    return reply, (time.perf_counter() - started) * 1000


class AdvanceWorker(fixture.Worker):
    def __init__(self, workspace, exe, source, store, generation, drop_receipt):
        self.workspace = workspace
        self.events = Queue(maxsize=256)
        self.progress = []
        self.stderr_size = 0
        self.diagnostic = []
        self.output = b""
        self.operation = "advance active FIDX"
        self.started = time.perf_counter()
        self.preexisting_stages = set(store.glob(".reflex-fidx-*.fidx-partial"))
        self.child = subprocess.Popen(
            [str(exe), "advance", str(source), str(store), str(SCOPE), str(generation)],
            cwd=workspace.profile, env=native.isolated_environment(workspace.profile),
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            creationflags=subprocess.CREATE_NO_WINDOW,
        )
        self.workspace.active_workers.add(self.child)
        self.stage = store / f".reflex-fidx-{self.child.pid}.fidx-partial"
        self.readers = [Thread(target=self.read_stderr, daemon=True)]
        if drop_receipt:
            self.child.stdout.close()
        else:
            self.readers.append(Thread(target=self.read_stdout, daemon=True))
        for reader in self.readers:
            reader.start()

    def checkpoint(self):
        until = time.monotonic() + 15
        while (remaining := until - time.monotonic()) > 0:
            try:
                event = self.events.get(timeout=min(remaining, 0.1))
            except Empty:
                if self.child.poll() is not None and not self.readers[0].is_alive():
                    break
                continue
            if event.get("phase") == "ready_to_publish":
                challenge = event.get("challenge")
                fixture.require(isinstance(challenge, str) and re.fullmatch(r"[a-f0-9]{32}", challenge),
                                "Stage did not issue an exact challenge")
                options = [self.stage.parent / f".reflex-fidx-{self.child.pid}{suffix}.fidx-partial"
                           for suffix in ["", *(f"-{i}" for i in range(1, 8))]]
                candidates = [p for p in options if p not in self.preexisting_stages and p.exists()]
                fixture.require(len(candidates) == 1, "Could not identify the new writer stage")
                self.stage = candidates[0]
                self.workspace.owned(self.stage)
                helper = direct.refresh.recovery
                with helper.file_handle(self.stage, helper.READ_ATTRIBUTES, helper.SHARE_ALL) as handle:
                    helper.stage_identity(handle)
                    allocated = helper.info(handle, helper.FILE_STANDARD_INFO, helper.StandardInfo()).allocation
                self.workspace.files[self.stage] = fixture.identity(self.stage, False)
                return {"challenge": challenge, "stage_bytes": allocated,
                        "file_identity": direct.file_identity(self.stage, False),
                        **native.counters(self.child)}
        raise RuntimeError(f"No live advance commit barrier: {self.diagnostic[-4:]}")

    def permit(self, prepared):
        self.child.stdin.write(b"P" + bytes.fromhex(prepared["challenge"]))
        self.child.stdin.flush()


@contextmanager
def worker(workspace, exe, source, store, generation, *, drop_receipt=False):
    attempt = AdvanceWorker(workspace, exe, source, store, generation, drop_receipt)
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
            fixture.require(not reader.is_alive(), "An advance reader did not end")
        attempt.child.stdout.close()
        attempt.child.stderr.close()
        workspace.active_workers.discard(attempt.child)


def initialize(workspace, exe, source, store):
    workspace.owned(store)
    fixture.require(not store.exists(), "Scope-init expected a new fixture directory")
    reply, _ = command(workspace, exe, "scope-init", source, store, SCOPE)
    fixture.require(store.is_dir() and reply["scope"] == SCOPE and Path(reply["root"]) == source,
                    "Scope-init did not bind the requested directory")
    workspace.directories[store] = fixture.identity(store, True)
    for path in store.iterdir():
        # This directory did not exist before the sole fixture-owned initializer.
        workspace.owned(path)
        fixture.require(path.is_file() and not path.is_symlink(),
                        "Unexpected entry generated by scope-init")
        workspace.files[path] = fixture.identity(path, False)


def remember_publication(workspace, path, prepared, receipt=None):
    workspace.owned(path)
    fixture.require(direct.file_identity(path, False) == tuple(prepared["file_identity"]),
                    "The published path does not name its exact synchronized stage")
    workspace.files[path] = fixture.identity(path, False)
    if receipt is not None:
        payload = path.read_bytes()
        header = payload[:124]
        root_id = direct.refresh.directory_identity(workspace.source)[1]
        fields = [int.from_bytes(header[start:end], "little", signed=signed)
                  for start, end, signed in ((8, 16, True), (16, 24, True),
                                             (24, 28, False), (68, 76, True))]
        fixture.require(header[:8] == b"RCFIDX05" and header[48:64].hex() == root_id
                        and header[64:68] == (1).to_bytes(4, "little")
                        and any(header[76:92]) and header[92:124] == hashlib.sha256(
                            header[:92] + payload[124:]).digest()
                        and fields == [receipt[key] for key in ("scope", "generation", "rows", "observed_utc_ms")],
                        "The committed managed header disagrees with its exact source or receipt")


def read_active(workspace, exe, store, current, previous):
    result, duration = command(workspace, exe, "active", store, SCOPE)
    left = result["current"]
    right = result["previous"]
    fixture.require(result["scope"] == SCOPE and Path(result["root"]) == workspace.source
                    and (left and left["generation"]) == current
                    and (right and right["generation"]) == previous,
                    f"Unexpected active pair: {result}")
    if current:
        fixture.require(left["observed_utc_ms"] > 0 and left["coverage"] == "complete",
                        "Active generation missed its verified observation")
    if previous:
        fixture.require(right["observed_utc_ms"] > 0 and right["coverage"] == "complete"
                        and result["comparison"] == "complete",
                        "The comparable pair lost identity, time or coverage")
    return result, duration


def publish(workspace, exe, store, expected):
    target = generation_path(store, expected + 1)
    with worker(workspace, exe, workspace.source, store, expected) as attempt:
        prepared = attempt.checkpoint()
        fixture.require(not target.exists(), "Unpublished generation was already visible")
        attempt.permit(prepared)
        result = attempt.finish(timeout=20)
        fixture.require(result["exit"] == 0 and result["result"]["generation"] == expected + 1,
                        f"Expected one successful generation receipt: {result}")
        remember_publication(workspace, target, prepared, result["result"])
    result["stage"] = prepared
    return result


def digest_pair(store, current):
    return [direct.signature(generation_path(store, i)) for i in (current - 1, current)]


def consult_old_reader(reader, sequence):
    query = direct.wire.query({"id": SCOPE, "generation": 1}, sequence, limit=8)
    reader.request(query)
    first, terminal, _, _ = direct.wire.body_pair(reader, time.perf_counter())
    fixture.require(first["rows"] == terminal["rows"] and terminal["generation"] == 1
                    and terminal["query_id"] == sequence and terminal["total"] == 1,
                    "Old mapped reader lost its committed rows")
    return terminal["rows"]


def bootstrap_destination_reused(workspace, exe):
    # Recreate an absent first-generation name with a still-prepared old
    # writer, then prove the stored selection, rather than file existence,
    # fences that writer out after the successor history has advanced.
    store = workspace.root / "bootstrap-race-store"
    initialize(workspace, exe, workspace.source, store)
    initial_path = generation_path(store, 1)
    source = fixture.source_witness(workspace.source)
    with worker(workspace, exe, workspace.source, store, 0) as stale:
        prepared = stale.checkpoint()
        for expected in range(4):
            publish(workspace, exe, store, expected)
        retention, _ = command(workspace, exe, "retain", store, SCOPE, 4)
        head, _ = read_active(workspace, exe, store, 4, 3)
        head_stamp = digest_pair(store, 4)
        fixture.require(retention["removed"] == [1] and not initial_path.exists()
                        and stale.child.poll() is None and stale.stage.exists(),
                        "The retired destination was not actually vacant with its old writer still prepared")
        stale.permit(prepared)
        refused = stale.finish(timeout=20)
        fixture.require(refused["exit"] != 0 and refused["result"] is None
                        and not initial_path.exists() and not stale.stage.exists()
                        and read_active(workspace, exe, store, 4, 3)[0] == head
                        and digest_pair(store, 4) == head_stamp
                        and fixture.source_witness(workspace.source) == source,
                        "A superseded initializer published after its original filename became vacant")
    return {"retention": retention, "stale_writer": refused, "active_pair_preserved": True}


def qualify_stage_slot_collision(workspace, exe):
    # Input is withheld so the test knows the child's PID before the writer
    # claims a stage. Never assume a process has died because a name matches.
    source = workspace.source
    env = native.isolated_environment(workspace.profile)
    prefix, tail = direct.refresh.stream(source, direct.refresh.directory_identity(source), 1, 1)
    results = {}
    for occupied in (1, 7, 8):
        folder = workspace.root / f"stage-slot-{occupied}"
        workspace.mkdir(folder)
        destination = folder / "result.fidx"
        with subprocess.Popen([str(exe), "build", str(destination)], cwd=workspace.profile,
                              env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE, creationflags=subprocess.CREATE_NO_WINDOW) as child:
            workspace.active_workers.add(child)
            try:
                stamps = {}
                for index in range(occupied):
                    suffix = f"-{index}" if index else ""
                    marker = folder / f".reflex-fidx-{child.pid}{suffix}.fidx-partial"
                    workspace.write(marker, f"unrelated occupant {index}".encode())
                    stamps[marker] = direct.signature(marker)
                stdout, stderr = child.communicate(prefix + tail, timeout=20)
            finally:
                if child.poll() is None:
                    child.kill()
                child.wait(timeout=5)
                workspace.active_workers.discard(child)
        if destination.exists():
            workspace.files[destination] = fixture.identity(destination, False)
        success = occupied < 8
        fixture.require((child.returncode == 0) == success and not stdout
                        and (success or b"No free FIDX staging slot" in stderr)
                        and set(folder.iterdir()) == set(stamps) | ({destination} if success else set())
                        and all(direct.signature(path) == old for path, old in stamps.items()),
                        "Stage collision changed an occupant, leaked a stage, or violated the bound")
        if success:
            results[str(occupied)] = direct.refresh.search(
                workspace, exe, env, destination, source, 1, direct.refresh.FIRST, 10)
        else:
            results[str(occupied)] = {"refused": True, "unchanged_occupants": occupied}
    return results


def qualify_ranked_suffix(workspace, exe):
    # Build one bounded synthetic generation. Compare actual preview AND final
    # row identities with independent Python order, including NULLS LAST.
    count = 10_000
    root = workspace.source
    env = native.isolated_environment(workspace.profile)
    snapshot = workspace.root / "ranked-suffix.fidx"
    meta = {"scope": SCOPE, "generation": 1, "root": str(root), "rows": count,
            "directories": [{"relative": "", "key": str(root).upper()}]}
    records = []
    sizes = {}
    extensions = {}
    for number in range(1, count + 1):
        ext = "PNG" if number % 499 == 0 else "TXT"
        name = f"entry-{number:05d}.{ext.lower()}"
        size = None if number % 17 == 0 else number % 53
        sizes[number] = size
        extensions[number] = ext
        records.append([number, 0, name, name.upper(), ext, False, size, None, None, 32, None])
    payload = b"".join(direct.refresh.recovery.line(row) for row in [meta, *records])
    direct.refresh.make_snapshot(workspace, exe, env, snapshot, payload)
    cases = []
    for descending in (False, True):
        for offset, ext in [(count-251, None), (count-199, ".txt"), (count-4, ".txt"),
                            (count-1, None), (count, None), (count+10, None)]:
            query = {"scope": SCOPE, "generation": 1, "kind": "file", "sort": "size",
                     "offset": offset, "limit": 73, "descending": descending}
            if ext is not None:
                query["extension"] = ext
            ranked = [n for n in sizes if ext is None or extensions[n] == "TXT"]
            direction = -1 if descending else 1
            ranked.sort(key=lambda n: (sizes[n] is None, direction * (sizes[n] or 0), direction * n))
            cases.append((query, len(ranked), ranked[offset:offset+73]))
    requests = bytearray()
    for i, (query, _, _) in enumerate(cases, 1):
        body = json.dumps({"query_id": i, "query": query}).encode()
        requests.extend(len(body).to_bytes(4, "little") + body)
    run = direct.refresh.invoke(workspace, exe, env, "serve", snapshot, bytes(requests))
    fixture.require(run.returncode == 0, f"Synthetic ranked session failed: {run.stderr!r}")
    remaining = run.stdout
    for i, (_, total, expected) in enumerate(cases, 1):
        for kind in (b"P", b"F"):
            fixture.require(len(remaining) >= 5 and remaining[:1] == kind, "Ranked frame missing")
            length = int.from_bytes(remaining[1:5], "little")
            fixture.require(0 < length <= len(remaining)-5, "Ranked frame was truncated")
            reply = json.loads(remaining[5:5+length])
            remaining = remaining[5+length:]
            fixture.require(reply["query_id"] == i and reply["generation"] == 1
                            and [row["id"] for row in reply["rows"]] == expected
                            and (kind == b"P" or reply["total"] == total),
                            "Ranked page or exact count differs from independent order")
    fixture.require(not remaining, "Ranked session emitted extra frames")
    return {"rows": count, "queries": len(cases), "frames": len(cases)*2}


def pinned_query(workspace, exe, store, scope, generation, request_generation):
    # This route serves known retained bytes. It does NOT promise the latest
    # pair or validate unrelated siblings. Its wire format remains P/F/E.
    body = json.dumps({"query_id": 41, "query": {"scope": scope, "generation": request_generation,
                                                 "name": "owned.txt", "exact": True}}).encode()
    return subprocess.run([str(exe), "serve-pinned", str(store), str(scope), str(generation)],
                          cwd=workspace.profile, env=native.isolated_environment(workspace.profile),
                          input=len(body).to_bytes(4, "little") + body, capture_output=True,
                          timeout=20, creationflags=subprocess.CREATE_NO_WINDOW)


def qualify_scope_directory_limits(workspace, exe):
    source = workspace.source
    store = workspace.root / "bounded-fidx-store"
    initialize(workspace, exe, source, store)
    original_source = fixture.source_witness(source)
    marker = store / ".fidx-scope.json"
    stage = store / ".reflex-fidx-101.fidx-partial"
    # Model the directory left before the final scope-init rename. This is
    # a filesystem-state fixture, not a timed kill of scope-init.
    workspace.move(marker, stage)
    stamp = direct.signature(stage)
    missing_active = command(workspace, exe, "active", store, SCOPE, success=False)
    missing_retain = command(workspace, exe, "retain", store, SCOPE, 0, success=False)
    command(workspace, exe, "scope-init", source, store, SCOPE, success=False)
    fixture.require(list(store.iterdir()) == [stage] and direct.signature(stage) == stamp,
                    "Managed commands changed an uninitialized directory")
    workspace.move(stage, marker)
    fixture.require(read_active(workspace, exe, store, None, None)[0]["reason"] == "empty_scope",
                    "Committed empty scope did not differ from an uninitialized directory")

    for expected in range(4):
        publish(workspace, exe, store, expected)
    pair, _ = read_active(workspace, exe, store, 4, 3)
    fixture.require(len(list(store.iterdir())) == 5, "Expected four generations and the binding")
    for index in range(5, 64):
        # Stage-looking files are not proof of ownership and count toward
        # the same inspection budget as all other directory entries.
        name = f".reflex-fidx-{200 + index}.fidx-partial" if index % 2 else f"unknown-{index}.bin"
        workspace.write(store / name, f"owned inert fixture entry {index}".encode())
    witness = {entry: direct.signature(entry) for entry in store.iterdir()}
    fixture.require(len(witness) == 64 and read_active(workspace, exe, store, 4, 3)[0] == pair,
                    "An in-budget directory stopped exposing its committed pair")
    overflow = store / "owned-overflow.bin"
    workspace.write(overflow, b"sixty-fifth fixture entry")
    overflow_stamp = direct.signature(overflow)
    over_active = command(workspace, exe, "active", store, SCOPE, success=False)
    over_retain = command(workspace, exe, "retain", store, SCOPE, 4, success=False)
    # Generation 3 is demonstrably NOT the current generation (4). Resolve
    # only its exact bound snapshot and serve both frames without a directory
    # scan, promotion, deletion or a fallback to any other generation.
    cached = pinned_query(workspace, exe, store, SCOPE, 3, 3)
    fixture.require(cached.returncode == 0, f"Pinned read failed: {cached.stderr!r}")
    remaining = cached.stdout
    for kind in (b"P", b"F"):
        fixture.require(len(remaining) >= 5 and remaining[:1] == kind, "Pinned read omitted a frame")
        length = int.from_bytes(remaining[1:5], "little")
        fixture.require(0 < length <= len(remaining)-5, "Truncated pinned read frame")
        reply = json.loads(remaining[5:5+length])
        fixture.require(reply["query_id"] == 41 and reply["scope"] == SCOPE and reply["generation"] == 3
                        and reply["freshness"] == "cached" and len(reply["rows"]) == 1
                        and Path(reply["rows"][0]["path"]) == source / "owned.txt"
                        and (kind == b"P" or reply["total"] == 1), "Pinned query returned wrong rows")
        remaining = remaining[5+length:]
    fixture.require(not remaining, "Pinned query emitted excess data")
    stale = pinned_query(workspace, exe, store, SCOPE, 3, 4)
    fixture.require(stale.returncode == 0 and stale.stdout[:1] == b"E"
                    and b"Snapshot changed" in stale.stdout[5:], "Pinned session changed generation")
    for scope, generation in [(SCOPE+1, 3), (SCOPE, 5)]:
        refused = pinned_query(workspace, exe, store, scope, generation, generation)
        fixture.require(refused.returncode != 0 and not refused.stdout, "Pinned read accepted unknown scope or file")
    fixture.require({entry: direct.signature(entry) for entry in store.iterdir()} ==
                    {**witness, overflow: overflow_stamp}, "Over-budget refusal changed the directory")
    workspace.delete(overflow)
    fixture.require(read_active(workspace, exe, store, 4, 3)[0] == pair,
                    "Removing only the owned fixture entry did not restore the same pair")
    retained, _ = command(workspace, exe, "retain", store, SCOPE, 4)
    witness.pop(generation_path(store, 1))
    fixture.require(retained["removed"] == [1] and not retained["deferred"]
                    and {entry: direct.signature(entry) for entry in store.iterdir()} == witness
                    and read_active(workspace, exe, store, 4, 3)[0] == pair
                    and fixture.source_witness(source) == original_source,
                    "In-budget retention changed something other than the oldest generation")
    return {"missing_active": missing_active, "missing_retain": missing_retain,
            "over_budget_active": over_active, "over_budget_retain": over_retain, "boundary": [64, 65],
            "over_budget_cached_generation": 3, "actual_head_before_overflow": 4}


def qualify(workspace, exe):
    source = workspace.source
    store = workspace.root / "owned-fidx-store"
    file = source / "owned.txt"
    workspace.write(file, b"generation one")
    initialize(workspace, exe, source, store)
    checks = workspace.report["checks"]
    checks["empty"] = read_active(workspace, exe, store, None, None)[0]
    fixture.require(checks["empty"]["reason"] == "empty_scope",
                    "Empty owned scope invented a generation")
    command(workspace, exe, "active", store, SCOPE + 1, success=False)
    initial_source = fixture.source_witness(source)
    checks["first"] = publish(workspace, exe, store, 0)
    fixture.require(fixture.source_witness(source) == initial_source, "Bootstrap changed its source")
    first = generation_path(store, 1)
    first_stamp = direct.signature(first)
    read_active(workspace, exe, store, 1, None)

    workspace.overwrite(file, b"generation two")
    second_source = fixture.source_witness(source)
    with ExitStack() as stack:
        contenders = [stack.enter_context(worker(workspace, exe, source, store, 1)) for _ in range(2)]
        stages = [attempt.checkpoint() for attempt in contenders]
        fixture.require(len({stage["challenge"] for stage in stages}) == 2
                        and len({stage["file_identity"] for stage in stages}) == 2,
                        "Two simultaneous writers did not prepare distinct stages")
        read_active(workspace, exe, store, 1, None)
        for attempt, stage in zip(contenders, stages):
            attempt.permit(stage)
        runs = [attempt.finish(timeout=20) for attempt in contenders]
        won = [i for i, result in enumerate(runs) if result["exit"] == 0]
        fixture.require(len(won) == 1 and runs[1 - won[0]]["result"] is None,
                        "Competing scans did not yield one authority winner")
        winner = won[0]
        second = generation_path(store, 2)
        remember_publication(workspace, second, stages[winner], runs[winner]["result"])
        fixture.require(all(not attempt.stage.exists() for attempt in contenders)
                        and direct.signature(first) == first_stamp
                        and fixture.source_witness(source) == second_source,
                        "A competing commit retained a live stage, clobbered its predecessor or touched its source")
    checks["writer_race"] = {"winner": winner, "runs": runs, "stages": stages}
    last_pair, first_open_ms = read_active(workspace, exe, store, 2, 1)
    restarted, restart_ms = read_active(workspace, exe, store, 2, 1)
    fixture.require(last_pair == restarted, "Independent restart changed active selection")
    pair_stamp = digest_pair(store, 2)

    workspace.overwrite(file, b"generation three")
    third_source = fixture.source_witness(source)
    with worker(workspace, exe, source, store, 2) as attempt:
        prepared = attempt.checkpoint()
        attempt.stop()
        result = attempt.finish(timeout=20)
        fixture.require(result["exit"] != 0 and result["result"] is None and not attempt.stage.exists(),
                        "EOF published or left an owned live stage")
    checks["cancel_before_rename"] = {"stage": prepared, "result": result}
    with worker(workspace, exe, source, store, 2) as attempt:
        prepared = attempt.checkpoint()
        abandoned = attempt.stage
        attempt.child.kill()
        result = attempt.finish(timeout=10)
        fixture.require(result["exit"] != 0 and result["result"] is None
                        and tuple(prepared["file_identity"]) == direct.file_identity(abandoned, False),
                        "An interrupted worker failed to leave the proved scratch stage")
    orphan_stamp = direct.signature(abandoned)
    fixture.require(read_active(workspace, exe, store, 2, 1)[0] == last_pair
                    and digest_pair(store, 2) == pair_stamp
                    and not generation_path(store, 3).exists(),
                    "A pre-rename interruption changed the authoritative pair")
    checks["kill_before_rename"] = {"stage": prepared, "result": result, "pair_preserved": True}

    # Closing the parent's real stdout read handle before the permit ensures
    # no terminal receipt can be consumed even if the native OS rename succeeds.
    with worker(workspace, exe, source, store, 2, drop_receipt=True) as attempt:
        prepared = attempt.checkpoint()
        attempt.permit(prepared)
        result = attempt.finish(timeout=20)
        third = generation_path(store, 3)
        fixture.require(result["result"] is None and third.exists(),
                        "The dropped-receipt fixture did not publish without a readable receipt")
        remember_publication(workspace, third, prepared)
    after_loss, after_loss_ms = read_active(workspace, exe, store, 3, 2)
    checks["publication_without_receipt"] = {"process": result, "reopened": after_loss}
    stale = command(workspace, exe, "advance", source, store, SCOPE, 2, success=False)
    fixture.require(read_active(workspace, exe, store, 3, 2)[0] == after_loss
                    and fixture.source_witness(source) == third_source,
                    "Stale retry reopened a claim or changed the source")
    checks["stale_retry"] = stale

    workspace.overwrite(file, b"generation four")
    final_source = fixture.source_witness(source)
    fourth_run = publish(workspace, exe, store, 3)
    fourth = generation_path(store, 4)
    head, head_open_ms = read_active(workspace, exe, store, 4, 3)
    head_stamp = digest_pair(store, 4)
    checks["published_fourth"] = fourth_run
    checks["stale_retention_refused"] = command(workspace, exe, "retain", store, SCOPE, 3, success=False)
    fixture.require(direct.signature(first) == first_stamp and direct.signature(second) == pair_stamp[1],
                    "Stale retention retired a historical file")
    unknown = store / "unrelated.bin"
    workspace.write(unknown, b"an unknown file the owner did not select for deletion")
    unknown_stamp = direct.signature(unknown)

    with native.SnapshotSession(workspace, exe, first, workspace.profile) as reader:
        rows = consult_old_reader(reader, 1)
        pinned, _ = command(workspace, exe, "retain", store, SCOPE, 4)
        fixture.require(1 in pinned["deferred"] and 1 not in pinned["removed"] and first.exists()
                        and consult_old_reader(reader, 2) == rows
                        and direct.signature(first) == first_stamp,
                        "Retention did not defer the exact still-mapped generation")
    retired, _ = command(workspace, exe, "retain", store, SCOPE, 4)
    fixture.require(1 in retired["removed"] and not first.exists() and second.exists()
                    and read_active(workspace, exe, store, 4, 3)[0] == head
                    and digest_pair(store, 4) == head_stamp
                    and direct.signature(unknown) == unknown_stamp
                    and direct.signature(abandoned) == orphan_stamp,
                    "Retention lost the committed pair or touched an unknown file")

    checks["retention"] = {"pinned": pinned, "after_reader_exit": retired, "pair_preserved": True,
                           "unknown_preserved": True, "abandoned_preserved": True}
    pristine = fourth.read_bytes()
    fixture.require(len(pristine) >= 124, "Expected a committed managed v5 header")
    damaged = bytearray(pristine)
    damaged[-1] ^= 1
    workspace.overwrite(fourth, damaged)
    checks["corrupt_newest_refused"] = command(workspace, exe, "active", store, SCOPE, success=False)
    fixture.require(direct.signature(third) == head_stamp[0] and direct.signature(second) == pair_stamp[1],
                    "Corrupt head rewrote the two known predecessors")
    older = observation.pair(workspace, exe, native.isolated_environment(workspace.profile), third, second)
    fixture.require(older["comparison"] == "complete" and older["current"]["generation"] == 3
                    and older["previous"]["generation"] == 2,
                    "The known-good pair could not reopen after corrupt head rejection")
    checks["older_pair_reopened"] = older
    workspace.overwrite(fourth, pristine)
    fixture.require(read_active(workspace, exe, store, 4, 3)[0] == head
                    and digest_pair(store, 4) == head_stamp
                    and fixture.source_witness(source) == final_source
                    and not list(fixture.nodes(workspace.profile)) and not workspace.db.exists(),
                    "Restoring the owned control did not preserve the checked state")
    standalone = workspace.outside / "standalone-next.fidx"
    next_generation = generation_path(store, 5)
    workspace.write(next_generation, pristine)
    wrong = direct.signature(next_generation)
    checks["mismatched_filename_refused"] = command(workspace, exe, "active", store, SCOPE, success=False)
    fixture.require(direct.signature(next_generation) == wrong,
                    "A valid managed snapshot with the wrong name was modified")
    workspace.delete(next_generation)
    volume, root_id = direct.refresh.directory_identity(source)
    envelope = {"scope": SCOPE, "generation": 5, "root": str(source), "volume": volume,
                "root_binding": {"file_id": root_id, "coverage": "complete"},
                "observed_utc_ms": time.time_ns() // 1_000_000,
                "directories": [{"relative": "", "key": str(source).upper()}], "rows": 1}
    row = [1, 0, "owned.txt", "OWNED.TXT", "TXT", False, file.stat().st_size,
           None, None, 32, direct.file_identity(file, False)[1]]
    payload = (json.dumps(envelope) + "\n" + json.dumps(row) + "\n").encode()
    direct.refresh.make_snapshot(workspace, exe, native.isolated_environment(workspace.profile),
                                 standalone, payload)
    fixture.require(standalone.read_bytes()[:8] == b"RCFIDX04",
                    "Expected the standalone snapshot to have no managed binding")
    workspace.move(standalone, next_generation)
    unbound = direct.signature(next_generation)
    checks["unbound_newest_refused"] = command(workspace, exe, "active", store, SCOPE, success=False)
    checks["unbound_retention_refused"] = command(workspace, exe, "retain", store, SCOPE, 4, success=False)
    fixture.require(direct.signature(next_generation) == unbound and digest_pair(store, 4) == head_stamp,
                    "An unbound canonical-looking file authorized selection or retirement")
    workspace.move(next_generation, standalone)
    fixture.require(read_active(workspace, exe, store, 4, 3)[0] == head
                    and fixture.source_witness(source) == final_source
                    and not list(fixture.nodes(workspace.profile)),
                    "Owned standalone control changed source or managed history")
    # Fill just the eight managed generations. Unknown entries and the dead
    # stage are checked separately and never used as removable generation IDs.
    for expected in range(4, 9):
        publish(workspace, exe, store, expected)
    cap_pair, _ = read_active(workspace, exe, store, 9, 8)
    cap_stamp = digest_pair(store, 9)
    capped = command(workspace, exe, "advance", source, store, SCOPE, 9, success=False)
    fixture.require(not generation_path(store, 10).exists()
                    and read_active(workspace, exe, store, 9, 8)[0] == cap_pair
                    and digest_pair(store, 9) == cap_stamp,
                    "Managed capacity refusal altered the active pair")
    reclaimed, _ = command(workspace, exe, "retain", store, SCOPE, 9)
    fixture.require(reclaimed["removed"] == list(range(2, 7)) and not reclaimed["deferred"]
                    and digest_pair(store, 9) == cap_stamp and generation_path(store, 7).exists()
                    and direct.signature(unknown) == unknown_stamp
                    and direct.signature(abandoned) == orphan_stamp,
                    "Retention at capacity removed the wrong generation or affected unknown data")
    publish(workspace, exe, store, 9)
    final, _ = read_active(workspace, exe, store, 10, 9)
    fixture.require(fixture.source_witness(source) == final_source
                    and not list(fixture.nodes(workspace.profile)),
                    "Owned capacity control changed its source or wrote profile state")
    checks["bounded_capacity"] = {"refusal": capped, "retention": reclaimed, "resumed": final}

    copied = workspace.outside / "copied-store"
    workspace.mkdir(copied)
    clone_names = [".fidx-scope.json", *(generation_path(store, i).name for i in range(7, 11))]
    for name in clone_names:
        workspace.write(copied / name, (store / name).read_bytes())
    clone_stamp = {name: direct.signature(copied / name) for name in clone_names}
    checks["copied_store_identity_refused"] = command(workspace, exe, "active", copied, SCOPE, success=False)
    command(workspace, exe, "retain", copied, SCOPE, 10, success=False)
    refused = pinned_query(workspace, exe, copied, SCOPE, 10, 10)
    fixture.require(refused.returncode != 0 and not refused.stdout, "Pinned read accepted copied scope binding")
    fixture.require({name: direct.signature(copied / name) for name in clone_names} == clone_stamp
                    and read_active(workspace, exe, store, 10, 9)[0] == final,
                    "Copied bindings or files were granted authority over an unrelated directory")
    checks["bootstrap_destination_reused"] = bootstrap_destination_reused(workspace, exe)
    checks["scope_directory_limits"] = qualify_scope_directory_limits(workspace, exe)
    checks["stage_slot_collisions"] = qualify_stage_slot_collision(workspace, exe)
    checks["ranked_suffix"] = qualify_ranked_suffix(workspace, exe)
    checks["source_unchanged"] = True
    checks["open_wall_ms"] = {"pair_first": first_open_ms, "pair_restart": restart_ms,
                              "after_lost_receipt": after_loss_ms, "retained_pair": head_open_ms}
    checks["retained_allocated_bytes"] = sum(size["allocated_bytes"]
                                              for size in native.file_sizes(
                                                  [generation_path(store, i) for i in range(7, 11)]).values())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--sha256", required=True, help="Expected exact FIDX candidate digest")
    args = parser.parse_args()
    candidate = args.candidate.resolve(strict=True)
    digest = args.sha256.lower()
    fixture.require(os.name == "nt" and fixture.sha256(candidate) == digest, "Use the pinned Windows candidate")
    workspace = fixture.Workspace()
    workspace.report.update(schema="reflexcore.file_intelligence.fidx_active_generation.v1",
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
