"""Verify FIDX refresh isolation and cached recovery in an owned Windows fixture."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import subprocess
from types import SimpleNamespace


recovery = SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name("Test-FidxStageRecovery.py"))))
fixture = recovery.fixture
SCOPE = 19
HEADER_V3 = 100
BOUND_DIGEST_OFFSET = 68
FIRST = "00000-verifier.txt"
NEXT = "00000-verifier-updated.txt"


def directory_identity(path):
    with recovery.file_handle(path, recovery.READ_ATTRIBUTES, recovery.SHARE_ALL, directory=True) as handle:
        identity = recovery.info(handle, recovery.FILE_ID_INFO, recovery.FileId())
        return f"{identity.volume:016x}", bytes(identity.file).hex()


def stream(root, identity, generation, rows, *, bound=True, coverage="complete"):
    volume, file_id = identity
    header = dict(scope=SCOPE, generation=generation, root=str(root), volume=volume,
                  directories=[dict(relative="", key=str(root).casefold())], rows=rows)
    if bound:
        header["root_binding"] = dict(file_id=file_id, coverage=coverage)
    first = FIRST if generation == 1 else NEXT
    records = [recovery.line([1, 0, first, first.upper(), "TXT", False,
                              10 if generation == 1 else 12, None, None, 32, None])]
    for i in range(1, rows):
        name = f"{i:05d}-record-{'X' * 176}.txt"
        records.append(recovery.line([i + 1, 0, name, name.upper(), "TXT", False,
                                      i + 123, None, None, 32, None]))
    boundary = min(recovery.PREFIX_ROWS, rows)
    return recovery.line(header) + b"".join(records[:boundary]), b"".join(records[boundary:])


def invoke(workspace, candidate, env, mode, destination, payload, previous=None):
    command = [str(candidate), mode]
    if previous is not None:
        command.append(str(previous))
    result = subprocess.run([*command, str(destination)], cwd=workspace.root, env=env,
                            input=payload, capture_output=True, timeout=20,
                            creationflags=subprocess.CREATE_NO_WINDOW)
    return result


def make_snapshot(workspace, candidate, env, destination, payload, previous=None):
    workspace.owned(destination)
    fixture.require(not destination.exists(), "Snapshot path already exists")
    mode = "build" if previous is None else "refresh"
    result = invoke(workspace, candidate, env, mode, destination, payload, previous)
    if destination.exists():
        workspace.files[destination] = fixture.identity(destination, False)
    fixture.require(result.returncode == 0 and destination.exists(),
                    f"Valid snapshot was refused: {result.stderr!r}")


def refuse_refresh(workspace, candidate, env, previous, destination, payload):
    workspace.owned(destination)
    fixture.require(not destination.exists(), "Refusal destination unexpectedly exists")
    prior = set(workspace.root.iterdir())
    result = invoke(workspace, candidate, env, "refresh", destination, payload, previous)
    if destination.exists():
        workspace.files[destination] = fixture.identity(destination, False)
    fixture.require(result.returncode != 0 and not result.stdout and not destination.exists()
                    and set(workspace.root.iterdir()) == prior,
                    f"Invalid or truncated refresh left visible effects: {result.stderr!r}")
    return result.stderr.decode("utf-8", errors="replace").strip()


def query_bytes(generation, name):
    data = recovery.line(dict(query_id=25, query=dict(scope=SCOPE, generation=generation,
                                                     name=name, exact=True)))
    return len(data).to_bytes(4, "little") + data


def search(workspace, candidate, env, snapshot, root, generation, name, byte_count):
    result = invoke(workspace, candidate, env, "serve", snapshot, query_bytes(generation, name))
    fixture.require(result.returncode == 0, f"Independent reader did not open: {result.stderr!r}")
    rest = result.stdout
    frames = []
    for expected in (b"P", b"F"):
        fixture.require(rest[:1] == expected and len(rest) >= 5, "Incorrect search frame")
        count = int.from_bytes(rest[1:5], "little")
        fixture.require(0 < count <= len(rest) - 5, "Truncated search frame")
        frames.append(json.loads(rest[5:5 + count]))
        rest = rest[5 + count:]
    first, final = frames
    fixture.require(not rest and first["rows"] == final["rows"]
                    and first["generation"] == final["generation"] == generation
                    and first["scope"] == final["scope"] == SCOPE and final["query_id"] == 25
                    and first["freshness"] == final["freshness"] == "cached"
                    and final["total"] == 1, "Cached reader failed the scope, order or generation witness")
    row, = final["rows"]
    fixture.require(row["id"] == 1 and row["name"] == name and row["size_bytes"] == byte_count
                    and Path(row["path"]) == root / name,
                    "The matching cached row does not describe the original scope")
    return dict(generation=final["generation"], scope=final["scope"], row=row["name"],
                size_bytes=row["size_bytes"], total=final["total"])


def move_root(workspace, old, new):
    workspace.owned(old)
    workspace.owned(new)
    old_identity = fixture.identity(old, True)
    fixture.require(old_identity == workspace.directories[old] and not new.exists(),
                    "Owned root move precondition failed")
    children = list(old.iterdir())
    fixture.require(all(path in workspace.files and
                        fixture.identity(path, False) == workspace.files[path] for path in children),
                    "Unverified child in the flat root replacement fixture")
    os.rename(fixture.long_path(old), fixture.long_path(new))
    workspace.directories[new] = workspace.directories.pop(old)
    fixture.require(fixture.identity(new, True) == old_identity, "Moved root identity changed")
    for path in children:
        moved = new / path.name
        workspace.files[moved] = workspace.files.pop(path)
        fixture.require(fixture.identity(moved, False) == workspace.files[moved],
                        "Moved child identity changed")


def pinned_rename_refused(workspace, original, attempted):
    workspace.owned(original)
    workspace.owned(attempted)
    identity = fixture.identity(original, True)
    fixture.require(identity == workspace.directories[original] and not attempted.exists(),
                    "Pin test attempted a rename outside the verified fixture")
    try:
        os.rename(fixture.long_path(original), fixture.long_path(attempted))
    except OSError as error:
        fixture.require(error.winerror in (5, 32, 33) and not attempted.exists()
                        and fixture.identity(original, True) == identity,
                        f"Unexpected pin witness: {error}")
        return error.winerror
    fixture.require(fixture.identity(attempted, True) == identity and not original.exists(),
                    "Unexpected fixture identity after the attempted rename")
    os.rename(fixture.long_path(attempted), fixture.long_path(original))
    fixture.require(False, "Writer allowed an owned source directory to be renamed before publication")


def verify_header(snapshot, identity, coverage):
    with snapshot.open("rb") as stream:
        header = stream.read(HEADER_V3)
        digest = hashlib.sha256(header[:BOUND_DIGEST_OFFSET])
        while chunk := stream.read(1024 * 1024):
            digest.update(chunk)
    fixture.require(header[:8] == b"RCFIDX03" and header[48:64].hex() == identity[1]
                    and int.from_bytes(header[64:68], "little") == coverage
                    and header[BOUND_DIGEST_OFFSET:] == digest.digest(),
                    "Published scope binding or full digest did not match the independent witness")


def corrupt(workspace, candidate, env, snapshot, generation, name):
    original = snapshot.read_bytes()
    paths = {}
    for label, offset in (("binding", 48), ("unrelated_payload", len(original) - 12)):
        changed = bytearray(original)
        changed[offset] ^= 1
        paths[label] = bytes(changed)
    malformed = bytearray(original)
    malformed[64:68] = (3).to_bytes(4, "little")
    malformed[BOUND_DIGEST_OFFSET:HEADER_V3] = hashlib.sha256(
        malformed[:BOUND_DIGEST_OFFSET] + malformed[HEADER_V3:]
    ).digest()
    paths["invalid_coverage_with_valid_digest"] = bytes(malformed)
    diagnostics = {}
    for label, data in paths.items():
        path = workspace.root / f"{label}.rcidx"
        workspace.write(path, data)
        result = invoke(workspace, candidate, env, "serve", path, query_bytes(generation, name))
        fixture.require(result.returncode != 0 and not result.stdout,
                        f"Corrupted {label} emitted a response before validation")
        if label != "invalid_coverage_with_valid_digest":
            fixture.require(b"checksum" in result.stderr.lower(), f"Full digest check missing for {label}")
        diagnostics[label] = result.stderr.decode("utf-8", errors="replace").strip()
    return diagnostics


def qualify(workspace, candidate, legacy):
    env = os.environ | {name: str(workspace.profile) for name in ("LOCALAPPDATA", "TEMP", "TMP")}
    parent = workspace.root / "scope-parent"
    root = parent / "scope"
    retired, replacement = (parent / name for name in ("retired", "replacement"))
    workspace.mkdir(parent)
    workspace.mkdir(root)
    workspace.write(root / FIRST, b"generation")
    workspace.write(root / NEXT, b"generation 2")
    identity = directory_identity(root)
    sources = fixture.source_witness(root)
    old = workspace.root / "generation-1.rcidx"
    new = workspace.root / "generation-2.rcidx"
    previous_v2 = workspace.root / "legacy-v2.rcidx"
    first = b"".join(stream(root, identity, 1, 1))
    second, tail = stream(root, identity, 2, recovery.ROWS, coverage="partial")
    make_snapshot(workspace, candidate, env, old, first)
    verify_header(old, identity, 1)
    old_id = fixture.identity(old, False)
    old_sha = fixture.sha256(old)
    checks = workspace.report["checks"]

    def reopen_old(label):
        fixture.require(fixture.identity(old, False) == old_id and fixture.sha256(old) == old_sha,
                        f"The previous valid generation changed after {label}")
        checks[label] = search(workspace, candidate, env, old, root, 1, FIRST, 10)

    v2_input = b"".join(stream(root, identity, 1, 1, bound=False))
    make_snapshot(workspace, legacy, env, previous_v2, v2_input)
    candidate_v2 = workspace.root / "current-v2.rcidx"
    make_snapshot(workspace, candidate, env, candidate_v2, v2_input)
    with previous_v2.open("rb") as file:
        fixture.require(file.read(8) == b"RCFIDX02", "The legacy control is not a V2 file")
    fixture.require(previous_v2.read_bytes() == candidate_v2.read_bytes(), "V2 output changed across versions")
    checks["legacy_byte_parity"] = fixture.sha256(previous_v2)
    checks["legacy_read"] = search(workspace, candidate, env, previous_v2, root, 1, FIRST, 10)
    checks["legacy_refresh_refused"] = refuse_refresh(workspace, candidate, env, previous_v2, new, second + tail)
    checks["stale_generation_refused"] = refuse_refresh(workspace, candidate, env, old, new, first)
    checks["unbound_update_refused"] = refuse_refresh(workspace, candidate, env, old, new, v2_input)
    fixture.require("no source binding" in checks["legacy_refresh_refused"]
                    and "next generation" in checks["stale_generation_refused"]
                    and "requires a source binding" in checks["unbound_update_refused"],
                    "Refresh did not enforce the previous generation and binding requirements")
    checks["truncated_refresh_refused"] = refuse_refresh(workspace, candidate, env, old, new, second)
    fixture.require("ended early" in checks["truncated_refresh_refused"], "Writer did not reach truncated input")
    reopen_old("after_truncated_refresh")

    move_root(workspace, root, retired)
    checks["unavailable_root_refused"] = refuse_refresh(workspace, candidate, env, old, new, second + tail)
    reopen_old("while_root_unavailable")
    workspace.mkdir(root)
    workspace.write(root / FIRST, b"generation")
    workspace.write(root / NEXT, b"generation 2")
    replacement_id = directory_identity(root)
    fixture.require(replacement_id != identity and fixture.source_witness(root) != sources,
                    "Replacement did not have independently different identities")
    replacement_sources = fixture.source_witness(root)
    checks["replaced_root_refused"] = refuse_refresh(workspace, candidate, env, old, new, second + tail)
    changed = b"".join(stream(root, replacement_id, 2, 1))
    checks["refreshed_binding_refused"] = refuse_refresh(workspace, candidate, env, old, new, changed)
    fixture.require("source directory was replaced" in checks["replaced_root_refused"]
                    and "previous scope, root" in checks["refreshed_binding_refused"],
                    "The live source and previous binding checks did not refuse independently")
    reopen_old("while_root_replaced")
    move_root(workspace, root, replacement)
    move_root(workspace, retired, root)
    fixture.require(directory_identity(root) == identity, "The original root was not restored")

    with recovery.paused_writer(workspace, candidate, new, env, second, previous=old,
                                header_size=HEADER_V3, root=root) as (child, stage, witness, exact, _):
        checks["pinned_root_rename_winerror"] = pinned_rename_refused(workspace, root, parent / "root-moved")
        checks["pinned_ancestor_rename_winerror"] = pinned_rename_refused(
            workspace, parent, workspace.root / "parent-moved")
        child.kill()
        child.wait(timeout=5)
        fixture.require(child.returncode != 0 and not new.exists(), "Interrupted writer published")
        with stage.open("rb") as partial:
            fixture.require(partial.read(8) == bytes(8), "Interrupted stage was sealed")
        checks["killed_writer"] = dict(exit=child.returncode, exact_stage=exact,
                                       recovery=recovery.recover(workspace, stage, child, witness))
        fixture.require(checks["killed_writer"]["recovery"] == "marked exact stage",
                        "The orphan was not recovered through its proven handle")
    fixture.require(not stage.exists() and not new.exists(), "Interrupted refresh retained a visible candidate")
    reopen_old("after_killed_refresh")
    make_snapshot(workspace, candidate, env, new, second + tail, previous=old)
    verify_header(new, identity, 2)
    checks["reopened_new_generation"] = search(workspace, candidate, env, new, root, 2, NEXT, 12)
    reopen_old("after_valid_refresh")
    checks["integrity_refusals"] = corrupt(workspace, candidate, env, new, 2, NEXT)
    fixture.require(fixture.source_witness(root) == sources
                    and fixture.source_witness(replacement) == replacement_sources,
                    "An owned source fixture changed during refresh tests")
    workspace.report.update(old_sha256=old_sha, new_sha256=fixture.sha256(new),
                            original_root_identity=identity, replacement_root_identity=replacement_id)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--sha256", required=True, help="Expected exact candidate digest")
    parser.add_argument("--legacy-v149", type=Path, required=True, help="Exact prior V2 executable")
    args = parser.parse_args()
    candidate = args.candidate.resolve(strict=True)
    legacy = args.legacy_v149.resolve(strict=True)
    digest = args.sha256.lower()
    fixture.require(os.name == "nt" and re.fullmatch(r"[a-f0-9]{64}", digest)
                    and fixture.sha256(candidate) == digest, "Candidate does not match the pinned Windows digest")
    legacy_digest = recovery.CANDIDATE_SHA256
    fixture.require(fixture.sha256(legacy) == legacy_digest, "Reference is not exact FIDX v149")
    workspace = fixture.Workspace()
    workspace.report.update(schema="reflexcore.file_intelligence.fidx_refresh.v1",
                            candidate_sha256=digest, legacy_sha256=legacy_digest,
                            harness_sha256=fixture.sha256(Path(__file__)),
                            helper_sha256=fixture.sha256(Path(__file__).with_name("Test-FidxStageRecovery.py")))
    workspace.persist()
    print(f"Qualification receipt: {workspace.report_path}", flush=True)
    try:
        qualify(workspace, candidate, legacy)
        fixture.require(fixture.sha256(candidate) == digest and fixture.sha256(legacy) == legacy_digest,
                        "A pinned executable changed while qualifying")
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
