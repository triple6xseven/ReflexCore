"""Portable tests of independent fixture, admission contract and pairing logic."""
import base64
from pathlib import Path
import runpy
import tempfile
from types import SimpleNamespace
import unittest

m=SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name("Measure-ShelfPreview.py"))))

class Tests(unittest.TestCase):
    def test_exact_oracle_and_jpeg_tolerance(self):
        for case in m.fixtures():
            expected=case["expected"]
            r=dict(status="preview",source_width=3840,source_height=2160,width=224,height=126,
                   pbgra=base64.b64encode(expected).decode("ascii"))
            self.assertEqual(m.check_pixels(case,r),expected)
            changed=bytearray(expected); changed[0]=(changed[0]+3)%256
            r["pbgra"]=base64.b64encode(changed).decode("ascii")
            with self.assertRaises(RuntimeError):m.check_pixels(case,r)

    def test_pair_summary_and_unbalanced_rejection(self):
        metric=dict(process_ms=10,cpu_ms=8,peak_working_set_bytes=1000,read_bytes=12,write_bytes=20,peak_commit_bytes=2000)
        rows=[dict(case="a",pair=i,arm=arm,order=order,**metric)
              for i,order in enumerate(("AB","BA")) for arm in order]
        rows[1]["cpu_ms"]=6
        s=m.summary(rows)["a"]
        self.assertEqual(s["pairs"],2)
        self.assertEqual(s["cpu_ms"]["paired_delta_B_minus_A"]["median"],-1)
        with self.assertRaises(RuntimeError):m.summary(rows[:-1])
        with self.assertRaises(RuntimeError):m.summary(rows+[rows[0]])

    def test_admission_has_public_fields_not_digest(self):
        cases=m.fixtures()
        with tempfile.TemporaryDirectory() as root:
            source=Path(root)
            ws=SimpleNamespace(source=source,write=lambda p,d:p.write_bytes(d))
            cid="a"*32
            items=[dict(id=f"{i:032x}",kind="file",path=str(source/c["name"]),bytes=len(c["source"]),
                        observed_utc_ms=1300+i,expires_utc_ms=86401000) for i,c in enumerate(cases,1)]
            replies=[dict(status="ok",revision=0,collections=[]),
                     dict(status="ok",revision=1,collections=[dict(id=cid,name="Synthetic A/B",items=[])]),
                     dict(status="ok",revision=2,collections=[dict(id=cid,name="Synthetic A/B",items=items)])]
            clock=iter((990,1010,1290,1400))
            shelf=SimpleNamespace(invoke=lambda *a:(replies.pop(0),{}),check_collection=lambda c,n:c["id"],
                                  check_id=lambda x:x,batch=SimpleNamespace(windows_utc_ms=lambda:next(clock)))
            owner,state,selection=m.admission(shelf,ws,None,cases)
            self.assertEqual(state["revision"],2)
            self.assertEqual(len(selection),3)
            self.assertTrue(all(k["owner"]==owner for k,_ in selection.values()))
            self.assertEqual({row["expires_utc_ms"] for _,row in selection.values()},{86401000})
            # The prior fixture's exact but wrong per-item full-day
            # assumption must now fail, as must too-early expiry or stale
            # observation. Keep identity/source-digest and type validation.
            case=cases[0]
            p=source/case["name"]
            item=items[0]
            for bad in (dict(item,expires_utc_ms=item["observed_utc_ms"]+m.DAY_MS),
                        dict(item,expires_utc_ms=989+m.DAY_MS),
                        dict(item,observed_utc_ms=1289),
                        dict(item,expires_utc_ms=float(item["expires_utc_ms"])),
                        dict(item,bytes=item["bytes"]+1),
                        dict(item,kind="batch_png")):
                with self.assertRaises(RuntimeError):
                    m.validate_admitted_item(bad,case,p,(990,1010),(1290,1400))
            p.write_bytes(b"changed")
            with self.assertRaises(RuntimeError):
                m.validate_admitted_item(item,case,p,(990,1010),(1290,1400))
    def test_inconsistent_collection_expiry_fails_even_inside_window(self):
        cases=m.fixtures()
        with tempfile.TemporaryDirectory() as root:
            source=Path(root)
            ws=SimpleNamespace(source=source,write=lambda p,d:p.write_bytes(d))
            cid="a"*32
            items=[dict(id=f"{i:032x}",kind="file",path=str(source/c["name"]),bytes=len(c["source"]),
                        observed_utc_ms=1300+i,expires_utc_ms=m.DAY_MS+1000+i) for i,c in enumerate(cases,1)]
            replies=[dict(status="ok",revision=0,collections=[]),
                     dict(status="ok",revision=1,collections=[dict(id=cid,name="Synthetic A/B",items=[])]),
                     dict(status="ok",revision=2,collections=[dict(id=cid,name="Synthetic A/B",items=items)])]
            clock=iter((990,1010,1290,1400))
            shelf=SimpleNamespace(invoke=lambda *a:(replies.pop(0),{}),check_collection=lambda c,n:c["id"],
                                  check_id=lambda x:x,batch=SimpleNamespace(windows_utc_ms=lambda:next(clock)))
            with self.assertRaisesRegex(RuntimeError,"collection lease"):
                m.admission(shelf,ws,None,cases)

if __name__=="__main__":
    unittest.main()
