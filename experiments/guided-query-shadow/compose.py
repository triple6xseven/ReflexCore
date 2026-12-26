"""Read-only composition of explicitly confirmed typed claims and existing evidence engine."""
import argparse, hashlib, importlib.util, json
from pathlib import Path
KEYS=("scope","subject","predicate","phase")
PINS={"session":"79ebd6062a54196b6dcbf95934faf62cf9392224fb43f4ee852342181b96a8f6",
      "engine":"7ffe17ca20d3d373fd88ed870a7837e2a97b44ad08ff22fb0dc1f53acc50a1cb",
      "facts":"ada09bbb9726027d50306f89fc7bc82f13c950754628caf6d779b6bf3fb81007",
      "descriptors":"34d18837dd646fded234d3c87e19ab99888e28e370087c4fe9663762efc879a5"}
def pinned(path,name):
    raw=Path(path).read_bytes()
    if hashlib.sha256(raw).hexdigest()!=PINS[name]:raise ValueError("unexpected "+name+" SHA")
    return raw
def module(path,name):
    pinned(path,name); spec=importlib.util.spec_from_file_location(name,path); m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m
def main():
    p=argparse.ArgumentParser()
    for key in ("session","engine","facts","descriptors","vocab","types","output"):p.add_argument("--"+key,required=True)
    a=p.parse_args()
    facts=json.loads(pinned(a.facts,"facts")); desc=json.loads(pinned(a.descriptors,"descriptors"))
    typed=module(a.engine,"engine"); guided=module(a.session,"session"); core=guided.load_guided(a.vocab,a.types)
    refs={(x["scope"],x["record_id"],x["field"]):x for x in desc}; assert len(facts)==len(desc)==len(refs)==16
    rows=[]; transitions=0; calls=0
    for fact in facts:
        for mode in ("source","current_evidence"):
            for negated in (False,True):
                claim={k:fact[k] for k in KEYS};claim.update(value=fact["value"],mode=mode,negated=negated)
                v=claim["value"]; choices=[(claim[k],{}) for k in KEYS]+[(mode,{})]
                if v["kind"]=="int":choices += [("int",{}),(v["unit"],{}),("enter-integer",{"value":str(v["value"])})]
                else:choices += [(v["value"],{})]
                choices += [("negated" if negated else "affirmed",{})]
                state=core.start(format(len(rows)+1,"032x"))
                for choice,extra in choices:
                    view=core.view(state)
                    response=core.transition(state,guided.request_for(view,choice,**extra))
                    assert response["query"] is None
                    state=response["state"];transitions+=1
                view=core.view(state)
                assert view["preview"]==claim
                direct=typed.evaluate(facts,refs,claim)
                cancelled=core.transition(state,guided.request_for(view,"cancel"))
                assert cancelled["query"] is None and cancelled["state"].stage=="cancelled"
                confirmed=core.transition(state,guided.request_for(view,"confirm"))
                assert confirmed["query"]==claim and confirmed["state"].stage=="confirmed"
                result=typed.evaluate(facts,refs,confirmed["query"]);calls+=1
                assert result==direct
                try:core.transition(confirmed["state"],guided.request_for(view,"confirm"))
                except ValueError:pass
                else:raise AssertionError("current state replay accepted")
                if mode=="current_evidence":assert result["outcome"]=="not_established"
                rows.append({"claim":claim,"result":result})
    counts={}
    for x in rows:
        k=x["claim"]["mode"]+":"+x["result"]["outcome"];counts[k]=counts.get(k,0)+1
    out={"schema":"reflexcore.guided-composition.shadow.v1","pins":PINS,"rows":len(rows),
         "preconfirm_transitions_with_no_query":transitions,"confirmed_evaluator_calls":calls,"cancel_no_query":len(rows),
         "accepted_on_latest_replay":0,"direct_equal":len(rows),"counts":counts,"results":rows,
         "source_revision":"61cccc4e8b8c76f2d8f4987c31686fb47da11534","native_status_counts":{"uncertain":16},
         "live_effect_or_authority":False}
    with Path(a.output).open("x",encoding="utf-8") as f:json.dump(out,f,sort_keys=True,ensure_ascii=True,indent=2);f.write("\n")
if __name__=="__main__":main()
