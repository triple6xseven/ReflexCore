import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from qualify import digest, qualify, validate_headers

PATCH = b"--- a/owned.txt\n+++ b/owned.txt\n@@ -1 +1 @@\n-old\n+new\n"
DELETION = b"--- a/foreign.txt\n+++ /dev/null\n@@ -1 +0,0 @@\n-secret\n"

class QualificationTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.repo, self.out, self.handoff = (self.root / p for p in ("repo", "out", "handoff"))
        self.repo.mkdir()
        (self.handoff / "integration-series-876a17c").mkdir(parents=True)
        self.git("init", "-q")
        (self.repo / "owned.txt").write_bytes(b"old\n")
        (self.repo / "foreign.txt").write_bytes(b"secret\n")
        self.git("add", ".")
        self.git("-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                 "commit", "-qm", "base")
        self.write_plan()

    def tearDown(self):
        self.temp.cleanup()

    def git(self, *args):
        return subprocess.check_output(["git", "-C", str(self.repo), *args], text=True)

    def write_plan(self, raw=PATCH, before=b"old\n", after=b"new\n"):
        (self.handoff / "change.patch").write_bytes(raw)
        (self.handoff / "integration-series-876a17c/series.json").write_text(json.dumps({
            "base": "not-current-ref",
            "patches": [{"path":"change.patch","sha256":digest(raw),"paths":["owned.txt"]}],
            "files": {"owned.txt":{"before_sha256":digest(before),"after_sha256":digest(after)}}
        }))

    def test_exact_ref_candidate_preserves_repo(self):
        self.git("checkout", "-qb", "candidate")
        (self.repo / "extra.txt").write_text("new base path")
        self.git("add", ".")
        self.git("-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                 "commit", "-qm", "new base")
        ref = self.git("rev-parse","HEAD").strip()
        result = qualify(self.repo, "HEAD", self.out, self.handoff)
        self.assertEqual(result["source_revision"], ref)
        self.assertEqual(result["changed_paths"], ["owned.txt"])
        self.assertEqual((self.out/"owned.txt").read_bytes(), b"new\n")
        self.assertEqual((self.out/"extra.txt").read_text(), "new base path")
        self.assertEqual((self.repo/"owned.txt").read_bytes(), b"old\n")
        self.assertEqual(self.git("status","--porcelain"), "")

    def test_hidden_deletion_refuses(self):
        with self.assertRaises(ValueError):
            validate_headers(PATCH + DELETION, ["owned.txt"])
        self.write_plan(PATCH + DELETION)
        with self.assertRaises(ValueError):
            qualify(self.repo,"HEAD",self.out,self.handoff)
        self.assertFalse(self.out.exists())

    def test_mismatched_old_header_refuses(self):
        self.write_plan(PATCH.replace(b"--- a/owned.txt",b"--- a/foreign.txt"))
        with self.assertRaises(ValueError):
            qualify(self.repo,"HEAD",self.out,self.handoff)

    def test_extra_path_and_untrusted_path_refuse(self):
        with self.assertRaises(ValueError):
            validate_headers(PATCH, ["../owned.txt"])
        self.write_plan()
        path=self.handoff/"integration-series-876a17c/series.json"
        m=json.loads(path.read_text())
        m["files"]["foreign.txt"]={"before_sha256":digest(b"secret\n"),"after_sha256":digest(b"changed\n")}
        path.write_text(json.dumps(m))
        with self.assertRaises(ValueError):
            qualify(self.repo,"HEAD",self.out,self.handoff)
        self.assertFalse(self.out.exists())

    def test_before_and_after_hash_fail_closed(self):
        self.write_plan(before=b"wrong")
        with self.assertRaises(ValueError):
            qualify(self.repo,"HEAD",self.out,self.handoff)
        self.assertFalse(self.out.exists())
        self.write_plan(after=b"wrong")
        with self.assertRaises(ValueError):
            qualify(self.repo,"HEAD",self.out,self.handoff)
        self.assertFalse(self.out.exists())

    def test_output_inside_repo_refuses(self):
        inside = self.repo / "new-output"
        with self.assertRaises(ValueError):
            qualify(self.repo, "HEAD", inside, self.handoff)
        self.assertFalse(inside.exists())
        self.assertEqual(self.git("status","--porcelain"), "")

    def test_existing_output_not_touched(self):
        self.out.mkdir()
        (self.out/"keep.txt").write_text("keep")
        with self.assertRaises(FileExistsError):
            qualify(self.repo,"HEAD",self.out,self.handoff)
        self.assertEqual((self.out/"keep.txt").read_text(),"keep")

if __name__ == "__main__":
    unittest.main()
