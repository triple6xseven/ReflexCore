"""Windows fixture for the shared C# transport. No model or screen capture."""
import base64
import contextlib
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import threading


ROOT = Path(__file__).resolve().parents[1]
RUNTIME = ROOT / "target/release/reflexcore.exe"
MODEL = "fixture:local"


class FixtureHandler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def handle(self):
        try:
            super().handle()
        except (BrokenPipeError, ConnectionResetError):
            # The refusal cases intentionally close an active response.
            pass

    def log_message(self, *_):
        pass

    def reply(self, body, status=200):
        self.send_response(status)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        self.server.requests.append(self.path)
        if self.path != "/api/tags":
            self.reply(b"unexpected", 404)
            return
        entry = {"name": MODEL, "digest": "a" * 64, "details": {"format": "gguf"}}
        if self.server.case == "remote":
            entry["remote_model"] = "remote"
        self.reply(json.dumps({"models": [entry]}).encode())

    def do_POST(self):
        self.server.requests.append(self.path)
        packet = self.rfile.read(int(self.headers["Content-Length"]))
        try:
            if self.server.case in ("benchmark", "array-answer"):
                self.server.packets.append(json.loads(packet))
                answer = {"action": "WAIT", "at_bombsite": "unknown"}
                if self.server.case == "array-answer":
                    answer = [answer]
                self.reply(json.dumps({"done": True, "model": MODEL, "eval_duration": 2000000,
                                      "response": json.dumps(answer)}).encode())
            elif self.server.case == "duplicate-done":
                self.reply(b'{"model":"fixture:local","done":false,"done":true,"response":"ok"}')
            elif self.server.case == "duplicate-model":
                self.reply(b'{"model":"foreign","model":"fixture:local","done":true,"response":"ok"}')
            elif self.server.case == "redirect":
                self.send_response(307)
                self.send_header("Location", "/unexpected")
                self.send_header("Content-Length", "0")
                self.end_headers()
            elif self.server.case == "oversize":
                self.send_response(200)
                self.send_header("Transfer-Encoding", "chunked")
                self.end_headers()
                data = b"x" * (32 * 1024)
                for _ in range(5):
                    self.wfile.write(f"{len(data):x}\r\n".encode() + data + b"\r\n")
                self.wfile.write(b"0\r\n\r\n")
            elif self.server.case == "stalled":
                self.send_response(200)
                self.send_header("Content-Length", "128")
                self.end_headers()
                self.wfile.flush()
                self.server.post_seen.set()
                self.server.shutdown_body.wait(15)
            else:
                model = "fixture:wrong" if self.server.case == "wrong-model" else MODEL
                self.reply(json.dumps({"done": True, "model": model, "response": "ok"}).encode())
        except (BrokenPipeError, ConnectionResetError):
            pass


@contextlib.contextmanager
def endpoint(case):
    server = ThreadingHTTPServer(("127.0.0.1", 0), FixtureHandler)
    server.case, server.requests = case, []
    server.post_seen, server.shutdown_body = threading.Event(), threading.Event()
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        yield server
    finally:
        server.shutdown_body.set()
        server.shutdown()
        thread.join(timeout=3)
        server.server_close()


def fixture_client(server, env, timeout_ms=10000, cancel_ms=0, endpoint_host="127.0.0.1", body=None):
    script = r"""
$ErrorActionPreference='Stop'
Add-Type -Path './tools/ReflexCore-SharedProvider.cs' -ReferencedAssemblies System.Core.dll,System.Net.Http.dll,System.Runtime.Serialization.dll,System.Xml.dll,System.Web.Extensions.dll
$stop=[Threading.CancellationTokenSource]::new()
if($env:FIXTURE_CANCEL_MS -ne '0'){$stop.CancelAfter([int]$env:FIXTURE_CANCEL_MS)}
try{
 $result=[ReflexCore.SharedControl.SharedProvider]::Generate((Get-Location).Path,
    'fixture:local',$env:FIXTURE_BODY,[Uri]$env:FIXTURE_ENDPOINT,
    [TimeSpan]::FromMilliseconds([int]$env:FIXTURE_TIMEOUT_MS),$stop.Token)
 if($result.response -cne 'ok'){throw 'Unexpected fixture result'}
 'complete'
}catch{ 'refused:'+ $_.Exception.GetBaseException().Message }
finally{ $stop.Dispose() }
"""
    encoded = base64.b64encode(script.encode("utf-16le")).decode("ascii")
    settings = dict(
        env, FIXTURE_ENDPOINT=f"http://{endpoint_host}:{server.server_port}/api/generate",
        FIXTURE_TIMEOUT_MS=str(timeout_ms), FIXTURE_CANCEL_MS=str(cancel_ms),
        FIXTURE_BODY=body or '{"model":"fixture:local","images":["YQ=="],"stream":false}',
    )
    run = subprocess.run(
        ["powershell.exe", "-NoProfile", "-NonInteractive", "-EncodedCommand", encoded],
        cwd=ROOT, env=settings, capture_output=True, text=True, timeout=20, check=True,
    )
    return run.stdout.strip()


def ledger(env):
    status = subprocess.check_output([RUNTIME, "neural-campaign", "status"], env=env, text=True, timeout=8)
    return json.loads(status)["active"]


def check_case(case):
    with tempfile.TemporaryDirectory(prefix="ReflexSharedProvider-") as directory, endpoint(case) as server:
        env = dict(os.environ, LOCALAPPDATA=directory)
        if case == "contention":
            with subprocess.Popen(
                [RUNTIME, "neural-campaign", "shared-pipe", "console", MODEL], env=env,
                stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            ) as reservation:
                try:
                    assert reservation.stdout.readline().strip() == b"reserved", case
                    result = fixture_client(server, env)
                    assert result.startswith("refused:"), result
                    assert not server.requests, server.requests
                finally:
                    reservation.communicate(b"1", timeout=8)
                assert reservation.returncode == 0
            assert ledger(env) is None
            return
        timeout_ms = 2500 if case == "stalled" else 10000
        cancel_ms = 2500 if case == "cancel" else 0
        if case == "cancel":
            server.case = "stalled"
        host = "localhost" if case == "non-numeric" else "127.0.0.1"
        invalid_body = {
            "foreign-request": '{"model":"foreign","stream":false}',
            "duplicate-request": '{"model":"foreign","model":"fixture:local","stream":false}',
            "streaming-request": '{"model":"fixture:local","stream":true}',
        }.get(case)
        result = fixture_client(server, env, timeout_ms, cancel_ms, host, invalid_body)
        if invalid_body:
            assert result.startswith("refused:"), (case, result)
            assert not server.requests, (case, server.requests)
            assert not (Path(directory) / "ReflexCore/neural-runtime/campaign-v2.sqlite").exists(), case
            return
        if case == "complete":
            assert result == "complete" and ledger(env) is None, (case, result)
            assert server.requests == ["/api/tags", "/api/generate"], server.requests
            return
        assert result.startswith("refused:"), (case, result)
        if case == "non-numeric":
            assert not server.requests
        elif case == "remote":
            assert server.requests == ["/api/tags"]
        else:
            assert server.requests == ["/api/tags", "/api/generate"], (case, server.requests, result)
        if case in {"remote", "non-numeric"}:
            assert ledger(env) is None, case
        else:
            assert ledger(env)[1] == "unknown", (case, ledger(env))
        if case in {"stalled", "cancel"}:
            assert server.post_seen.is_set() and result == "refused:Local Ollama request stopped", (case, result)
        if case == "oversize":
            assert "response size rejected" in result, result


def held_writer_case():
    # Keep a second copy of this fixture's own writer open past finalization.
    # An unconfirmed request must reach the ledger without waiting for EOF.
    script = r"""
$ErrorActionPreference='Stop'
Add-Type -Path './tools/ReflexCore-SharedProvider.cs' -ReferencedAssemblies System.Core.dll,System.Net.Http.dll,System.Runtime.Serialization.dll,System.Xml.dll,System.Web.Extensions.dll
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;
public static class FixturePipe {
    [DllImport("kernel32.dll", SetLastError=true)]
    public static extern bool DuplicateHandle(IntPtr source, SafeFileHandle input,
        IntPtr target, out SafeFileHandle copy, uint access, bool inherit, uint options);
}
'@
$provider=[ReflexCore.SharedControl.SharedProvider]
$flags=[Reflection.BindingFlags]'NonPublic,Static'
$worker=$provider.GetMethod('Reserve',$flags).Invoke($null,@(
    (Get-Location).Path, 'fixture:local', 'shared-control', [Threading.CancellationToken]::None))
$held=$null
try {
    $self=[IntPtr](-1)
    if(![FixturePipe]::DuplicateHandle($self,$worker.StandardInput.BaseStream.SafeFileHandle,
        $self,[ref]$held,0,$false,2)){throw 'Failed to hold fixture writer'}
    $provider.GetMethod('CloseReservation',$flags).Invoke($null,@($worker,$false))
} finally {
    if($held){$held.Dispose()}
    $worker.Dispose()
}
"""
    with tempfile.TemporaryDirectory(prefix="ReflexSharedWriter-") as directory:
        env = dict(os.environ, LOCALAPPDATA=directory)
        encoded = base64.b64encode(script.encode("utf-16le")).decode("ascii")
        test = subprocess.run(
            ["powershell.exe", "-NoProfile", "-NonInteractive", "-EncodedCommand", encoded],
            cwd=ROOT, env=env, capture_output=True, text=True, timeout=16,
        )
        assert test.returncode == 0, test.stderr
        assert ledger(env)[1] == "unknown"


def benchmark_case():
    # Use the actual panel script and its C# transport with only the endpoint
    # replaced. No screenshot, user configuration or external model is read.
    with tempfile.TemporaryDirectory(prefix="ReflexTextTest-") as directory, endpoint("benchmark") as server:
        root = Path(directory)
        tools = root / "tools"
        tools.mkdir()
        script = tools / "Benchmark-ReflexQwen.ps1"
        source = (ROOT / "tools" / script.name).read_text(encoding="utf-8-sig")
        address = "http://127.0.0.1:11434/api/generate"
        assert source.count(address) == 1
        script.write_text(source.replace(address, f"http://127.0.0.1:{server.server_port}/api/generate"),
                          encoding="utf-8-sig")
        shutil.copyfile(ROOT / "tools/ReflexCore-SharedProvider.cs", tools / "ReflexCore-SharedProvider.cs")
        native = root / "target/release/reflexcore.exe"
        native.parent.mkdir(parents=True)
        shutil.copyfile(RUNTIME, native)
        settings = root / "data/settings/ollama-local.json"
        settings.parent.mkdir(parents=True)
        settings.write_text(json.dumps({"schema":"reflexcore.ollama.settings.v1", "model":MODEL}))
        env = dict(os.environ, LOCALAPPDATA=str(root / "local"))
        command = ["powershell.exe","-NoProfile","-NonInteractive","-ExecutionPolicy","Bypass",
                   "-File",str(script),"-Runs","1","-Warmups","1"]
        server.packets = []

        def run():
            probe = subprocess.run(command, env=env, cwd=root, capture_output=True, timeout=25)
            assert probe.stdout.strip(), probe.stderr
            result = json.loads(probe.stdout)
            assert result["transport"] == "managed-local-v1" and result["model"] == MODEL
            return probe.returncode, result

        with subprocess.Popen([native,"neural-campaign","shared-pipe","vision",MODEL],env=env,
                              stdin=subprocess.PIPE,stdout=subprocess.PIPE) as held:
            try:
                assert held.stdout.readline().strip() == b"reserved"
                code, result = run()
                assert code == 2 and result["blocked"] == "admission", result
                assert not server.requests and result["unscored"] == 1
            finally:
                held.communicate(b"1",timeout=8)
        code, result = run()
        assert code == 0 and result["success"] == 1 and not result["blocked"], result
        assert result["warmups"] == 1 and result["unscored"] == 0
        assert result["p95_ms"] and result["eval_p50_ms"] == 2
        assert result["prompt_p50_ms"] is None
        assert server.requests == ["/api/tags","/api/generate"] * 2 and ledger(env) is None
        assert len(server.packets) == 2 and server.packets[0] == server.packets[1]
        assert "images" not in server.packets[0] and server.packets[0]["stream"] is False
        assert server.packets[0]["model"] == MODEL
        history = root / "local/ReflexCore/diagnostics/model-bench/history.jsonl"
        assert server.packets[0]["prompt"] not in history.read_text()
        assert "at_bombsite" not in history.read_text()

        server.case = "array-answer"
        code, result = run()
        assert code == 2 and result["failed"] == 1 and result["p95_ms"] is None, (code, result)
        assert not result["blocked"] and ledger(env) is None

        server.case = "remote"
        server.requests.clear()
        code, result = run()
        assert code == 2 and result["blocked"] == "not-local" and result["success"] == 0
        assert server.requests == ["/api/tags"] and ledger(env) is None

        # Stop after the held response headers. A cancellation is not a
        # terminal provider witness and therefore must keep a shared hold.
        server.case = "stalled"
        server.requests.clear()
        signal = root / "data/bridge/global-stop.signal"
        signal.parent.mkdir(parents=True)
        with subprocess.Popen(command, env=env, cwd=root, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as test:
            try:
                assert server.post_seen.wait(18)
                identity = json.loads(subprocess.check_output([native,"neural-campaign","status"],env=env,timeout=8))
                assert identity["provider"]["client"] == "benchmark"
                signal.write_text("stop")
                out, err = test.communicate(timeout=10)
                assert test.returncode == 2 and json.loads(out)["cancelled"], (out,err)
            finally:
                server.shutdown_body.set()
                if test.poll() is None:
                    test.kill()
                    test.communicate(timeout=8)
        assert ledger(env)[1] == "unknown"
        assert server.requests == ["/api/tags","/api/generate"]


if __name__ == "__main__":
    provider_sha = hashlib.sha256((ROOT / "tools/ReflexCore-SharedProvider.cs").read_bytes()).hexdigest().upper()
    template = (ROOT / "games/strategy/lab/controller.ps1.in").read_text(encoding="utf-8")
    assert template.count(f"Pin $providerPath '{provider_sha}'") == 1, "provider source pin differs"
    wire_fixture = r"""
$ErrorActionPreference='Stop'
Add-Type -Path './tools/ReflexCore-SharedProvider.cs','./tests/shared_provider_envelope.cs' -ReferencedAssemblies System.Core.dll,System.Net.Http.dll,System.Runtime.Serialization.dll,System.Xml.dll,System.Web.Extensions.dll
[SharedProviderEnvelopeFixture]::Run()
"""
    run = subprocess.run(["powershell.exe", "-NoProfile", "-NonInteractive", "-Command", wire_fixture],
                         cwd=ROOT, capture_output=True, text=True, timeout=30, check=True)
    assert run.stdout.strip() == "20", run.stdout
    print("PASS: 20 offline provider envelope fixtures")
    held_writer_case()
    print("PASS: held writer cannot postpone unknown settlement")
    benchmark_case()
    print("PASS: fixed text benchmark under shared admission and Stop")
    for fixture in ("complete", "redirect", "oversize", "stalled", "cancel", "wrong-model", "remote", "non-numeric", "contention",
                    "foreign-request", "duplicate-request", "streaming-request", "duplicate-done", "duplicate-model"):
        check_case(fixture)
        print(f"PASS: {fixture}")
