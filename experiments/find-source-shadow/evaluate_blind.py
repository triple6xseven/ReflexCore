"""Blind-driver path selection and real read-only evidence witness.

One frozen driver transcript is a simulated usability diagnostic, not human
UX evidence. No query value is presented to the driver. This root integration
uses the actual pinned repository reader only for an explicitly selected
admitted path; never for null/ambiguous paths.
"""
import argparse, collections, hashlib, importlib.util, json, pathlib, subprocess
PINS={
 "vocabulary":"c1cb5ca2fa9b05e875b56dce0c384ca07db231d00b2428b54b08d7f03766d1cb",
 "facts":"ada09bbb9726027d50306f89fc7bc82f13c950754628caf6d779b6bf3fb81007",
 "descriptors":"34d18837dd646fded234d3c87e19ab99888e28e370087c4fe9663762efc879a5",
 "reader":"81c35fadbefd16492385434f58523b04529b7cbc5bc6440e5212ea8a6fc7d123"}
REVISION="61cccc4e8b8c76f2d8f4987c31686fb47da11534"
CATALOGUE="644baa7fc8e962a842e41938d2c84149c3488fbf"
SLOTS=("scope","subject","predicate","phase","mode")
def sha(data):return hashlib.sha256(data).hexdigest()
def pinned(path,want):
 raw=pathlib.Path(path).read_bytes()
 if sha(raw)!=want:raise ValueError("pin mismatch "+str(path))
 return raw
def load(path,digest):return json.loads(pinned(path,digest))
def module(path,digest):
 pinned(path,digest);spec=importlib.util.spec_from_file_location("find",path);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m
def main():
 p=argparse.ArgumentParser()
 for k in ("engine","engine-sha","tasks","tasks-sha","driver","driver-sha","vocabulary","facts","descriptors","reader","repo","output"):p.add_argument("--"+k,required=True)
 a=p.parse_args()
 tasks=load(a.tasks,a.tasks_sha);drivers=load(a.driver,a.driver_sha)
 vocab=load(a.vocabulary,PINS["vocabulary"]);facts=load(a.facts,PINS["facts"]);prev=load(a.descriptors,PINS["descriptors"]);pinned(a.reader,PINS["reader"])
 repo=pathlib.Path(a.repo);reader=str(pathlib.Path(a.reader).resolve())
 def git(*args):return subprocess.check_output(["git","-C",str(repo),*args],text=True).strip()
 if git("rev-parse","HEAD")!=REVISION or git("rev-parse","--is-shallow-repository")!="true":raise ValueError("wrong pinned shallow source")
 if git("status","--porcelain"):raise ValueError("dirty pinned source")
 common=pathlib.Path(git("rev-parse","--path-format=absolute","--git-common-dir"))
 cache=common/"reflex-knowledge-index-v1.sqlite"
 def cache_state():return (sha(cache.read_bytes()),cache.stat().st_mtime_ns) if cache.exists() else None
 before=cache_state();refs={(x["scope"],x["record_id"],x["field"]):x for x in prev}
 bykey={tuple(x[k] for k in SLOTS[:4]):x for x in facts};routes={tuple(x[k] for k in SLOTS[:4]):x for x in vocab}
 allowed={(x["scope"],x["record_id"],x["field"]):x["sha256"] for x in facts};calls=[]
 active_path=None
 def read(scope,rid,field,expected):
  key=(scope,rid,field);route=routes[tuple(active_path[k] for k in SLOTS[:4])]
  if key!=(route["scope"],route["record_id"],route["field"]) or allowed.get(key)!=expected:raise AssertionError("unapproved callback selector")
  raw=subprocess.check_output([reader,"evidence",scope,rid,field,expected],cwd=repo,timeout=15)
  if len(raw)>4096:raise AssertionError("oversized reader packet")
  desc=json.loads(raw);assert desc==refs[key], "actual pinned native snapshot drift"
  calls.append(key);return desc
 m=module(a.engine,a.engine_sha);engine=m.FindEngine(vocab,facts,read,source_revision=REVISION,catalogue_blob=CATALOGUE)
 dmap={x["id"]:x for x in drivers}
 if len(dmap)!=len(drivers) or len(tasks)!=len(drivers) or {x["id"] for x in tasks}!=set(dmap):raise ValueError("paired IDs differ")
 out=[];counts=collections.Counter();bylang={l:collections.Counter() for l in ("en","ru")}
 for task in tasks:
  row=dmap[task["id"]];expected=task["expected"];chosen=row["selected"];language=task["language"]
  steps=row["interactions"]
  assert type(steps) is int and 0<=steps<=5
  if chosen is not None:assert set(chosen)==set(SLOTS) and steps==5
  assert expected is None or set(expected)==set(SLOTS)
  category="correct_null" if expected is None and chosen is None else "exact" if expected is not None and chosen==expected else "missed_valid" if chosen is None else "wrong_selection"
  counts[category]+=1;bylang[language][category]+=1
  observation=None
  initial=len(calls)
  # A wrong chosen path, if admitted, might disclose the wrong source. Do not
  # cherry-pick by silently opening a gold-corrected route. Report the selection
  # error and withhold the native read instead of using a wrong route.
  if category=="exact":
   active_path=chosen
   observation=engine.find(chosen)
   if chosen["mode"]=="source":
    assert observation["outcome"]=="found" and len(calls)==initial+1
    fact=bykey[tuple(chosen[k] for k in SLOTS[:4])]
    assert observation["value"]==fact["value"],"mismatched reviewed value"
    assert observation["status"]==refs[calls[-1]]["status"]
   else:
    assert observation["outcome"]=="not_established"
    assert observation["value"] is None and observation["literal"] is None
  else:assert len(calls)==initial
  out.append({"id":task["id"],"language":language,"category":category,"interactions":steps,"selected":chosen,"result":observation})
 if git("rev-parse","HEAD")!=REVISION or git("status","--porcelain") or cache_state()!=before:raise AssertionError("reader altered source/cache")
 gate={"zero_wrong_selection":counts["wrong_selection"]==0,"recall_each_language":all(c["exact"]/(c["exact"]+c["missed_valid"])>=.8 for c in bylang.values() if c["exact"]+c["missed_valid"]),"null_each_language":all(c["correct_null"]>0 for c in bylang.values())}
 report={"schema":"reflexcore.find-blind.shadow.v1","source_revision":REVISION,"reader_sha":PINS["reader"],"engine_sha":a.engine_sha,"task_sha":a.tasks_sha,"driver_sha":a.driver_sha,"counts":dict(counts),"by_language":{k:dict(v) for k,v in bylang.items()},"gates":gate,"pass":all(gate.values()),"actual_reads":len(calls),"actual_unique_reads":len(set(calls)),"source_cache_unchanged":True,"rows":out,"no_execution_authority":True,"simulated_driver_only":True}
 with pathlib.Path(a.output).open("x",encoding="utf-8") as f:json.dump(report,f,sort_keys=True,ensure_ascii=True,indent=2);f.write("\n")
if __name__=="__main__":main()
