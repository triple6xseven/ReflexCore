"""Interactive Windows acceptance in a disposable installation; requires pywinpty and psutil."""
from pathlib import Path
import argparse
import json
import queue
import re
import shutil
import subprocess
import tempfile
import threading
import time

import psutil
from winpty import PtyProcess

REPO = Path(__file__).resolve().parents[1]
EXE = REPO / "target/release/reflexcore.exe"
ANSI = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]|\x1b\][^\a]*\a")


def run(root, command, prompt, answer, expected):
    started = time.perf_counter()
    process = PtyProcess.spawn([str(EXE), "learning", "admission", command],
                               cwd=str(root), dimensions=(60, 240))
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
    sent = None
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
        if answer is None:
            assert process.wait() != 0, plain
            assert '"state":"admitted"' not in plain and '"state":"rejected"' not in plain, plain
        else:
            assert re.search(expected, plain), plain
            assert process.wait() == 0, plain
        measurement = {
            "command": command,
            "wall_ms": round((time.perf_counter() - started) * 1000, 2),
            "review_prompt_ms": round((sent - started) * 1000, 2),
            "sampled_tree_private_bytes": most_private,
            "sampled_tree_cpu_ms": round(sum(cpu.values()) * 1000, 2),
        }
        if match := re.search(r'"persistence_us":(\d+)', plain):
            measurement["persistence_us"] = int(match[1])
        print(json.dumps(measurement))
        return plain
    finally:
        process.close(force=True)


def cli(root, *args, **kwargs):
    return subprocess.run([str(EXE), "learning", "admission", *args],
                          cwd=root, text=True, capture_output=True, timeout=10, **kwargs)


def state(root):
    return json.loads(cli(root, "inspect", check=True).stdout)


def studio_smoke(root):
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
                    "-FixtureAdmissionSmoke", "-RuntimeRoot", str(root)], timeout=50)
    if result.returncode:
        failure = root / "data/bridge/control-center-error.txt"
        if failure.is_file():
            raise AssertionError(failure.read_text(encoding="utf-8"))
        result.check_returncode()
    print("Studio displayed the persisted admission and both independent trial outcomes.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--studio", action="store_true", help="check the persisted evidence in native WPF")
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

        if options.studio:
            studio_smoke(root)

        reuse = run(root, "reuse", r"Enter (run [a-f0-9]{64} [a-f0-9]{56}) to authorize",
                    lambda m: m[1], r'"outcome":"verified"')
        assert '"skill_id":"artifact.verify_saved_text"' in reuse
        run(root, "revoke", r"Enter (revoke [a-f0-9]{64}) to revoke",
            lambda m: m[1], r'"state":"revoked"')
        assert state(root)["state"] == "revoked"


if __name__ == "__main__":
    main()
