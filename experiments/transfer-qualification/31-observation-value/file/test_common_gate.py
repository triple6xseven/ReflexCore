import json
import tempfile
import unittest
from pathlib import Path
import common_gate

ROOT=Path(__file__).absolute().parent


def read(path):
    return [json.loads(x) for x in path.read_text().splitlines()]


class CommonGateTests(unittest.TestCase):
    def test_exact_gate_and_denied_counterfactual(self):
        old=read(ROOT/"proof/rows.jsonl"); final=read(ROOT/"common/rows.jsonl")
        history=read(ROOT/"proof/witness.jsonl")
        corrected=0
        for a,b,w in zip(old,final,history):
            self.assertEqual(a["id"],b["id"])
            self.assertEqual(b["id"],w["id"])
            ok=w["authority"]=="admitted" and w["history"][-1][1] is not None
            self.assertEqual(b["admissible"],ok)
            self.assertEqual(a["features"],b["features"])
            self.assertEqual(a["verified"],b["verified"])
            self.assertEqual(a["baseline_cost"],b["baseline_cost"])
            self.assertEqual(a["baseline_completed"],b["baseline_completed"])
            if ok:
                self.assertEqual(a,b)
            else:
                self.assertEqual(b["refresh_completed"],a["baseline_completed"])
                self.assertEqual(b["refresh_cost"],a["baseline_cost"])
            corrected+=a["admissible"] and not b["admissible"]
        self.assertEqual(corrected,44)

    def test_gate_independent_of_all_outcomes(self):
        with tempfile.TemporaryDirectory() as td:
            io=Path(td)/"inputs"; io.mkdir()
            rows=read(ROOT/"proof/rows.jsonl"); ws=read(ROOT/"proof/witness.jsonl")
            for r in rows:
                r.update(verified=False,baseline_completed=None,refresh_completed=None,baseline_cost=99,refresh_cost=111)
            for w in ws: # sidecar deliberately has nothing but predecision state
                for k in list(w):
                    if k not in ("id","history","authority"): del w[k]
            for name,data in [("rows.jsonl",rows),("witness.jsonl",ws)]:
                (io/name).write_text("".join(json.dumps(x)+"\n" for x in data))
            common_gate.main(io,Path(td)/"out")
            self.assertEqual([x["admissible"] for x in read(ROOT/"common/rows.jsonl")],
                             [x["admissible"] for x in read(Path(td)/"out/rows.jsonl")])
