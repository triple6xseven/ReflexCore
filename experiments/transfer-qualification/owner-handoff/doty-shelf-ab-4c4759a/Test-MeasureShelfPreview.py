"""Portable tests of independent fixture, admission contract and pairing logic."""
import base64
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest

m=SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name("Measure-ShelfPreview.py"))))

class Tests(unittest.TestCase):
    @unittest.skipUnless(os.name=="nt","Windows process accounting preflight")
    def test_measure_completed_process_handle(self):
        repo=Path(__file__).resolve().parents[4]
        fixture=SimpleNamespace(**runpy.run_path(str(repo/"tasks/Test-FileIntelligence.py")))
        m.extended_metrics(fixture)
        with subprocess.Popen([sys.executable,"-I","-c","print(sum(range(100000)))"],
                              stdin=subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.PIPE,
                              creationflags=subprocess.CREATE_NO_WINDOW) as child:
            try:
                out,err=child.communicate(timeout=10)
            except subprocess.TimeoutExpired:
                child.kill()
                child.communicate(timeout=5)
                raise
            self.assertEqual((child.returncode,out.strip(),err),(0,b"4999950000",b""))
            metrics=fixture.sample_worker(child)
            self.assertGreater(metrics["cpu_cycles"],0)
            self.assertGreater(metrics["peak_working_set_bytes"],0)
            self.assertGreater(metrics["peak_commit_bytes"],0)
            self.assertGreaterEqual(metrics["cpu_ms"],0)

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
        metric=dict(process_ms=10,cpu_ms=8,cpu_cycles=1000,peak_working_set_bytes=1000,read_bytes=12,write_bytes=20,peak_commit_bytes=2000)
        rows=[dict(case="a",pair=i,arm=arm,order=order,**metric)
              for i,order in enumerate(("AB","BA")) for arm in order]
        rows[1]["cpu_ms"]=6
        rows[1]["cpu_cycles"]=800
        s=m.summary(rows)["a"]
        self.assertEqual(s["pairs"],2)
        self.assertEqual(s["cpu_ms"]["paired_delta_B_minus_A"]["median"],-1)
        self.assertEqual(s["cpu_cycles"]["paired_delta_B_minus_A"]["median"],-100)
        with self.assertRaises(RuntimeError):m.summary(rows[:-1])
        with self.assertRaises(RuntimeError):m.summary(rows+[rows[0]])

    def test_balanced_read_only_controls(self):
        cases=m.fixtures()
        labels=[x[0] for x in m.operation_cases(cases)]
        self.assertEqual(labels,["list","check/rgb4k.jpg","check/alpha4k.webp","check/alpha4k.png",
                                 "rgb4k.jpg","alpha4k.webp","alpha4k.png"])
        orders={label:[] for label in labels}
        for pair in range(-4,30):
            round_ops=list(m.paired_operations(cases,pair))
            self.assertCountEqual([name for name,_,_,_ in round_ops],labels)
            if pair>=0:
                for name,_,_,order in round_ops:orders[name].append(order)
        for order in orders.values():self.assertEqual((order.count("AB"),order.count("BA")),(15,15))
        state=dict(status="ok",revision=2,collections=[dict(id="a",items=[dict(id="b")])])
        m.check_control(state,state)
        for bad in (dict(state,revision=1),dict(state,collections=[]),dict(state,status="conflict")):
            with self.assertRaises(RuntimeError):m.check_control(bad,state)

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
