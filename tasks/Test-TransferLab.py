"""Qualify the real, isolated transfer-lab CLI rather than promote a model."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def run(exe: Path) -> None:
    with tempfile.TemporaryDirectory(prefix="reflex-transfer-lab-") as temporary:
        cwd = Path(temporary)
        profile = cwd / "profile"
        profile.mkdir()
        env = dict(os.environ, LOCALAPPDATA=str(profile))
        def request(*args):
            return subprocess.run([str(exe), "learning", "transfer-lab", *args],
                                  cwd=cwd, env=env, stdin=subprocess.DEVNULL,
                                  capture_output=True, timeout=30, check=False)
        first = request()
        assert first.returncode == 0, first.stderr.decode(errors="replace")
        second = request()
        assert second.returncode == 0 and first.stdout == second.stdout, "nondeterministic report"
        assert request("--persist").returncode != 0, "unexpected persistence path"
        report = json.loads(first.stdout)
        assert report["schema"] == "reflexcore.transfer-lab.v1"
        assert report["scope"] == "synthetic_only" and report["activation"] is False
        assert report["model"]["parameters"] == 160 and report["model"]["weight_bytes"] == 640
        panels = report["panels"]
        assert {k: v["total"] for k,v in panels.items()} == {"source_train":256,"source_test":128,"target_adapt":32,"target_test":128}
        ids = [i for panel in panels.values() for i in panel["case_ids"]]
        assert len(ids) == len(set(ids)) == 544
        for arm in report["arms"].values():
            for panel in ("source_test", "target_test"):
                observed = arm[panel]
                assert observed["case_ids_sha256"] == panels[panel]["case_ids_sha256"]
                assert observed["verified"] + observed["unknown"] + observed["interrupted"] == observed["total"]
        pair = report["comparisons"]["target_transfer_vs_scratch"]
        assert pair["wins"] + pair["losses"] + pair["ties"] == pair["both_verified"]
        assert pair["both_verified"] + pair["a_only_verified"] + pair["b_only_verified"] + pair["neither_verified"] == pair["total"]
        assert list(cwd.iterdir()) == [profile] and not list(profile.iterdir()), "lab changed local state"
        print("PASS: deterministic isolated synthetic transfer report, no activation or persistence;", hashlib.sha256(first.stdout).hexdigest())


if __name__ == "__main__":
    run(Path(sys.argv[1]).resolve(strict=True))
