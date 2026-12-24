"""Verify matching semantics against independent fixture IDs and assert the work regression."""
import json,sys,pathlib
def read(p):return [json.loads(s) for s in pathlib.Path(p).read_text().splitlines()]
a,b=map(read,sys.argv[1:]);assert len(a)==len(b)==24
ids={'short':[7,31],'late-short':[31],'zero':[],'late-empty':[],'full':[7,31],'nonpath':[7,31],'invalid-parent':[],'invalid-parent-path':[],'exact':[7,31],'range-sorted':[31],'snapshot':[7,31]}
totals={k:2 for k in ids}|{'zero':0,'invalid-parent':1,'invalid-parent-path':0,'range-sorted':1}
for r,s in zip(a,b):
 if 'control' in r:
  assert r==s and s['status']=='passed';continue
 k=r['case'];assert k==s['case'] and r['indexed']==s['indexed']
 assert r['ids']==s['ids']==ids[k] and r['total']==s['total']==totals[k]
 if k in ('short','late-short','zero','range-sorted','snapshot'):
  assert r['post_page_100op_ticks']>100 and s['post_page_100op_ticks']==0
 if k in ('late-empty','full','nonpath','invalid-parent'):
  assert r['post_page_100op_ticks']==s['post_page_100op_ticks']>100
print('PASS: 22 paired SQL cases, two stop/deadline cases, exact IDs/totals and work assertions')
