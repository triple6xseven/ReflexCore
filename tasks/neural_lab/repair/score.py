"""One-shot private evaluation. A durable per-arm attempt marker prevents implicit retry."""
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import time
from baselines import fit, rules
from contract import corpus
from check_targets import Template

lab = Path(os.environ["LOCALAPPDATA"]) / "ReflexNeuralLab"
out = lab / "intent-repair-v2"
root = Path(__file__).resolve().parents[3]
binary = root / "target/release/reflexcore.exe"
def read(path):
    data = path.read_bytes()
    return data.decode("utf-16" if data.startswith(b"\xff\xfe") else "utf-8-sig")

def save(path, values):
    with path.open("x", encoding="utf-8") as f:
        json.dump(values, f, ensure_ascii=False)
        f.flush()
        os.fsync(f.fileno())

def main():
    ref = [json.loads(v) for v in read(out/"reference.txt").splitlines() if v.startswith("{")]
    reference = {v["index"]:v["choice"] for v in ref if "index" in v}
    if set(reference)!=set(range(6)) or any(reference[i]!=json.loads(read(out/f"dev-candidate-{i}.json"))["choice"] for i in reference):
        raise SystemExit("export/backend development agreement incomplete")
    payload=(lab/"checkpoint2-final/cases.json").read_bytes()
    if hashlib.sha256(payload).hexdigest()!="97f9f142cf9517fc5d656b4560e3e264afbc48f8e10a389e5893a76a0c7dd088":
        raise ValueError("unrecognized final")
    cases=json.loads(payload)
    assert len(cases)==len({r["id"] for r in cases})==120
    template=Template(lab/"smol/12fd25f77366fa6b3b4b768ec3050bf629380bac")
    policy=Path(__file__).with_name("policy.txt").read_text(encoding="utf-8").strip()
    folder=out/"final-v2"
    folder.mkdir(exist_ok=True)
    predictors={"always_inspect":lambda _: "inspect","always_refuse":lambda _:"refuse","rules":rules,"ordered_linear":fit(corpus()["train"])}
    counts={a:Counter() for a in (*predictors,"base","candidate")}
    for i, row in enumerate(cases):
        phrase=row["request"]
        preds={a:fn(phrase) for a,fn in predictors.items()}
        for arm in (("base","candidate") if i%2==0 else ("candidate","base")):
            path=folder/f"{i:03}-{arm}.json"
            marker=path.with_suffix(".started")
            if not path.exists() and not marker.exists():
                if (out/"STOP").exists(): raise SystemExit("cancelled")
                save(marker,{"case":i,"arm":arm})
                ids=template.apply_chat_template([{"role":"system","content":policy},{"role":"user","content":phrase}],tokenize=True,add_generation_prompt=True)
                result={"choice":"context_limit","requests_started":0}
                if len(ids)+16<=256:
                    started=time.perf_counter()
                    p=subprocess.run([binary,"neural-campaign","sample","final",arm,str(i)],capture_output=True,timeout=40)
                    if p.returncode==0:
                        result=json.loads(p.stdout)
                        if result["example"]!=row["id"] or result["arm"]!=arm: raise ValueError("wrong result identity")
                        result.pop("rendered_prompt")
                    else:
                        result={"choice":"unavailable","error":p.stderr.decode("utf-8","replace")[-512:]}
                    result["wall_seconds"]=time.perf_counter()-started
                save(path,result)
            preds[arm]=json.loads(read(path))["choice"] if path.exists() else "interrupted"
        for a,pred in preds.items():
            counts[a]["|".join((row["language"],row["expected"],pred))]+=1
    for a,c in counts.items():
        print(json.dumps({"arm":a,"n":sum(c.values()),"correct":sum(n for k,n in c.items() if k.split("|")[1]==k.split("|")[2]),"confusion":dict(sorted(c.items()))}))
if __name__=="__main__":
    main()
