import io
from pathlib import Path
import runpy
import struct
from types import SimpleNamespace
import unittest

m=SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name("Measure-ThumbnailBurst.py"))))

class Tests(unittest.TestCase):
    def test_wire_and_refusal(self):
        wire=m.frame(dict(id="abc"));self.assertEqual(m.decode(io.BytesIO(wire)),dict(id="abc"))
        for bad in (b"",struct.pack("<I",0),struct.pack("<I",m.LIMIT+1),struct.pack("<I",5)+b"{\"a"):
            with self.assertRaises(RuntimeError):m.decode(io.BytesIO(bad))
    def test_summary_balanced_and_no_dropped_pairs(self):
        rows=[]
        for i in range(30):
            order="AB" if i%2==0 else "BA"
            for a in order:
                rows.append(dict(count=4,pair=i,order=order,arm=a,elapsed_ms=8 if a=="A" else 4,wall_including_metrics_ms=9 if a=="A" else 5,measurement_ms=1,cpu_cycles=10 if a=="A" else 7,cpu_ms=0,peak_working_set_bytes=10,peak_commit_bytes=20,read_bytes=12,write_bytes=2,processes=4 if a=="A" else 1))
        s=m.summary(rows)[4]
        self.assertEqual((s["elapsed_ms"]["paired_median"],s["cpu_cycles"]["wins"],s["processes"]["B"]["p50"]),(-4,30,1))
        for bad in (rows[:-1],rows+[rows[0]]):
            with self.assertRaises(RuntimeError):m.summary(bad)
    def test_generated_fixture_and_independent_png_pixel(self):
        repo=Path(__file__).resolve().parents[4]
        cases=m.fixture_cases(repo);self.assertEqual(len(cases),8)
        c=cases[1]
        self.assertEqual(c["pixel"],bytes((100,30,7,127)))
        self.assertEqual(c["source"][:8],b"\x89PNG\r\n\x1a\n")
        self.assertEqual((cases[5]["width"],cases[5]["height"]),(3840,2160))
if __name__=="__main__":unittest.main()
