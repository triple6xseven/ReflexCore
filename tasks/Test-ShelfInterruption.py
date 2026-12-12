"""Interrupt the real Windows Studio Batch Shelf publisher on both sides of replacement."""
import ctypes as c
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
import json
import os
from pathlib import Path
import runpy
import secrets
import subprocess
import sys
from types import SimpleNamespace

batch = SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name("Test-ReflexBatch.py"))))
fixture, require = batch.fixture, batch.require

# Stop the tested child at the existing-file open after Flush(true). No production
# test hook, injected code or sleep racing the rename. Use only a generated file.
@contextmanager
def publication_barrier(path):
    k = c.WinDLL("kernel32", use_last_error=True)
    ptr, dword = c.c_void_p, c.c_uint32

    class Overlapped(c.Structure):
        _fields_ = [("internal", ptr), ("transferred", ptr), ("offset", c.c_uint64), ("event", ptr)]

    k.CreateFileW.argtypes = [c.c_wchar_p, dword, dword, ptr, dword, dword, ptr]
    k.CreateFileW.restype = k.CreateEventW.restype = ptr
    k.DeviceIoControl.argtypes = [ptr, dword, ptr, dword, ptr, dword, ptr, ptr]
    k.CloseHandle.argtypes = [ptr]
    k.WaitForSingleObject.argtypes = [ptr, dword]
    k.GetOverlappedResult.argtypes = [ptr, ptr, ptr, c.c_int]
    k.CancelIoEx.argtypes = [ptr, ptr]
    handle = k.CreateFileW(str(path), 0x80000000, 7, None, 3, 0x40200000, None)
    if handle == ptr(-1).value:
        raise c.WinError(c.get_last_error())
    op, n = Overlapped(), dword()
    pending = False
    try:
        op.event = k.CreateEventW(None, True, False, None)
        require(op.event, "Could not create fixture event")
        # FSCTL_REQUEST_OPLOCK_LEVEL_1, asynchronous break notification.
        pending = (not k.DeviceIoControl(handle, 0x90000, None, 0, None, 0,
                                         c.byref(n), c.byref(op)) and c.get_last_error() == 997)
        require(pending, "No local exclusive oplock on the test manifest")

        def wait():
            require(k.WaitForSingleObject(op.event, 12000) == 0 and
                    k.GetOverlappedResult(handle, c.byref(op), c.byref(n), False),
                    "Worker did not reach the publication barrier")
        yield wait
    finally:
        if pending:
            k.CancelIoEx(handle, c.byref(op))
            k.GetOverlappedResult(handle, c.byref(op), c.byref(n), True)
        k.CloseHandle(handle)
        if op.event:
            k.CloseHandle(op.event)


# Windows PowerShell loads the exact managed implementation. The second barrier
# is after readback and before the caller acknowledges the result. No secrets in argv.
WORKER = r"""
$ErrorActionPreference='Stop'
Add-Type -AssemblyName WindowsBase,PresentationCore,PresentationFramework,System.Xaml,System.Windows.Forms,WindowsFormsIntegration
$asm=[Reflection.Assembly]::LoadFrom($env:TEST_ASSEMBLY)
$type=$asm.GetType('ReflexCore.Studio.StudioWindow+BatchShelf',$true)
$old=$type::Load()
[Console]::WriteLine("ready "+$old.References.Length)
$token=[Console]::ReadLine()
if ($token -eq 'check') {exit 0}
$updated=$old.Save($token)
[Console]::WriteLine("applied "+$updated.References.Length)
[void][Console]::ReadLine()
"""


def worker(w, settings, assembly, mode, token):
    env = os.environ | dict.fromkeys(("LOCALAPPDATA", "APPDATA", "TEMP", "TMP"), str(w.profile))
    env.update(REFLEXCORE_COMPANION_DIRECTORY=str(settings), REFLEXCORE_FILE_INTELLIGENCE_DISABLED="1",
               TEST_ASSEMBLY=str(assembly))
    shell = Path(os.environ["SystemRoot"]) / "System32/WindowsPowerShell/v1.0/powershell.exe"
    with ThreadPoolExecutor(max_workers=1) as pool, subprocess.Popen(
            [str(shell), "-NoProfile", "-NonInteractive", "-STA", "-Command", WORKER],
            cwd=w.profile, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL, creationflags=subprocess.CREATE_NO_WINDOW) as child:
        def line():
            return pool.submit(child.stdout.readline, 96).result(timeout=15).strip()

        def send(value):
            child.stdin.write(value.encode("ascii") + b"\n")
            child.stdin.flush()

        try:
            require(line() == (b"ready 2" if mode == "check2" else b"ready 1"), "Fresh readback mismatch")
            if mode.startswith("check"):
                send("check")
                require(child.wait(timeout=10) == 0, "Restart check failed")
                return
            if mode == "before":
                with publication_barrier(settings / "batch-shelf-v1.json") as wait:
                    send(token)
                    wait()
                    require(child.poll() is None and len(list(settings.glob("*.tmp"))) == 1,
                            "No unique staged object at break")
                    child.kill()
            else:
                send(token)
                require(line() == b"applied 2" and child.poll() is None, "No post-publication barrier")
                child.kill()
            require(child.wait(timeout=10) != 0, "Writer was not interrupted")
        finally:
            if child.poll() is None:
                child.kill()
                child.wait(timeout=10)


def qualify(w, runtime):
    exe = runtime / "target/release/reflexcore.exe"
    assembly = runtime / "ui/bin/Release/net48/ReflexCore.Studio.dll"
    w.report.update(binary_sha256=fixture.sha256(exe), studio_sha256=fixture.sha256(assembly))
    run = secrets.token_hex(32)
    tokens = []
    for stem in ("alpha", "other"):
        path = w.source / (stem + ".webp")
        w.write(path, batch.RGBA)
        args = dict(source=str(path), folder=str(w.outside), compression="balanced")
        before = fixture.source_witness(w.source)
        preview, _ = batch.invoke(w, exe, dict(args, action="preview"))
        result, _ = batch.invoke(w, exe, dict(args, action="convert", run=run, expected=preview["expected"]))
        output = w.outside / (stem + ".png")
        require(result["status"] == "verified" and result["output"] == str(output), "No verified PNG")
        w.files[output] = fixture.identity(output, False)
        require(fixture.source_witness(w.source) == before and
                batch.read_png(output.read_bytes(), 256, 128, 4) == batch.stripes(4), "Source or PNG mismatch")
        tokens.append(result["reference"])
    settings = w.profile / "companion3d"
    w.mkdir(settings)
    expected = [json.dumps(dict(run=run, references=tokens[:i]), separators=(",", ":")).encode()
                for i in [1, 2]]
    path = settings / "batch-shelf-v1.json"
    w.write(path, expected[0])
    previous = w.files[path]
    original = fixture.source_witness(w.source), fixture.source_witness(w.outside)
    try:
        worker(w, settings, assembly, "before", tokens[1])
        require(path.read_bytes() == expected[0] and fixture.identity(path, False) == previous,
                "Prior commit changed before publication")
        stage, = settings.glob("*.tmp")
        require(stage.read_bytes() == expected[1], "Did not interrupt a fully flushed stage")
        w.files[stage] = fixture.identity(stage, False)
        worker(w, settings, assembly, "check1", "")
        w.report["checks"].update(before_rename="previous", ignored_staged_bytes=stage.stat().st_size)
        worker(w, settings, assembly, "after", tokens[1])
        require(path.read_bytes() == expected[1] and fixture.identity(path, False) != previous,
                "Missing replacement after publication")
        worker(w, settings, assembly, "check2", "")
        require(stage.read_bytes() == expected[1], "Unknown stage was consumed or deleted")
        for token in tokens:
            result, _ = batch.invoke(w, exe, dict(run=run, reference=token), inspect=True)
            require(result["status"] == "verified", "Expired or changed output reference")
        require((fixture.source_witness(w.source), fixture.source_witness(w.outside)) == original,
                "Sources or verified outputs changed")
        w.report["checks"].update(after_readback="new", preserved_pngs=2, verified_restarts=2)
    finally:
        # Only the fixture owner knows the exact bytes issued for this run.
        w.verify_root()
        for candidate in [path, *settings.glob("*.tmp")]:
            w.owned(candidate)
            stamp = fixture.identity(candidate, False)
            if candidate.read_bytes() in expected and candidate.stat().st_nlink == 1:
                w.files[candidate] = stamp


if __name__ == "__main__":
    workspace = fixture.Workspace()
    print(f"Owned test root: {workspace.root}\nQualification receipt: {workspace.report_path}", flush=True)
    workspace.report["schema"] = "reflexcore.shelf.interruption.v1"
    try:
        qualify(workspace, Path(sys.argv[1]).resolve(strict=True))
        workspace.report["status"] = "passed"
        print(json.dumps(workspace.report["checks"]))
    except BaseException as error:
        workspace.report.update(status="failed", failure=type(error).__name__)
        raise
    finally:
        workspace.persist()
        try:
            workspace.cleanup()
        finally:
            workspace.persist()
