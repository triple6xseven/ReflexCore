"""Exercise actual Windows Flow ownership with an isolated provider response barrier."""
import http.server
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import threading
import time


def run(binary: Path, expect_independent: bool) -> dict:
    repo = Path(__file__).resolve().parents[1]
    fixture = repo / "tools/ReflexCore-Fixture.ps1"
    flow = json.loads((repo / "examples/smoke_flow.json").read_text(encoding="utf-8-sig"))
    suffix = " isolation"
    expected = flow["steps"][0]["value"] + suffix
    received = threading.Event()
    release = threading.Event()
    requests = []

    class Provider(http.server.BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def respond(self, value):
            data = json.dumps(value, separators=(",", ":")).encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

        def do_GET(self):
            assert self.path == "/api/tags"
            self.respond({"models": [{
                "name": "fixture:local", "digest": "a" * 64, "details": {"format": "gguf"}
            }]})

        def do_POST(self):
            assert self.path == "/api/generate"
            packet = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            assert packet["model"] == "fixture:local"
            requests.append(packet["model"])
            received.set()
            if not release.wait(25):
                self.send_error(504)
                return
            self.respond({
                "model": "fixture:local", "done": True, "done_reason": "stop",
                "response": '{"operation":"assess_existing"}',
                "prompt_eval_count": 10, "eval_count": 4,
            })

    with tempfile.TemporaryDirectory(prefix="ReflexFocusedIsolation-") as scratch:
        work = Path(scratch)
        (work / "tools").mkdir()
        (work / "private-state").mkdir()
        shutil.copyfile(fixture, work / "tools/ReflexCore-Fixture.ps1")
        with http.server.ThreadingHTTPServer(("127.0.0.1", 0), Provider) as server:
            options = {
                "cwd": work, "stdout": subprocess.PIPE, "stderr": subprocess.PIPE,
                "text": True, "creationflags": subprocess.CREATE_NO_WINDOW,
                "env": {
                    **os.environ,
                    "LOCALAPPDATA": str(work / "private-state"),
                    "REFLEXCORE_FOCUSED_TRANSPORT": "native",
                    "REFLEXCORE_NATIVE_OLLAMA_PORT": str(server.server_port),
                },
            }

            def command(*args):
                return subprocess.run([binary, *args], timeout=15, **options)

            def compose(name):
                target = work / f"{name}.txt"
                started = time.perf_counter()
                process = command(
                    "agent", "compose-text", "winforms-background", str(target), suffix,
                    "--create", "--verify", "--consume", "--derive", "--publish",
                )
                return {
                    "exit": process.returncode,
                    "ms": round((time.perf_counter() - started) * 1000, 3),
                    "verified": target.is_file() and target.read_text(encoding="utf-8") == expected,
                    "error": process.stderr.strip()[:160],
                }

            reference = compose("uncontended")
            assert reference["verified"] and reference["exit"] == 0, reference
            worker = threading.Thread(target=server.serve_forever)
            worker.start()
            try:
                with subprocess.Popen(
                    [binary, "cognitive", "focused", "example-inspect", "--model",
                     "fixture:local", "--async-controller", "--refresh"], **options
                ) as inspection:
                    try:
                        assert received.wait(12), "Provider request never reached its barrier"
                        independent = compose("independent")
                        competing = command("cognitive", "route", "matching", "confirm-expected")
                        assert inspection.poll() is None, "Inspection exited before response release"
                    finally:
                        release.set()
                    try:
                        output, error = inspection.communicate(timeout=10)
                    except subprocess.TimeoutExpired:
                        inspection.kill()
                        inspection.communicate()
                        raise
                    assert inspection.returncode == 0, error
            finally:
                server.shutdown()
                worker.join()

        proposal = json.loads(output)
        assert proposal["status"] == "proposed" and proposal["foreground_preserved"]
        assert requests == ["fixture:local"], requests
        assert competing.returncode != 0, competing.stdout
        expected_refusal = "already exists" if expect_independent else "Another flow is active"
        assert expected_refusal in competing.stderr, competing.stderr
        assert independent["verified"] == expect_independent, independent
        assert (independent["exit"] == 0) == expect_independent, independent
        return {"uncontended": reference, "independent": independent,
                "same_window_refused": True, "provider_requests": len(requests)}


if __name__ == "__main__":
    if len(sys.argv) != 3 or sys.argv[2] not in ("baseline", "candidate"):
        raise SystemExit("Usage: focused_flow_isolation.py <reflexcore.exe> baseline|candidate")
    print(json.dumps(run(Path(sys.argv[1]).resolve(strict=True), sys.argv[2] == "candidate")))

