"""Witness exact FIDX stage recovery in an owned Windows test directory."""

import argparse
from contextlib import contextmanager
import ctypes
from ctypes import wintypes
import json
import os
from pathlib import Path
import runpy
import subprocess
from threading import Thread
import time
from types import SimpleNamespace


fixture = SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name("Test-FileIntelligence.py"))))
CANDIDATE_SHA256 = "abfdb4fc6e278af9204e04cb9673c8c15146285f39ced80e7e75c97ba8240083"
ROWS, PREFIX_ROWS = 4_500, 4_000
READ_ATTRIBUTES, DELETE = 0x80, 0x10000
SHARE_READ, SHARE_ALL = 1, 7
OPEN_EXISTING, OPEN_REPARSE_POINT = 3, 0x00200000
FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT = 0x10, 0x400
FILE_STANDARD_INFO, FILE_ATTRIBUTE_TAG_INFO, FILE_ID_INFO, FILE_DISPOSITION_INFO = 1, 9, 18, 4
INVALID_HANDLE = ctypes.c_void_p(-1).value

kernel = ctypes.WinDLL("kernel32", use_last_error=True)
kernel.CreateFileW.argtypes = [wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD,
                               ctypes.c_void_p, wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE]
kernel.CreateFileW.restype = wintypes.HANDLE
kernel.CloseHandle.argtypes = [wintypes.HANDLE]
kernel.CloseHandle.restype = wintypes.BOOL
for api in (kernel.GetFileInformationByHandleEx, kernel.SetFileInformationByHandle):
    api.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p, wintypes.DWORD]
    api.restype = wintypes.BOOL
kernel.WaitForSingleObject.argtypes = [wintypes.HANDLE, wintypes.DWORD]
kernel.WaitForSingleObject.restype = wintypes.DWORD


class FileId(ctypes.Structure):
    _fields_ = [("volume", ctypes.c_uint64), ("file", ctypes.c_ubyte * 16)]


class StandardInfo(ctypes.Structure):
    _fields_ = [("allocation", ctypes.c_int64), ("length", ctypes.c_int64),
                ("links", wintypes.DWORD), ("deleting", ctypes.c_bool),
                ("directory", ctypes.c_bool)]


def info(handle, kind, value):
    if not kernel.GetFileInformationByHandleEx(handle, kind, ctypes.byref(value), ctypes.sizeof(value)):
        raise ctypes.WinError(ctypes.get_last_error())
    return value


@contextmanager
def file_handle(path, access, share, *, directory=False):
    flags = OPEN_REPARSE_POINT | (0x02000000 if directory else 0)
    handle = kernel.CreateFileW(fixture.long_path(path), access, share, None, OPEN_EXISTING,
                                flags, None)
    if handle == INVALID_HANDLE:
        raise ctypes.WinError(ctypes.get_last_error())
    try:
        yield handle
    finally:
        kernel.CloseHandle(handle)


def stage_identity(handle):
    flags = info(handle, FILE_ATTRIBUTE_TAG_INFO, (wintypes.DWORD * 2)())[0]
    state = info(handle, FILE_STANDARD_INFO, StandardInfo())
    fixture.require(not flags & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)
                    and state.links == 1 and not state.deleting, "Stage is not a single ordinary file")
    identity = info(handle, FILE_ID_INFO, FileId())
    return f"{identity.volume:016x}:{bytes(identity.file).hex()}", state.length


def recover(workspace, path, owner=None, witness=None):
    workspace.verify_root()
    workspace.owned(path)
    if owner is None or witness is None:
        return "unknown owner"
    status = kernel.WaitForSingleObject(int(owner._handle), 0)
    if status == 258:
        return "live owner"
    fixture.require(status == 0 and owner.wait(timeout=1) != 0, "Owner termination not proved")
    with file_handle(path, READ_ATTRIBUTES | DELETE, SHARE_READ) as exact:
        if stage_identity(exact)[0] != stage_identity(witness)[0]:
            return "replacement"
        delete = ctypes.c_bool(True)
        if not kernel.SetFileInformationByHandle(exact, FILE_DISPOSITION_INFO,
                                                 ctypes.byref(delete), ctypes.sizeof(delete)):
            raise ctypes.WinError(ctypes.get_last_error())
    return "marked exact stage"


def line(value):
    return json.dumps(value, separators=(",", ":"), ensure_ascii=False).encode() + b"\n"


def make_input(root):
    header = line({"scope": 19, "generation": 4, "root": str(root), "volume": "fixture",
                   "directories": [{"relative": "", "key": str(root).casefold()}], "rows": ROWS})
    suffix = "X" * 176
    rows = [line([i + 1, 0, f"{i:05d}-record-{suffix}.txt", f"{i:05d}-RECORD-{suffix}.TXT",
                  "TXT", False, i + 123, None, None, 32, None]) for i in range(ROWS)]
    return header + b"".join(rows[:PREFIX_ROWS]), b"".join(rows[PREFIX_ROWS:])


def run(candidate, mode, path, env, payload):
    return subprocess.run([str(candidate), mode, str(path)], cwd=path.parent, env=env,
                          input=payload, capture_output=True, timeout=15,
                          creationflags=subprocess.CREATE_NO_WINDOW)


@contextmanager
def paused_writer(workspace, candidate, destination, env, prefix, *, previous=None,
                  header_size=80, root=None, row_count=ROWS, stage_minimum_bytes=None):
    workspace.owned(destination)
    fixture.require(not destination.exists(), "The owned final path is occupied at launch")
    command = [str(candidate), "build"] if previous is None else [str(candidate), "refresh", str(previous)]
    child = subprocess.Popen([*command, str(destination)], cwd=workspace.root,
                             env=env, stdin=subprocess.PIPE, stdout=subprocess.DEVNULL,
                             stderr=subprocess.PIPE, creationflags=subprocess.CREATE_NO_WINDOW)
    workspace.active_workers.add(child)
    stage = workspace.root / f".reflex-fidx-{child.pid}.fidx-partial"
    workspace.owned(stage)
    feed_error = []

    def feed():
        try:
            child.stdin.write(prefix)
            child.stdin.flush()
        except OSError as error:
            feed_error.append(str(error))

    feeder = Thread(target=feed, daemon=True)
    live_id = None
    local_id = None
    try:
        fixture.require(not stage.exists(), "Stage existed before this child received input")
        feeder.start()
        deadline = time.monotonic() + 10
        arena_offset = header_size + 8 + (4 + 52) * row_count
        arena_written = stage_minimum_bytes
        if arena_written is None:
            arena_written = arena_offset + 4 + len(str(root or workspace.source).encode("utf-8"))
        while True:
            fixture.require(child.poll() is None and not feed_error and time.monotonic() < deadline,
                            "The owned writer did not reach the stage write boundary")
            try:
                with file_handle(stage, READ_ATTRIBUTES, SHARE_ALL) as handle:
                    live_id, length = stage_identity(handle)
                    if length >= arena_written:
                        break
            except FileNotFoundError:
                pass
            time.sleep(.01)
        feeder.join(2)
        fixture.require(not feeder.is_alive() and not feed_error and not destination.exists(),
                        "Writer failed to pause before EOF with its destination absent")
        with file_handle(stage, READ_ATTRIBUTES, SHARE_ALL) as witness:
            fixture.require(stage_identity(witness)[0] == live_id, "Live stage identity changed")
            local_id = fixture.identity(stage, False)
            yield child, stage, witness, live_id, arena_offset
    finally:
        if child.poll() is None:
            child.kill()
            child.wait(timeout=5)
        if feeder.ident is not None:
            feeder.join(5)
        workspace.active_workers.discard(child)
        child.stdin.close()
        child.stderr.close()
        if local_id is not None and stage.exists() and stage not in workspace.files:
            fixture.require(fixture.identity(stage, False) == local_id, "Unproved stage left by writer")
            workspace.files[stage] = local_id


def independently_reopen(candidate, destination, env):
    suffix = "X" * 176
    query = line({"query_id": 25, "query": {"scope": 19, "generation": 4,
                                          "name": f"00000-record-{suffix}.txt", "exact": True}})
    read = run(candidate, "serve", destination, env, len(query).to_bytes(4, "little") + query)
    fixture.require(read.returncode == 0, f"Independent reader did not open: {read.stderr!r}")
    response = read.stdout
    tails = []
    for expected in (b"P", b"F"):
        fixture.require(response[:1] == expected and len(response) >= 5, "Incorrect search frame")
        count = int.from_bytes(response[1:5], "little")
        fixture.require(0 < count <= len(response) - 5, "Truncated search frame")
        tails.append(json.loads(response[5:5 + count]))
        response = response[5 + count:]
    first, final = tails
    fixture.require(not response and final["total"] == 1 and first["rows"] == final["rows"]
                    and first["generation"] == final["generation"] == 4
                    and first["scope"] == final["scope"] == 19 and final["query_id"] == 25
                    and [row["id"] for row in final["rows"]] == [1], "Recovered snapshot readback differs")
    return {"generation": final["generation"], "scope": final["scope"], "total": final["total"]}


def qualify(workspace, candidate):
    env = os.environ | {name: str(workspace.profile) for name in ("LOCALAPPDATA", "TEMP", "TMP")}
    prefix, tail = make_input(workspace.source)
    destination = workspace.root / "recovered.rcidx"
    unknown = workspace.root / ".reflex-fidx-unknown.fidx-partial"
    unknown_bytes = b"unrelated stage marker"
    workspace.write(unknown, unknown_bytes)
    foreign = b"created at the same path by the fixture"
    witness = {}
    with paused_writer(workspace, candidate, destination, env, prefix) as (child, path, handle, exact, offset):
        witness["unknown"] = recover(workspace, unknown)
        witness["live"] = recover(workspace, path, child, handle)
        fixture.require(witness["unknown"] == "unknown owner" and witness["live"] == "live owner"
                        and unknown.read_bytes() == unknown_bytes
                        and stage_identity(handle)[0] == exact, "Unknown or live stage was not preserved")
        child.kill()
        child.wait(timeout=5)
        fixture.require(not destination.exists() and child.returncode != 0, "Interrupted owner published")
        workspace.files[path] = fixture.identity(path, False)
        with path.open("rb") as stream:
            fixture.require(stream.read(8) == bytes(8), "Interrupted stage has a sealed header")
            stream.seek(offset)
            root = str(workspace.source).encode()
            fixture.require(stream.read(4 + len(root)) == len(root).to_bytes(4, "little") + root,
                            "Interrupted stage has no witnessed arena payload")
        displaced = workspace.root / "displaced-stage.bin"
        workspace.move(path, displaced)
        workspace.write(path, foreign)
        witness["replacement"] = recover(workspace, path, child, handle)
        fixture.require(witness["replacement"] == "replacement" and path.read_bytes() == foreign,
                        "A replacement was removed or changed")
        workspace.delete(path)
        workspace.move(displaced, path)
        witness["stage_sha256"] = fixture.sha256(path)
        witness["stage_file_identity"] = exact
        witness["owner_exit"] = child.returncode
        witness["orphan"] = recover(workspace, path, child, handle)
        fixture.require(witness["orphan"] == "marked exact stage", "The witnessed orphan was not recovered")
    fixture.require(not path.exists() and not destination.exists(), "Recovery did not leave the target empty")
    del workspace.files[path]

    collision = b"unrelated destination occupant"
    with paused_writer(workspace, candidate, destination, env, prefix) as (child, stage, _, _, _):
        workspace.write(destination, collision)
        child.stdin.write(tail)
        child.stdin.close()
        child.wait(timeout=15)
        witness["collision_error"] = child.stderr.read().decode("utf-8", errors="replace").strip()
        fixture.require(child.returncode != 0 and destination.read_bytes() == collision,
                        "Late destination collision replaced an existing file")
    fixture.require(not stage.exists(), "Handled collision retained its stage")
    workspace.delete(destination)
    result = run(candidate, "build", destination, env, prefix + tail)
    if destination.exists():
        workspace.files[destination] = fixture.identity(destination, False)
    fixture.require(result.returncode == 0 and destination.exists(), f"Retry failed: {result.stderr!r}")
    witness["reopened"] = independently_reopen(candidate, destination, env)
    witness["snapshot_sha256"] = fixture.sha256(destination)
    fixture.require(unknown.read_bytes() == unknown_bytes, "The unrelated stage changed during recovery")
    return witness


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    candidate = parser.parse_args().candidate.resolve(strict=True)
    fixture.require(fixture.sha256(candidate) == CANDIDATE_SHA256, "Candidate is not exact FIDX v149")
    workspace = fixture.Workspace()
    workspace.report.update(schema="reflexcore.file_intelligence.fidx_stage_recovery.v1",
                            candidate_sha256=CANDIDATE_SHA256, harness_sha256=fixture.sha256(Path(__file__)))
    workspace.persist()
    print(f"Qualification receipt: {workspace.report_path}", flush=True)
    try:
        workspace.report["checks"] = qualify(workspace, candidate)
        workspace.report["status"] = "passed"
    except BaseException as error:
        workspace.report.update(status="failed", failure={"type": type(error).__name__, "message": str(error)})
        raise
    finally:
        workspace.persist()
        try:
            fixture.owned_worker_shutdown(workspace)
            workspace.cleanup()
        except BaseException as error:
            workspace.report["cleanup"] = {"removed": False, "reason": str(error), "retained": str(workspace.root)}
            raise
        finally:
            workspace.persist()


if __name__ == "__main__":
    main()
