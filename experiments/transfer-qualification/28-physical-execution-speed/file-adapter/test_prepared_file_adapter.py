import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
from file_adapter import FileAdapter
import prepared_file_adapter as prep
import test_fast_file_adapter as inherited

# Repeat inherited ownership/identity/layout/writes with the new candidate.
class Ownership(inherited.Fixture):
    def setUp(self):
        import test_fast_file_adapter as t
        self.patch=patch.object(t.fast,"FastFileAdapter",prep.PreparedLayoutFileAdapter)
        self.patch.start()
        self.addCleanup(self.patch.stop)
        super().setUp()
    # Openat2-specific controls are not inherited into this candidate's claim.
    test_enosys_fallback_only_and_nul_not_truncated=None
    test_full_path_limit_falls_back_to_component_walk=None

class ReadAndNames(unittest.TestCase):
    def test_all_admitted_counts_exact_names_and_complete_layout(self):
        parent=Path(__file__).resolve().parent
        for n in range(8,17):
            with tempfile.TemporaryDirectory(dir=parent) as t:
                w=prep.PreparedLayoutFileAdapter(Path(t),[b'x'*64]*n,[b'y'*64]*n)
                try:
                    self.assertEqual(prep._EXPECTED[n],frozenset(os.listdir(t)))
                    self.assertEqual(w.read_source(),[b'x'*64]*n)
                    self.assertEqual(w.read_current(),[b'y'*64]*n)
                    self.assertFalse(w.probe(n-1));w.repair(n-1,True);self.assertTrue(w.probe(n-1))
                finally:w.close()

    def test_partial_read_short_and_bound_preserves_exact_calls(self):
        parent=Path(__file__).resolve().parent
        original=os.read
        for size in (0,1,7,63,64,65,66):
            counters=[]
            outcomes=[]
            for kind in (FileAdapter,prep.PreparedLayoutFileAdapter):
                with tempfile.TemporaryDirectory(dir=parent) as t:
                    root=Path(t);w=kind(root,[b'x'*64]*8,[b'y'*64]*8)
                    try:
                        (root/"output-00.bin").write_bytes(b'z'*size)
                        sizes=[]
                        def short(fd,n):
                            sizes.append(n);return original(fd,min(n,7))
                        with patch.object(os,"read",short):
                            try:
                                out=w._read("output-00.bin",w._output_ids[0])
                                outcomes.append(("ok",out))
                            except ValueError as ex:outcomes.append(("error",str(ex)))
                        counters.append(sizes)
                    finally:w.close()
            self.assertEqual(counters[0],counters[1]);self.assertEqual(outcomes[0],outcomes[1])
            self.assertEqual(outcomes[0],("ok",b'z'*size) if size<=64 else ("error","record exceeds the fixture byte bound"))

if __name__=="__main__":unittest.main()
