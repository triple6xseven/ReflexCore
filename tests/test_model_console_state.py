"""Model Console state boundary on owned files, an empty install and loopback only."""
import http.server
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import threading
import time
import unittest

PS = shutil.which("powershell.exe" if os.name == "nt" else "pwsh")
ROOT = Path(__file__).resolve().parents[1]
MODEL = "fixture:local"
ID = "a" * 32


class Handler(http.server.BaseHTTPRequestHandler):
    def reply(self, body):
        raw = json.dumps(body).encode()
        self.send_response(200)
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    def do_GET(self):
        self.server.calls.append(("GET", self.path))
        case = getattr(self.server, "poll_case", "")
        if case == "redirect":
            self.send_response(302)
            self.send_header("Location", "/not-residency")
            self.end_headers()
            return
        if case == "slow":
            self.send_response(200)
            self.end_headers()
            try:
                for _ in range(10):
                    self.wfile.write(b"x")
                    self.wfile.flush()
                    time.sleep(.4)
            except (BrokenPipeError, ConnectionResetError, ConnectionAbortedError):
                pass
            return
        self.reply({"models": [{"name": MODEL, "model": MODEL}]})

    def do_POST(self):
        packet = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        self.server.calls.append(("POST", self.path, packet))
        self.reply({"done": True, "model": MODEL})

    def log_message(self, *_):
        pass


@unittest.skipUnless(PS, "requires Windows PowerShell or pwsh")
class ModelConsoleState(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.home = self.root / "profile"
        self.runtime = self.home / "ReflexCore/runtime"
        self.runtime.mkdir(parents=True)
        self.lease = self.runtime / "model-lease.json"
        self.stops = self.runtime / "model-stop.json"
        self.signal = self.root / "data/bridge/global-stop.signal"
        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.server.calls = []
        self.addCleanup(self.server.server_close)
        self.worker = threading.Thread(target=self.server.serve_forever, daemon=True)
        self.worker.start()
        self.addCleanup(self.worker.join, 2)
        self.addCleanup(self.server.shutdown)
        tools = self.root / "tools"
        tools.mkdir()
        self.script = tools / "ReflexCore-Models.ps1"
        source = (ROOT / "tools" / self.script.name).read_text(encoding="utf-8-sig")
        endpoint = "http://127.0.0.1:11434"
        self.assertEqual(source.count(endpoint), 1)
        self.script.write_text(source.replace(endpoint, f"http://127.0.0.1:{self.server.server_port}"),
                               encoding="utf-8-sig")
        shutil.copyfile(ROOT / "tools/ReflexCore-NeuralReservation.ps1", tools / "ReflexCore-NeuralReservation.ps1")
        self.env = dict(os.environ, LOCALAPPDATA=str(self.home))

    def cmd(self, action, *rest):
        return subprocess.run([PS, "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass",
                               "-File", str(self.script), "-Action", action, *rest],
                              cwd=self.root, env=self.env, capture_output=True, timeout=15)

    def test_panel_reads_bounded_utf8_and_loopback_with_total_deadline(self):
        # Compile and call the same read path used by the WinForms status timer.
        # The test never opens a form and never points at a public address.
        host = self.root / "probe.ps1"
        probe = r'''
param([string]$Source,[int]$Port,[string]$Mode)
$ErrorActionPreference='Stop'
Add-Type -Path $Source -IgnoreWarnings -WarningAction SilentlyContinue
$type=@([AppDomain]::CurrentDomain.GetAssemblies()|ForEach-Object {$_.GetType('ReflexCore.Control.ModelMetadata')}|Where-Object {$_})[0]
$flags=[Reflection.BindingFlags]'Static,NonPublic'
$read=$type.GetMethod('ReadUtf8',$flags)
if($Mode -eq 'limits'){
  $s=[IO.MemoryStream]::new((New-Object byte[] 32768))
  try {$read.Invoke($null,@($s,[long]-1,[int]64));exit 1}catch{}
  if($s.Position -ne 65){exit 2}
  $s.Position=0
  try {$read.Invoke($null,@($s,[long]32768,[int]64));exit 3}catch{}
  if($s.Position -ne 0){exit 4}
  $bad=[IO.MemoryStream]::new([byte[]]@(255,254))
  try {$read.Invoke($null,@($bad,[long]2,[int]64));exit 5}catch{}
  exit 0
}
try{
 $watch=[Diagnostics.Stopwatch]::StartNew()
 $reply=$type.GetMethod('ReadResidency',$flags).Invoke($null,@($Port))
 if($Mode -ne 'good' -or ($reply|ConvertFrom-Json).models[0].name -ne 'fixture:local'){exit 6}
}catch{
 if($Mode -eq 'good'){throw}
 if($Mode -eq 'slow' -and $watch.Elapsed.TotalSeconds -ge 3.8){exit 7}
}
'''
        host.write_text(probe, encoding="utf-8-sig")
        for mode in ("limits", "good", "redirect", "slow"):
            self.server.poll_case = mode
            result = subprocess.run([PS, "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass",
                                    "-File", str(host), str(ROOT / "tools/ReflexCore-ModelMetadata.cs"),
                                    str(self.server.server_port), mode],
                                    cwd=self.root, env=self.env, capture_output=True, timeout=15)
            self.assertEqual(result.returncode, 0, (mode, result.stderr))
        self.assertEqual(self.server.calls, [("GET", "/api/ps")] * 3)

    def test_missing_and_valid_state(self):
        result = self.cmd("List")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIsNone(json.loads(result.stdout)["lease"])
        lease = {"schema": "reflexcore.model.lease.v1", "id": ID, "model": MODEL,
                 "until_utc": "2027-01-03T11:54:34.120000+02:00"}
        self.lease.write_text(json.dumps(lease), encoding="utf-8-sig")
        result = self.cmd("List")
        self.assertEqual(result.returncode, 0, result.stderr)
        safe = json.loads(result.stdout)["lease"]
        self.assertEqual(safe["model"], MODEL)
        self.assertTrue(safe["until_utc"].startswith("2027-01-03T09:54:34.12"), safe)
        self.assertTrue(safe["until_utc"].endswith("Z"), safe)
        self.assertFalse(any(call[0] == "POST" for call in self.server.calls))
        self.server.calls.clear()
        result = self.cmd("Stop", "-Model", MODEL)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout)["cleanup"], "confirmed")
        self.assertEqual(self.server.calls, [("POST", "/api/generate",
                         {"model": MODEL, "prompt": "", "stream": False, "keep_alive": 0})])
        self.assertFalse(self.lease.exists())
        self.assertFalse(self.stops.exists())

    def test_unreadable_or_bad_lease_does_not_admit_or_replace(self):
        cases = [b"{", b'{"a":"' + b"x"*131072 + b'"}', b'{"a":"\xff"}',
                 json.dumps({"schema": "reflexcore.model.lease.v1", "id": ID, "model": MODEL,
                             "until_utc": "not a timestamp"}).encode()]
        for raw in cases:
            with self.subTest(length=len(raw)):
                self.lease.write_bytes(raw)
                result = self.cmd("Load", "-Model", MODEL)
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(self.lease.read_bytes(), raw)
                self.assertEqual(self.server.calls, [])
        # Watch must not claim normal retirement when ownership was unreadable.
        self.assertNotEqual(self.cmd("Watch", "-LeaseId", ID).returncode, 0)
        self.assertEqual(self.server.calls, [])
        # An implausibly long stored deadline cannot grant a model a new TTL
        # after clock rollback or a damaged record. No network read or renewal.
        raw = json.dumps({"schema":"reflexcore.model.lease.v1", "id":ID, "model":MODEL,
                          "until_utc":"9999-01-01T00:00:00Z"}).encode()
        self.lease.write_bytes(raw)
        self.assertNotEqual(self.cmd("Watch", "-LeaseId", ID).returncode, 0)
        self.assertEqual(self.server.calls, [])
        self.assertEqual(self.lease.read_bytes(), raw)

    def test_corrupt_cancellation_keeps_local_stop_independent(self):
        valid = {"schema":"reflexcore.models.stop.v1", "models":[], "all":False, "unknown":False}
        cases = [b"{", json.dumps(dict(valid, all="false")).encode(),
                 json.dumps(dict(valid, models=[MODEL, MODEL])).encode(), b" " * 65536]
        for raw in cases:
            with self.subTest(length=len(raw)):
                self.stops.write_bytes(raw)
                result = self.cmd("StopAll")
                self.assertNotEqual(result.returncode, 0)
                self.assertRegex(self.signal.read_text(encoding="utf-8-sig"), r"^\d{4}-.*Z$")
                self.assertEqual(self.stops.read_bytes(), raw)
                self.assertEqual(self.server.calls, [])
                self.signal.unlink()


if __name__ == "__main__":
    unittest.main()
