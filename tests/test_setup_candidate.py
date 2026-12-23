"""Offline behavior of the Setup evidence CLI; inert fixture bytes only."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

TOOL = Path(__file__).resolve().parents[1] / "packaging/setup_candidate.py"


class SetupCandidate(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.receipt = self.root / "qualification.json"
        self.exe = self.root / "ReflexCore-Setup-win-x64.exe"
        self.sums = self.root / "SHA256SUMS.txt"
        self.version = "0.7.1-beta.1-windows.2"
        self.revision = "a" * 40
        self.sha = self.install_fixture(b"not an executable")
        self.ids = ["--revision", self.revision, "--version", self.version,
                    "--setup-run", "30/1", "--runtime-run", "20/2"]
        self.baseline = ["--baseline-version", "0.7.1-beta.1-windows.1",
                         "--baseline-sha256", "d" * 64, "--tested-sha256", self.sha]

    def install_fixture(self, data):
        self.exe.write_bytes(data)
        digest = hashlib.sha256(data).hexdigest()
        self.sums.write_bytes(f"{digest}  {self.exe.name}\r\n".encode())
        return digest

    def cli(self, mode, *args, accept=True):
        p = subprocess.run([sys.executable, "-B", str(TOOL), mode, str(self.root), *args],
                           capture_output=True, text=True, timeout=15)
        self.assertEqual(p.returncode == 0, accept, p.stdout + p.stderr)
        if not accept:
            self.assertIn("Candidate refused:", p.stderr)
        return p.stdout.strip()

    def seal(self):
        self.cli("seal", *self.ids, *self.baseline)

    def test_roundtrip_and_expected_digest(self):
        self.seal()
        self.assertEqual(self.cli("verify", *self.ids, "--expected-sha256", self.sha), self.sha)
        self.cli("verify", *self.ids, "--expected-sha256", "c" * 64, accept=False)

    def test_immutable_receipt_and_tampered_pair(self):
        self.seal()
        prior = self.receipt.read_bytes()
        self.cli("seal", *self.ids, *self.baseline, accept=False)
        self.assertEqual(prior, self.receipt.read_bytes())
        self.install_fixture(b"replacement with matching checksum file")
        self.cli("verify", *self.ids, accept=False)

    def test_swapped_after_qualification(self):
        self.install_fixture(b"different files")
        self.cli("seal", *self.ids, *self.baseline, accept=False)
        self.assertFalse(self.receipt.exists())

    def test_wrong_expected_source_version_or_run(self):
        self.seal()
        for option, value in (("--revision", "b" * 40), ("--version", "0.7.1-beta.1-windows.3"),
                              ("--setup-run", "30/2"), ("--runtime-run", "20/1")):
            with self.subTest(option=option):
                changed = list(self.ids)
                changed[changed.index(option) + 1] = value
                self.cli("verify", *changed, accept=False)

    def test_corrupt_missing_and_extra(self):
        self.seal()
        prior = self.receipt.read_bytes()
        self.receipt.write_bytes(b'{' + prior[1:].replace(b'"schema":', b'"schema":"older","schema":', 1))
        self.cli("verify", *self.ids, accept=False)
        self.receipt.write_bytes(b" " * 4097)
        self.cli("verify", *self.ids, accept=False)
        self.receipt.write_bytes(prior)
        (self.root / "extra").write_bytes(b"")
        self.cli("verify", *self.ids, accept=False)
        (self.root / "extra").unlink()
        self.sums.unlink()
        self.cli("verify", *self.ids, accept=False)

    def test_baseline_and_inventory_are_exact(self):
        self.cli("seal", *self.ids, *self.baseline, "--baseline-version", self.version, accept=False)
        self.sums.write_bytes(self.sums.read_bytes() + b"\n")
        self.cli("seal", *self.ids, *self.baseline, accept=False)
        self.assertFalse(self.receipt.exists())

    def test_extra_receipt_fields_and_invalid_size(self):
        self.seal()
        item = json.loads(self.receipt.read_text())
        self.receipt.write_text(json.dumps({**item, "published": True}))
        self.cli("verify", *self.ids, accept=False)
        item["installer"]["size"] = float(len(self.exe.read_bytes()))
        self.receipt.write_text(json.dumps(item))
        self.cli("verify", *self.ids, accept=False)
