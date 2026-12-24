from pathlib import Path
import shutil
import tempfile
import unittest
from concurrent.futures import ThreadPoolExecutor
import reconcile as r
from experiment import fixture, cli, snapshot

class TestReconcile(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.parent = Path(self.temp.name)
    def case(self, adapter="file", phase="normal"):
        root, manifest, m = fixture(self.parent, adapter, "test")
        p = cli("act", root, manifest, phase)
        self.assertEqual(p.returncode, 0 if phase=="normal" else 73, p.stderr)
        return root, manifest, m
    def test_equal_bytes_independent(self):
        root, _, m = self.case(phase="after_reserve")
        (root/"effect.bin").write_bytes(r.payload(m))
        self.assertTrue(r.bytes_only(root,m))
        self.assertEqual(r.inspect(root,m),"Unknown")
    def test_disappeared_file(self):
        root, _, m = self.case(phase="after_effect")
        (root/"effect.bin").unlink()
        self.assertEqual(r.inspect(root,m),"Unknown")
    def test_same_bytes_replacement(self):
        root, _, m = self.case()
        p=root/"effect.bin"
        p.rename(root/"old.bin")
        p.write_bytes(r.payload(m))
        self.assertTrue(r.bytes_only(root,m))
        self.assertEqual(r.inspect(root,m),"Unknown")
    def test_same_file_rewrite(self):
        root, _, m = self.case()
        (root/"effect.bin").write_bytes(r.payload(m))
        self.assertEqual(r.inspect(root,m),"Unknown")
    def test_wrong_operation(self):
        root, _, m=self.case("atomic")
        m["op"]="other"
        self.assertEqual(r.inspect(root,m),"Unknown")
    def test_wrong_source_version(self):
        root, _, m=self.case("atomic")
        m["version"]="0"*64
        self.assertEqual(r.inspect(root,m),"Unknown")
    def test_wrong_manifest(self):
        root, _, m=self.case("atomic")
        m["namespace"]="other"
        m["op"]="write:other"
        m["sha"]=r.digest(r.payload(m))
        self.assertEqual(r.inspect(root,m),"Unknown")
    def test_invalid_receipt(self):
        root, _, m=self.case("atomic")
        with r.closing(r.connect(root)) as c,c:
            c.execute("UPDATE receipt SET evidence='{}'")
        self.assertEqual(r.inspect(root,m),"Unknown")
    def test_missing_receipt_with_actual_effect(self):
        root, _, m=self.case("atomic")
        with r.closing(r.connect(root)) as c,c:
            c.execute("DELETE FROM receipt")
        self.assertEqual(r.inspect(root,m),"Unknown")
    def test_wrong_reservation(self):
        root, _, m=self.case("atomic")
        with r.closing(r.connect(root)) as c,c:
            c.execute("UPDATE reservation SET binding='{}'")
        self.assertEqual(r.inspect(root,m),"Unknown")
    def test_effect_drift(self):
        root, _, m=self.case("atomic")
        with r.closing(r.connect(root)) as c,c:
            c.execute("UPDATE effect SET value=?", (b"other",))
        self.assertEqual(r.inspect(root,m),"Unknown")
    def test_extra_receipt(self):
        root, _, m=self.case("atomic")
        with r.closing(r.connect(root)) as c,c:
            c.execute("INSERT INTO receipt VALUES ('other','{}','{}')")
        self.assertEqual(r.inspect(root,m),"Unknown")
    def test_database_substitution(self):
        root, _, m=self.case("atomic")
        p=r.db_path(root)
        p.rename(root/"original.db")
        shutil.copyfile(root/"original.db",p)
        self.assertEqual(r.inspect(root,m),"Unknown")
    def test_root_copy(self):
        root, _, m=self.case("atomic")
        other=self.parent/"copy"
        shutil.copytree(root,other)
        self.assertEqual(r.inspect(other,m),"Unknown")
    def test_missing_db(self):
        root, _, m=self.case("atomic")
        r.db_path(root).unlink()
        self.assertEqual(r.inspect(root,m),"Unknown")
        self.assertFalse(r.db_path(root).exists())
    def test_no_implicit_db_create(self):
        root, _, m=self.case("atomic")
        r.db_path(root).unlink()
        with self.assertRaises(r.sqlite3.Error):
            r.connect(root)
        self.assertFalse(r.db_path(root).exists())
    def test_concurrent_inspect(self):
        root, manifest, m=self.case("atomic","after_effect")
        before=snapshot(root)
        with ThreadPoolExecutor(max_workers=4) as ex:
            results=list(ex.map(lambda _:cli("inspect",root,manifest).stdout.strip(),range(8)))
        self.assertEqual(results,["NoCommittedEffect"]*8)
        self.assertEqual(snapshot(root),before)
    def test_atomic_dangling_symlink(self):
        root, _, m=self.case("atomic")
        (root/"effect.bin").symlink_to(root/"missing")
        self.assertEqual(r.inspect(root,m),"Unknown")
    def test_nonregular(self):
        root, _, m=self.case()
        p=root/"effect.bin"
        p.unlink()
        p.symlink_to(root/"state.db")
        self.assertEqual(r.inspect(root,m),"Unknown")
    def test_atomic_effect_before_commit(self):
        root, _, m=self.case("atomic","after_receipt")
        self.assertEqual(r.inspect(root,m),"NoCommittedEffect")
        self.assertFalse(r.bytes_only(root,m))
    def test_file_after_receipt_before_commit(self):
        root, _, m=self.case("file","after_receipt")
        self.assertEqual(r.inspect(root,m),"Unknown")
        self.assertTrue(r.bytes_only(root,m))
    def test_wrong_namespace_cannot_dispatch(self):
        root, manifest, m=self.case("atomic","after_reserve")
        before=snapshot(root)
        m["namespace"]="different"
        m["op"]="write:different"
        m["sha"]=r.digest(r.payload(m))
        manifest.write_text(r.canonical(m))
        self.assertNotEqual(cli("act",root,manifest,"normal").returncode,0)
        self.assertEqual(snapshot(root),before)
    def test_wrong_adapter_cannot_dispatch(self):
        root, manifest, m=fixture(self.parent,"atomic","test")
        before=snapshot(root)
        m["adapter"]="file"
        manifest.write_text(r.canonical(m))
        self.assertNotEqual(cli("act",root,manifest,"normal").returncode,0)
        self.assertEqual(snapshot(root),before)
    def test_invalid_authority(self):
        root, _, m=self.case("atomic")
        with r.closing(r.connect(root)) as c,c:
            c.execute("DELETE FROM authority")
        self.assertEqual(r.inspect(root,m),"Unknown")
    def test_no_replay(self):
        root, manifest, m=self.case("file","after_effect")
        before=snapshot(root)
        self.assertNotEqual(cli("act",root,manifest,"normal").returncode,0)
        self.assertEqual(snapshot(root),before)
if __name__=="__main__":
    unittest.main()
