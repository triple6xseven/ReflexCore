"""Interactive Windows acceptance in a disposable installation; requires pywinpty and psutil."""
from pathlib import Path
import argparse
from contextlib import closing
import json
import os
import queue
import re
import shutil
import sqlite3
import subprocess
import tempfile
import threading
import time

import psutil
from winpty import PtyProcess

REPO = Path(__file__).resolve().parents[1]
EXE = REPO / "target/release/reflexcore.exe"
ANSI = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]|\x1b\][^\a]*\a")


def run(root, command, prompt, answer, expected, env=None, interrupt_running=False,
        arguments=None, expected_exit=0):
    started = time.perf_counter()
    args = arguments
    if args is None:
        args = ["memory", "recover"] if command == "recover" else ["admission", command]
    process = PtyProcess.spawn([str(EXE), "learning", *args],
                               cwd=str(root), env=env, dimensions=(60, 240))
    fragments = queue.Queue()

    def read_output():
        try:
            while True:
                fragments.put(process.read())
        except EOFError:
            fragments.put(None)

    threading.Thread(target=read_output, daemon=True).start()
    root_process = psutil.Process(process.pid)
    most_private = 0
    cpu = {}
    output = ""
    sent = None if prompt else started
    interrupted = False
    deadline = started + 40
    try:
        while time.perf_counter() < deadline:
            try:
                sample = 0
                for child in [root_process, *root_process.children(recursive=True)]:
                    try:
                        sample += child.memory_info().private
                        usage = child.cpu_times()
                        cpu[child.pid] = usage.user + usage.system
                    except (psutil.AccessDenied, psutil.NoSuchProcess):
                        pass
                most_private = max(most_private, sample)
            except psutil.NoSuchProcess:
                pass
            if interrupt_running and sent is not None and not interrupted:
                database = root / "data/private/goal-memory-v1.sqlite3"
                if database.exists():
                    with closing(sqlite3.connect(database.as_uri() + "?mode=ro", uri=True, timeout=.1)) as reader:
                        pending = reader.execute(
                            "SELECT count(*) FROM skill_experience_v1 WHERE execution='running'"
                        ).fetchone()[0]
                    if pending:
                        process.sendintr()
                        interrupted = True
            try:
                fragment = fragments.get(timeout=.015)
            except queue.Empty:
                continue
            if fragment is None:
                break
            output += fragment
            if sent is None and (match := re.search(prompt, ANSI.sub("", output))):
                sent = time.perf_counter()
                if answer is None:
                    process.sendintr()
                else:
                    process.write(answer(match) + "\r")
        else:
            raise AssertionError(f"{command} exceeded its deadline: {output}")
        plain = ANSI.sub("", output).replace("\r", "")
        assert sent is not None, plain
        if interrupt_running:
            assert interrupted and process.wait() != 0, plain
        elif prompt and answer is None:
            assert process.wait() != 0, plain
            assert '"state":"admitted"' not in plain and '"state":"rejected"' not in plain, plain
        else:
            assert re.search(expected, plain), plain
            exit_code = process.wait()
            assert (exit_code == 0) == (expected_exit == 0), plain
        measurement = {
            "command": command,
            "wall_ms": round((time.perf_counter() - started) * 1000, 2),
            "review_prompt_ms": round((sent - started) * 1000, 2),
            "sampled_tree_private_bytes": most_private,
            "sampled_tree_cpu_ms": round(sum(cpu.values()) * 1000, 2),
        }
        if match := re.search(r'"persistence_us":(\d+)', plain):
            measurement["persistence_us"] = int(match[1])
        if match := re.search(r'"experience_write_us":(\d+)', plain):
            measurement["experience_write_us"] = int(match[1])
        print(json.dumps(measurement))
        return plain
    finally:
        process.close(force=True)


def cli(root, *args, **kwargs):
    return subprocess.run([str(EXE), "learning", "admission", *args],
                          cwd=root, text=True, capture_output=True, timeout=10, **kwargs)


def state(root):
    return json.loads(cli(root, "inspect", check=True).stdout)


def experience(root, env=None):
    result = subprocess.run([str(EXE), "learning", "memory"], cwd=root, env=env,
                            capture_output=True, text=True, timeout=10, check=True)
    return json.loads(result.stdout)


def verify_reuse(root, env=None):
    reuse = run(root, "reuse", r"Enter (run [a-f0-9]{64} [a-f0-9]{56}) to authorize",
                lambda m: m[1], r'"outcome":"verified"', env=env)
    assert '"skill_id":"artifact.verify_saved_text"' in reuse
    assert '"experience_recorded":true' in reuse


def compare_storage_environments(root, alternate_root):
    base = experience(root)
    with tempfile.TemporaryDirectory(prefix="ReflexExperience-", dir=alternate_root) as temporary:
        env = dict(os.environ, TEMP=temporary, TMP=temporary)
        before = experience(root, env)
        assert before["scope"]["environment"] != base["scope"]["environment"], before
        assert before["compatible"]["sample_size"] == 0 and before["history_only"] == 1, before
        assert before["recent"][0]["compatibility"] == "different_environment", before
        verify_reuse(root, env)
        after = experience(root, env)
        assert after["compatible"]["verified_matches"] == 1 and after["history_only"] == 1, after
        primary = experience(root)
        assert primary["compatible"]["verified_matches"] == 1 and primary["history_only"] == 1, primary
        print("Windows alternate volume: " + json.dumps({
            "original": base["scope"]["environment"],
            "alternate": after["scope"]["environment"],
            "compatible_matches_in_each_scope": 1,
            "history_only_in_each_scope": 1,
        }))


def studio_smoke(root, flag="-FixtureAdmissionSmoke"):
    for name in ("tools/Ensure-ReflexCore-Tray.ps1", "tools/ReflexCore-Tray.ps1",
                 "tasks/verify-handoff.ps1"):
        target = root / name
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(REPO / name, target)
    exe = root / "target/release/reflexcore.exe"
    exe.parent.mkdir(parents=True)
    shutil.copyfile(EXE, exe)
    (root / "portable.flag").touch()
    result = subprocess.run(["powershell.exe", "-NoProfile", "-STA", "-File",
                    str(REPO / "tools/ReflexCore-ControlCenter.ps1"), "-UiSmoke",
                    flag, "-RuntimeRoot", str(root)], timeout=50)
    if result.returncode:
        failure = root / "data/bridge/control-center-error.txt"
        if failure.is_file():
            raise AssertionError(failure.read_text(encoding="utf-8"))
        result.check_returncode()
    print(f"Studio passed {flag} with the local release executable.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--studio", action="store_true", help="check the persisted evidence in native WPF")
    parser.add_argument("--alternate-temp", type=Path, help="directory on a second local NTFS volume")
    options = parser.parse_args()
    assert EXE.is_file(), "Build the locked release first"
    with tempfile.TemporaryDirectory(prefix="ReflexAdmissionAcceptance-") as folder:
        root = Path(folder)
        (root / "tools").mkdir()
        shutil.copyfile(REPO / "tools/ReflexCore-Fixture.ps1", root / "tools/ReflexCore-Fixture.ps1")

        # This synthetic console supplies explicit decisions only inside this
        # disposable installation. No live operator registry is touched.
        assert state(root)["state"] == "vacant"
        forged = cli(root, "review", input='{"status":"verified","admission_authority":true}\n')
        assert forged.returncode and "interactive operator console" in forged.stderr, forged
        assert state(root)["state"] == "vacant"

        prompt = r"enter approve ([a-f0-9]{64}) within 180 seconds"
        run(root, "review", prompt, None, None)
        assert state(root)["state"] == "vacant"
        run(root, "review", prompt, lambda m: f"reject {m[1]}", r'"state":"rejected"')
        assert state(root)["state"] == "rejected"
        reviewed = run(root, "review", prompt, lambda m: f"approve {m[1]}", r'"state":"admitted"')
        assert all(f'"{phase}"' in reviewed for phase in (
            "discovered", "validated", "qualified", "pending_operator_decision"))
        inspection = state(root)
        assert inspection["state"] == "admitted"
        record = inspection["record"]
        assert record["decision"] == "approved"
        assert record["proposal"]["matching"]["outcome"] == "verified"
        assert record["proposal"]["mismatching"]["outcome"] == "mismatch_rejected"

        assert experience(root)["compatible"]["sample_size"] == 0
        verify_reuse(root)
        saved = experience(root)
        assert saved["compatible"]["sample_size"] == 1 and saved["compatible"]["verified_matches"] == 1, saved
        row = saved["recent"][0]
        assert row["compatibility"] == "compatible" and row["proposal_fingerprint"] == record["proposal_fingerprint"]
        assert re.fullmatch(r"[a-f0-9]{64}", row["executable_sha256"])
        assert experience(root) == saved, "Read-only inspection changed stored results"

        if options.studio:
            studio_smoke(root)
        if options.alternate_temp:
            compare_storage_environments(root, options.alternate_temp)

        run(root, "reuse", r"Enter (run [a-f0-9]{64} [a-f0-9]{56}) to authorize",
            lambda m: m[1], None, interrupt_running=True)
        interrupted = experience(root)
        pending = interrupted["compatible"]
        assert pending["verified_matches"] == 1 and pending["pending"] == 1, pending
        owned_run = interrupted["recent"][0]["run_id"]
        assert re.fullmatch(r"[0-9a-f]{56}", owned_run)
        artifact = Path(tempfile.gettempdir()) / ("ReflexCore-save-" + owned_run)
        if artifact.is_dir():
            (artifact / "saved.txt").unlink(missing_ok=True)
            artifact.rmdir()
        run(root, "recover", None, None, r'"interrupted_recovered":1')
        run(root, "recover", None, None, r'"interrupted_recovered":0')
        recovered = experience(root)["compatible"]
        assert recovered["verified_matches"] == 1 and recovered["interrupted"] == 1, recovered

        run(root, "revoke", r"Enter (revoke [a-f0-9]{64}) to revoke",
            lambda m: m[1], r'"state":"revoked"')
        assert state(root)["state"] == "revoked"
        refused = cli(root, "inspect", check=True)
        assert json.loads(refused.stdout)["state"] == "revoked"
        assert experience(root)["compatible"]["verified_matches"] == 1
        revoked = PtyProcess.spawn([str(EXE), "learning", "admission", "reuse"], cwd=str(root))
        try:
            assert revoked.wait() != 0, "Historical experience restored revoked permission"
        finally:
            revoked.close(force=True)


if __name__ == "__main__":
    main()
