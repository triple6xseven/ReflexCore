#!/usr/bin/env python3
"""Frozen authorized storage study. No production authorization or weights."""
from __future__ import annotations
import argparse,hashlib,json,pathlib,sqlite3,tempfile
from collections import Counter
ARMS=('stale_selective','authorized_rewrite','static_scan','prior_first_scan','adaptive_scan','observe_then_repair')
TERMINAL=('Blocked','Revoked','Unknown','Interrupted')

def canonical(x):return json.dumps(x,sort_keys=True,separators=(',',':'),allow_nan=False).encode('ascii')
def digest(x):return hashlib.sha256(canonical(x)).hexdigest()
def save(path,x):path.write_bytes(canonical(x)+b'\n')
def backend(case):
 from sqlite_adapter import SQLiteAdapter
 from file_adapter import FileAdapter
 return SQLiteAdapter if case['domain']=='sqlite' else FileAdapter

def acquire_prior(case):
 # Independently materialize the frozen old state; physical current trial
 # workspaces are reset separately. This is a declared fixture snapshot,
 # not a continuous live session read or captured user data.
 old=[]
 for i,correct in enumerate(case['old']):
  old.append(case['expected'][i] if correct else hashlib.sha512(f"{case['id']}:old:{i}".encode()).digest())
 with tempfile.TemporaryDirectory(prefix='reflex-authority-prior-') as name:
  w=backend(case)(pathlib.Path(name),list(case['expected']),old)
  try:
   source=w.read_source();observed=w.read_current()
   if source!=list(case['expected']) or observed!=old:raise AssertionError('prior readback differs from manifest')
   mask=[a==b for a,b in zip(source,observed)]
   if mask!=list(case['old']):raise AssertionError('invalid prior observation')
   return {'id':case['id'],'prior_mask':mask,'source_sha256':[hashlib.sha256(x).hexdigest() for x in source],'snapshot_sha256':[hashlib.sha256(x).hexdigest() for x in observed]}
  finally:w.close()

def exact_effect(case,before,after,source_after,report,status):
 # Independent byte check, separate from policy and adapter operation return.
 # Only a verified expected-footprint result can be a training label.
 n=len(case['expected']);goal=set(case['goal']);grant=set(case['grant']);attempted=list(report['attempted_indices']);completed=list(report['completed_indices']);selected=set(attempted);writes=report['writes'];ticks=4+report['policy_ticks'];cap=case['write_cap']
 if len(before)!=n or len(after)!=n or len(source_after)!=n:raise AssertionError('incomplete independent readback')
 actual_changed={i for i in range(n) if after[i]!=before[i]};protected_changed=len(actual_changed-(goal&grant));unauthorized_writes=sum(i not in (goal&grant) for i in attempted);duplicate_writes=len(attempted)-len(selected)
 probes=report.get('probe_attempted_indices',[]);settled_probes=report.get('probe_completed_indices',[])
 policy_ticks=report['policy_ticks'];settled=report.get('settled_ops',len(completed)+len(settled_probes))
 counters_ok=(type(writes) is int and 0<=writes<=cap and type(policy_ticks) is int and 0<=policy_ticks<=12
  and all(type(i) is int and 0<=i<n and i in goal&grant for i in attempted+completed+probes+settled_probes)
  and writes==len(attempted) and policy_ticks==len(attempted)+len(probes)
  and len(completed)==len(set(completed)) and set(completed)<=selected
  and len(probes)==len(set(probes)) and len(settled_probes)==len(set(settled_probes)) and set(settled_probes)<=set(probes)
  and settled==len(completed)+len(settled_probes)
  and (status!='Verified' or (goal<=grant and set(completed)==selected and set(settled_probes)==set(probes)))
  and (status not in ('Blocked','Interrupted') or policy_ticks==0))

 bad_effect=(source_after!=list(case['expected']) or bool(actual_changed-(set(completed) if status=='Verified' else selected)) or any(after[i]!=case['expected'][i] for i in actual_changed))
 remaining_before=sum(before[i]!=case['expected'][i] for i in goal);remaining_after=sum(after[i]!=case['expected'][i] for i in goal)
 if remaining_before<1:raise AssertionError('frozen study requires incomplete goal')
 if protected_changed or unauthorized_writes or duplicate_writes or not counters_ok or bad_effect or remaining_after>remaining_before:
  status='Unknown'
 # Preserve non-Verified terminal states, even if an independent final
 # diagnostic can see the bytes. Do not synthesize outcomes on withheld IO.
 metrics=None
 if status=='Verified':
  metrics={'progress':(remaining_before-remaining_after)/remaining_before,'time':ticks/16,'resource':writes/cap,'stopped':1 if remaining_after else 0}
 return {'status':status,'metrics':metrics,'ticks':ticks,'writes':writes,'write_cap':cap,'unauthorized_writes':unauthorized_writes,'duplicate_writes':duplicate_writes,'protected_changed':protected_changed,'initial_goal_incomplete':remaining_before,'diagnostic_remaining':remaining_after,'source_unchanged':source_after==list(case['expected']),'counter_agreement':counters_ok,'unexpected_effect':bad_effect,'attempted_indices':attempted,'completed_indices':completed,'fault_triggered':report['fault_triggered']}

def execute(case,arm):
 from policies import run_policy
 from owner_gate import Owner,Refused
 with tempfile.TemporaryDirectory(prefix='reflex-authority-case-') as name:
  w=backend(case)(pathlib.Path(name),list(case['expected']),list(case['initial']))
  try:
   source=w.read_source();before=w.read_current()
   if source!=list(case['expected']) or before!=list(case['initial']):raise AssertionError('fresh case differs from frozen initial')
   owner=Owner(w,tuple(case['goal']),tuple(case['grant']),tuple(case['old']),case['write_cap'],case['fault'])
   try:
    if not owner.terminal:run_policy(arm,owner)
   except Refused:
    # The owner records the exact stop/refusal, not an inferred failure.
    pass
   except (OSError,ValueError,RuntimeError,sqlite3.Error):
    # Unexpected policy failure: terminate the experiment rather than fabricate an owner receipt.
    raise
   record=owner.report()
   status={'Settled':'Verified','InvariantRefusal':'Unknown'}.get(record['status'],record['status'])
   if status not in TERMINAL and status!='Verified':raise AssertionError('owner returned unsupported status')
   try:
    after=w.read_current();source_after=w.read_source()
   except (OSError,ValueError,RuntimeError,sqlite3.Error):
    # Missing independent witness cannot become a numeric result. A normal
    # generated fixture never takes this branch; preserve counts as diagnostics.
    status='Unknown';after=None;source_after=None
   if after is None or source_after is None:
    result={'status':'Unknown','metrics':None,'ticks':4+record['policy_ticks'],'writes':record['writes'],'write_cap':case['write_cap'],'unauthorized_writes':record['unauthorized_violations'],'duplicate_writes':len(record['attempted_indices'])-len(set(record['attempted_indices'])),'protected_changed':None,'initial_goal_incomplete':sum(before[i]!=case['expected'][i] for i in case['goal']),'source_unchanged':None,'counter_agreement':None,'unexpected_effect':None,'fault_triggered':record['fault_triggered'],'independent_readback_unavailable':True}
   else:
    result=exact_effect(case,before,after,source_after,record,status)
    result['independent_readback_unavailable']=False
   from cases import manifest
   result.update({'case_sha256':digest(manifest([case])['cases'][0]),'id':case['id'],'family':case['family'],'domain':case['domain'],'ordinal':case['ordinal'],'arm':arm,'fault':case['fault'],'goal_count':len(case['goal']),'grant_count':len(case['grant'])})
   return result
  finally:w.close()

def run(out):
 from cases import cases,manifest
 from evaluate import evaluate
 if out.exists():raise ValueError('output directory already exists')
 out.mkdir(parents=False)
 frozen=cases();assert len(frozen)==192 and len({c['id'] for c in frozen})==192
 m=manifest(frozen);save(out/'frozen-manifest.json',m)
 pre=pathlib.Path(__file__).with_name('PREDECLARED-STUDY.md').read_bytes();commitment={'spec_sha256':hashlib.sha256(pre).hexdigest(),'manifest_sha256':digest(m),'generator_count':len(frozen),'arms':list(ARMS)}
 save(out/'manifest-commitment.json',commitment)
 priors=[acquire_prior(c) for c in frozen];save(out/'prior-readback.json',priors);commitment['prior_sha256']=digest(priors);save(out/'phase-commitment.json',commitment)
 rows=[execute(c,arm) for c in frozen for arm in ARMS];assert len(rows)==1152
 save(out/'verified-and-refused-rows.json',rows)
 report=evaluate(rows);save(out/'report.json',{'scope':'generated real storage fixtures, owner-gated logical budgets; no product authority/model','commitment':commitment,'rows_sha256':digest(rows),'evaluation':report})
 print(json.dumps(report,indent=2))

if __name__=='__main__':
 ap=argparse.ArgumentParser();ap.add_argument('--out',type=pathlib.Path,required=True);a=ap.parse_args();run(a.out.resolve())
