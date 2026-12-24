import os
import errno
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import fast_file_adapter as fast
from file_adapter import FileAdapter

PARENT=Path(__file__).resolve().parent
SOURCES=[bytes([i])*64 for i in range(8)]
INITIAL=[bytes([i+8])*64 for i in range(8)]

class Fixture(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory(dir=PARENT)
        self.top=Path(self.temp.name)
    def tearDown(self):
        self.temp.cleanup()
    def adapter(self,kind,name="fixture"):
        root=self.top/name;root.mkdir()
        return root,kind(root,SOURCES.copy(),INITIAL.copy())

    def test_exact_fresh_reads_and_staged_writes(self):
        for kind in (FileAdapter,fast.FastFileAdapter):
            root,w=self.adapter(kind,kind.__name__)
            try:
                self.assertEqual(w.read_source(),SOURCES)
                self.assertEqual(w.read_current(),INITIAL)
                self.assertFalse(w.probe(0))
                w.repair(0,False)
                self.assertTrue(w.probe(0))
                old=(root/"output-01.bin").stat().st_ino
                w.repair(1,True)
                self.assertNotEqual((root/"output-01.bin").stat().st_ino,old)
                self.assertTrue(w.probe(1))
                self.assertFalse((root/".stage-01.tmp").exists())
                # A later same-object tamper must be physically noticed.
                (root/"output-00.bin").write_bytes(b"x"*64)
                self.assertFalse(w.probe(0))
                (root/"output-00.bin").write_bytes(b"x"*65)
                with self.assertRaises(ValueError):w.probe(0)
            finally:w.close()

    def test_all_symlink_components_refused(self):
        for kind in (FileAdapter,fast.FastFileAdapter):
            target=self.top/(kind.__name__+"-target");target.mkdir()
            branch=target/"sub";branch.mkdir()
            alias=self.top/(kind.__name__+"-alias");alias.symlink_to(target,target_is_directory=True)
            for path in (alias, alias/"sub"):
                with self.assertRaises(OSError):kind(path,SOURCES.copy(),INITIAL.copy())

    def test_root_rename_replacement_and_same_identity_via_symlink(self):
        for kind in (FileAdapter,fast.FastFileAdapter):
            root,w=self.adapter(kind,kind.__name__)
            moved=self.top/(kind.__name__+"-moved")
            try:
                root.rename(moved);root.mkdir()
                with self.assertRaisesRegex(ValueError,"workspace path changed"):w.probe(0)
                root.rmdir();root.symlink_to(moved,target_is_directory=True)
                with self.assertRaises(OSError):w.probe(0)
            finally:w.close()

    def test_ancestor_rename_to_symlink_rejected(self):
        for kind in (FileAdapter,fast.FastFileAdapter):
            ancestor=self.top/(kind.__name__+"-parent");ancestor.mkdir()
            root=ancestor/"child";root.mkdir();w=kind(root,SOURCES.copy(),INITIAL.copy())
            moved=self.top/(kind.__name__+"-moved")
            try:
                ancestor.rename(moved);ancestor.symlink_to(moved,target_is_directory=True)
                # Same fd identity is reachable only through new symlink now.
                with self.assertRaises(OSError):w.probe(0)
            finally:w.close()

    def test_leaf_type_and_identity_checks_unchanged(self):
        for kind in (FileAdapter,fast.FastFileAdapter):
            root,w=self.adapter(kind,kind.__name__)
            try:
                old=root/"output-00.bin";new=root/"source-00.bin"
                old.unlink();old.symlink_to(new.name)
                with self.assertRaises(ValueError):w.probe(0)
                old.unlink();os.link(new,old)
                with self.assertRaises(ValueError):w.repair(0,False)
                old.unlink();os.mkfifo(old)
                with self.assertRaises(ValueError):w.probe(0)
            finally:w.close()

    def test_layout_check_unchanged(self):
        for kind in (FileAdapter,fast.FastFileAdapter):
            root,w=self.adapter(kind,kind.__name__)
            try:
                (root/"unexpected").write_bytes(b"x")
                with self.assertRaises(ValueError):w.probe(0)
            finally:w.close()

    def test_descriptor_close_on_exec(self):
        fd=fast.FastFileAdapter._open_root(self.top)
        try:
            self.assertFalse(os.get_inheritable(fd))
            st=os.fstat(fd);self.assertEqual((st.st_dev,st.st_ino),(self.top.stat().st_dev,self.top.stat().st_ino))
        finally:os.close(fd)

    @unittest.skipUnless(fast._syscall is not None,"openat2 unqualified")
    def test_enosys_fallback_only_and_nul_not_truncated(self):
        with patch.object(fast,"_openat2",side_effect=OSError(errno.ENOSYS,"missing")):
            fd=fast.FastFileAdapter._open_root(self.top);os.close(fd)
        for n in (errno.EACCES,errno.EPERM,errno.ELOOP,errno.EINVAL,errno.EAGAIN,errno.ENOENT):
            with patch.object(fast,"_openat2",side_effect=OSError(n,"failure")), patch.object(FileAdapter,"_open_root") as prior:
                with self.assertRaises(OSError):fast.FastFileAdapter._open_root(self.top)
                prior.assert_not_called()
        for kind in (FileAdapter,fast.FastFileAdapter):
            with self.assertRaises(ValueError):kind._open_root(Path(str(self.top)+"\0suffix"))

    @unittest.skipUnless(fast._syscall is not None,"openat2 unqualified")
    def test_full_path_limit_falls_back_to_component_walk(self):
        long=Path("/"+"/".join(["a"*250]*17))
        with patch.object(fast,"_openat2") as call, patch.object(FileAdapter,"_open_root",return_value=42) as prior:
            self.assertEqual(fast.FastFileAdapter._open_root(long),42)
            call.assert_not_called();prior.assert_called_once_with(long)

if __name__=="__main__":unittest.main()
