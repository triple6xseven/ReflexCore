"""Verify an explicit selection on the interactive Windows desktop using owned files."""

import argparse
import json
import os
from pathlib import Path
import runpy
import subprocess
from types import SimpleNamespace


parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("runtime", type=Path)
parser.add_argument("--allow-explorer", action="store_true", required=True,
                    help="Allow the witness to select a generated file on this desktop")
exe = parser.parse_args().runtime.resolve(strict=True)
tasks = Path(__file__).resolve().parent
fixture = SimpleNamespace(**runpy.run_path(str(tasks / "Test-FileIntelligence.py")))
workspace = fixture.Workspace()
workspace.report.update(
    schema="reflexcore.explorer.selection-live.v1",
    binary_sha256=fixture.sha256(exe),
)
workspace.persist()
print(f"Qualification receipt: {workspace.report_path}", flush=True)

try:
    # Explorer's Shell API may initialize this otherwise empty namespace.
    # Record the exact identities before the owned client uses it.
    cache = workspace.profile
    for label in ("Microsoft", "Windows", "Caches"):
        cache /= label
        workspace.mkdir(cache)
    expected = workspace.source / "Explorer witness α.txt"
    decoy = workspace.outside / expected.name
    workspace.write(expected, b"Owned target")
    workspace.write(decoy, b"Same name in another folder")
    scope = fixture.invoke(workspace, exe, "scan", {"root": str(workspace.source)})["result"]
    context = {
        "scope": scope["id"], "generation": scope["generation"], "root": scope["root"],
        "scanned_utc_ms": scope["scanned_utc_ms"],
    }
    found = fixture.invoke(workspace, exe, "agent-search", dict(context, name=expected.name, exact=True))["result"]
    verified = found["verified"]
    fixture.require(len(verified) == 1 and Path(verified[0]["path"]) == expected, "Wrong Agent search result")
    target = dict(context, **{key: verified[0][key] for key in ("id", "path", "file_id", "volume_id")})
    before = {path: fixture.source_witness(path) for path in (workspace.source, workspace.outside)}
    before_index = fixture.sha256(workspace.db)

    def read_shell(mode, hwnd=None):
        env = os.environ | {key: str(workspace.profile) for key in ("LOCALAPPDATA", "TEMP", "TMP")}
        powershell = Path(os.environ["SystemRoot"]) / "System32/WindowsPowerShell/v1.0/powershell.exe"
        invocation = [str(powershell), "-STA", "-NoProfile", "-NonInteractive", "-File",
                      str(tasks / "Read-ExplorerWitness.ps1"), "-Mode", mode,
                      "-Parent", str(expected.parent), "-Target", str(expected)]
        if hwnd:
            invocation += ["-ExpectedHwnd", hwnd]
        result = subprocess.run(invocation, cwd=workspace.profile, env=env, timeout=15, check=True,
                                capture_output=True, encoding="utf-8")
        return json.loads(result.stdout)

    baseline = read_shell("baseline")
    fixture.require(not baseline["witnessed"], "The fixture selection already existed before the request")
    outcome = fixture.invoke(workspace, exe, "agent-reveal", target)["result"]
    shell = read_shell("read")
    workspace.report["checks"].update(
        baseline_selection_absent=True,
        native_confirmation=outcome["confirmation"],
        independent_selection_witness=shell["witnessed"],
    )
    if shell["witnessed"] and shell["hwnd"] not in baseline["handles"]:
        second = fixture.invoke(workspace, exe, "agent-reveal", target)["result"]
        matching = read_shell("read")
        try:
            fixture.require(second["confirmation"] == "already_selected" and matching["witnessed"]
                            and matching["hwnd"] == shell["hwnd"],
                            "An existing verified selection was not recognized")
            workspace.report["checks"]["existing_selection_recognized"] = True
        finally:
            workspace.report["checks"]["owned_window_closed"] = read_shell("close", shell["hwnd"])["closed"]
    else:
        workspace.report["checks"]["owned_window_closed"] = False
    fixture.require(fixture.sha256(workspace.db) == before_index
                    and all(fixture.source_witness(path) == witness for path, witness in before.items()),
                    "Explorer verification changed the index or source")
    workspace.report["checks"]["source_and_index_preserved"] = True
    fixture.require(outcome["confirmation"] == "selected" and shell["witnessed"],
                    "The effect did not have both native and independent selection confirmation")
    workspace.report["status"] = "passed"
except BaseException as error:
    workspace.report.update(status="failed", failure=dict(type=type(error).__name__, message=str(error)))
    raise
finally:
    workspace.persist()
    try:
        fixture.owned_worker_shutdown(workspace)
        workspace.cleanup()
    finally:
        workspace.persist()
