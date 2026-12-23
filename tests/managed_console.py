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
import time

from neural_campaign_status import check_status

MODEL = "fixture:local"
LEASE = "a" * 32


class Provider(http.server.BaseHTTPRequestHandler):
    def reply(self, body):
        raw = json.dumps(body).encode()
        try:
            self.send_response(200)
            self.send_header("Content-Length", str(len(raw)))
            self.end_headers()
            self.wfile.write(raw)
        except (BrokenPipeError, ConnectionResetError):
            if self.path != "/api/ps" or not self.server.lost_reader:
                raise

    def do_GET(self):
        if self.path == "/api/ps":
            self.server.pause("residency")
        self.reply({"models": [{"name": MODEL, "model": MODEL, "expires_at": "2099-01-01T00:00:00Z"}]})

    def do_POST(self):
        packet = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        self.server.requests.append(packet)
        if packet.get("keep_alive") != 0:
            self.server.pause("load")
            if self.server.fail_load:
                self.reply({"done": False, "model": MODEL})
                return
        self.reply({"done": True, "model": MODEL})

    def log_message(self, *args):
        pass


def run(binary):
    repo = Path(__file__).resolve().parents[1]
    with tempfile.TemporaryDirectory() as tmp, http.server.ThreadingHTTPServer(("127.0.0.1", 0), Provider) as server, ExitStack() as cleanup:
        server.requests = []
        server.fail_load = False
        server.lost_reader = False
        barrier = [None]
        entered = threading.Event()
        release = threading.Event()

        def pause(operation):
            if barrier[0] == operation:
                barrier[0] = None
                entered.set()
                if not release.wait(25):
                    raise TimeoutError("fixture barrier was not released")

        def arm(operation):
            entered.clear()
            release.clear()
            barrier[0] = operation

        server.pause = pause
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
        # Watch is invoked explicitly under the barrier's control.
        source = source.replace("[void](Start-Process -FilePath $ps -ArgumentList $args -WorkingDirectory $root -WindowStyle Hidden -PassThru)", "$null=$args")
        script.write_text(source.replace(endpoint, f"http://127.0.0.1:{server.server_port}"), encoding="utf-8-sig")
        # A second installation shares the same user's managed endpoint and ledger.
        alternate = root / "second-installation"
        shutil.copytree(scripts, alternate / "tools")
        alternate_binary = alternate / "target/release/reflexcore.exe"
        alternate_binary.parent.mkdir(parents=True)
        shutil.copyfile(binary, alternate_binary)
        alternate_script = alternate / "tools" / script.name
        # The pipe acknowledgement is independent of the host's default encoding.
        reservation = scripts / "ReflexCore-NeuralReservation.ps1"
        probe = subprocess.run(
            ["powershell.exe", "-NoProfile", "-NonInteractive", "-Command",
             f". '{reservation}'; $stream=[IO.MemoryStream]::new(); "
             "$writer=[IO.StreamWriter]::new($stream,[Text.UTF8Encoding]::new($true)); "
             "$writer.AutoFlush=$true; Confirm-NeuralReservation ([pscustomobject]@{StandardInput=$writer}); "
             "if ([BitConverter]::ToString($stream.ToArray()) -cne 'EF-BB-BF-31') {exit 1}"],
            env=env, capture_output=True, timeout=8,
        )
        assert probe.returncode == 0 and not probe.stderr, probe.stderr
        lease = local / "ReflexCore/runtime/model-lease.json"
        lease.parent.mkdir(parents=True)

        def command(*args, entry=script):
            return ["powershell.exe", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass",
                    "-File", str(entry), *args]

        def invoke(*args, timeout=15, entry=script):
            return subprocess.run(command(*args, entry=entry), env=env, capture_output=True, timeout=timeout)

        def start_load():
            return subprocess.Popen(command("-Action", "Load", "-Model", MODEL), env=env,
                                    stdout=subprocess.PIPE, stderr=subprocess.PIPE)

        def finish(process):
            out, err = process.communicate(timeout=15)
            return process.returncode, out, err

        def await_barrier(process, name):
            deadline = time.monotonic() + 20
            while not entered.wait(0.1):
                if process.poll() is not None:
                    raise AssertionError((name, finish(process)))
                if time.monotonic() >= deadline:
                    raise AssertionError(f"load never reached the {name} barrier")

        def assert_pending(result):
            assert result.returncode == 0, result.stderr
            body = json.loads(result.stdout)
            assert body["cancellation_requested"] and body["cleanup"] == "pending", body

        def create_lease(seconds):
            end = datetime.datetime.now(datetime.timezone.utc) + datetime.timedelta(seconds=seconds)
            lease.write_text(json.dumps({"schema":"reflexcore.model.lease.v1","id":LEASE,"model":MODEL,
                                         "until_utc":end.isoformat()}), encoding="utf-8")

        def current():
            return json.loads(subprocess.check_output(
                [exe, "neural-campaign", "status"], env=env, timeout=8))

        def recover(ticket):
            packet = subprocess.check_output(
                [alternate_binary,"neural-campaign","recover-provider",ticket],env=env,timeout=8)
            return json.loads(packet)["recovered"]

        def interrupted():
            arm("residency")
            server.lost_reader = True
            with start_load() as load:
                try:
                    await_barrier(load, "residency")
                    observed = current()
                    assert observed["active"][1] == "reserved", observed
                    assert observed["provider"]["recovery_ticket"] is None
                    assert not recover("b"*32)
                    assert invoke("-Action","Load","-Model",MODEL,entry=alternate_script).returncode != 0
                    load.kill()
                    load.communicate(timeout=10)
                finally:
                    release.set()
            until = time.monotonic() + 8
            while time.monotonic() < until:
                row = current()
                if row["active"] and row["active"][1] == "unknown":
                    return row
                time.sleep(0.05)
            raise AssertionError(("owner did not record the interruption", row))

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
        create_lease(-86400)
        server.requests.clear()
        arm("residency")
        with start_load() as load:
            try:
                await_barrier(load, "residency")
                invoke("-Action", "Watch", "-LeaseId", LEASE, entry=alternate_script)
                assert [r["keep_alive"] for r in server.requests] == ["15m"], "expired Watch unloaded during residency verification"
                other = invoke("-Action", "Load", "-Model", MODEL, entry=alternate_script)
                assert other.returncode != 0 and len(server.requests) == 1, other.stdout
            finally:
                release.set()
            code, out, err = finish(load)
            assert code == 0 and json.loads(out)["verified_loaded"], (out, err)
        lease_bytes = lease.read_bytes()
        assert invoke("-Action", "Watch", "-LeaseId", LEASE).returncode == 0
        assert lease.read_bytes() == lease_bytes and len(server.requests) == 1

        # Stop records intent and List remains readable while the owner waits for POST.
        arm("load")
        with start_load() as load:
            try:
                await_barrier(load, "load")
                assert_pending(invoke("-Action", "Stop", "-Model", MODEL, timeout=8, entry=alternate_script))
                status = invoke("-Action", "List", timeout=8)
                assert status.returncode == 0 and json.loads(status.stdout)["cancellation_pending"]
                assert server.requests[-1]["keep_alive"] != 0
            finally:
                release.set()
            code, out, err = finish(load)
            assert code != 0 and not out, (out, err)
        assert not lease.exists() and server.requests[-1]["keep_alive"] == 0
        assert not json.loads(invoke("-Action", "List").stdout)["cancellation_pending"]

        result = invoke("-Action", "StopAll")
        assert result.returncode == 0 and json.loads(result.stdout)["tasks_stop_requested"], result.stderr
        assert any(request.get("keep_alive") == 0 for request in server.requests[-2:]), server.requests
        assert (root / "data/bridge/global-stop.signal").is_file()
        assert not (root / "data/bridge/control.txt").exists()

        # A real successful HTTP completion preceded an interrupted residency
        # check. Recover only this attempt. Neither recovery nor status may POST.
        server.requests.clear()
        before = current()["charges"]
        prior = interrupted()
        ticket = prior["provider"]["recovery_ticket"]
        assert ticket and prior["provider"]["client"] == "console"
        assert prior["provider"]["model"] == MODEL and len(server.requests) == 1
        assert not recover("0"*32) and current() == prior
        assert recover(ticket) and not recover(ticket)
        assert current()["active"] is None and current()["charges"] == before
        assert len(server.requests) == 1 and not lease.exists()

        # SQLite may reuse the numeric ID. Neither a stale ticket nor an
        # automatic admission may guess which older request an ID described.
        next_hold = interrupted()
        assert next_hold["provider"]["recovery_ticket"] != ticket
        assert not recover(ticket) and current() == next_hold
        assert len(server.requests) == 2 and not lease.exists()
        with subprocess.Popen(
            [alternate_binary,"neural-campaign","shared-pipe","vision",MODEL],
            env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
        ) as admitted:
            try:
                assert admitted.stdout.readline().strip() == b"reserved"
                assert current()["provider"]["client"] == "vision"
                assert not recover(next_hold["provider"]["recovery_ticket"])
            finally:
                admitted.communicate(b"1",timeout=8)
            assert admitted.returncode == 0
        assert current()["active"] is None and current()["charges"] == before
        assert len(server.requests) == 2 and not lease.exists()
        print("Two installations. Two interrupted readbacks. Two POSTs. Exact and automatic recovery.")

        server.fail_load = True
        arm("load")
        with start_load() as load:
            try:
                await_barrier(load, "load")
                assert_pending(invoke("-Action", "Stop", "-Model", MODEL, timeout=8, entry=alternate_script))
            finally:
                release.set()
            code, out, err = finish(load)
            assert code != 0 and not out and not lease.exists(), (out, err)
        assert server.requests[-1]["keep_alive"] != 0
        status = json.loads(invoke("-Action", "List").stdout)
        assert status["cancellation_pending"] and status["cleanup"] == "unknown"
        assert invoke("-Action", "Load", "-Model", MODEL).returncode != 0
        probe = subprocess.run([exe, "neural-campaign", "status"], env=env,
                               capture_output=True, timeout=8, check=True)
        status = json.loads(probe.stdout)
        assert status["active"][1] == "unknown" and status["provider"]["recovery_ticket"] is None
        assert not recover(ticket) and current()["active"][1] == "unknown"
        assert not recover("a"*32) and current()["active"][1] == "unknown"
    print("Confirmed admission, continuous lease ownership, bounded Stop/List, and unknown shared termination.")


if __name__ == "__main__":
    binary = Path(sys.argv[1]).resolve(strict=True)
    check_status(binary)
    run(binary)
