"""Exercise the actual Model Console scripts with an isolated fake Ollama endpoint."""
from contextlib import ExitStack
import datetime
import http.server
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import threading

MODEL = "fixture:local"
LEASE = "a" * 32


class Provider(http.server.BaseHTTPRequestHandler):
    def reply(self, body):
        raw = json.dumps(body).encode()
        self.send_response(200)
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    def do_GET(self):
        self.reply({"models": [{"name": MODEL, "model": MODEL, "expires_at": "2000-01-01T00:00:00Z"}]})

    def do_POST(self):
        packet = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        self.server.requests.append(packet)
        self.reply({"done": True, "model": MODEL})

    def log_message(self, *args):
        pass


def run(binary):
    repo = Path(__file__).resolve().parents[1]
    with tempfile.TemporaryDirectory() as tmp, http.server.ThreadingHTTPServer(("127.0.0.1", 0), Provider) as server, ExitStack() as cleanup:
        server.requests = []
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        cleanup.callback(thread.join, 3)
        cleanup.callback(server.shutdown)
        root = Path(tmp)
        local = root / "local"
        env = dict(os.environ, LOCALAPPDATA=str(local))
        scripts = root / "tools"
        scripts.mkdir()
        exe = root / "target/release/reflexcore.exe"
        exe.parent.mkdir(parents=True)
        shutil.copyfile(binary, exe)
        shutil.copyfile(repo / "tools/ReflexCore-NeuralReservation.ps1", scripts / "ReflexCore-NeuralReservation.ps1")
        script = scripts / "ReflexCore-Models.ps1"
        source = (repo / "tools" / script.name).read_text(encoding="utf-8-sig")
        endpoint = "http://127.0.0.1:11434"
        assert source.count(endpoint) == 1
        script.write_text(source.replace(endpoint, f"http://127.0.0.1:{server.server_port}"), encoding="utf-8-sig")
        lease = local / "ReflexCore/runtime/model-lease.json"
        lease.parent.mkdir(parents=True)

        def invoke(*args):
            return subprocess.run(["powershell.exe", "-NoProfile", "-NonInteractive", "-ExecutionPolicy",
                                   "Bypass", "-File", str(script), *args], env=env, capture_output=True, timeout=35)

        def create_lease(seconds):
            end = datetime.datetime.now(datetime.timezone.utc) + datetime.timedelta(seconds=seconds)
            lease.write_text(json.dumps({"schema":"reflexcore.model.lease.v1","id":LEASE,"model":MODEL,
                                         "until_utc":end.isoformat()}), encoding="utf-8")

        worker = subprocess.Popen([exe,"neural-campaign","shared-pipe","vision",MODEL], env=env,
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        try:
            assert worker.stdout.readline().strip() == b"reserved"
            create_lease(-86400)
            assert invoke("-Action","Watch","-LeaseId",LEASE).returncode != 0
            assert invoke("-Action","Load","-Model",MODEL).returncode != 0
            assert lease.exists() and not server.requests
            assert invoke("-Action","List").returncode == 0
            assert invoke("-Action","Stop","-Model",MODEL).returncode == 0
            assert len(server.requests)==1 and server.requests[-1]["keep_alive"]==0
        finally:
            worker.communicate(b"1",timeout=8)
        assert worker.returncode == 0
        create_lease(-86400)
        result = invoke("-Action","Watch","-LeaseId",LEASE)
        assert result.returncode == 0, result.stderr.decode(errors="replace")
        assert len(server.requests)==2 and not lease.exists()
    print("Blocked overlapping Load and Watch, responsive List and explicit Stop, confirmed admitted expiry.")


if __name__ == "__main__":
    run(Path(sys.argv[1]).resolve(strict=True))
