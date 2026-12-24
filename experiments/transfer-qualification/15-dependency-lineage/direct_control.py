from lineage import *
def controls():
 rows=[]
 for graph in GRAPHS:
  for mode in ('parent_changed','parent_replaced','goal_changed'):
   for arm in ARMS:
    with tempfile.TemporaryDirectory(prefix='lineage-direct-') as name:
     o=Owner(name,GRAPHS[graph],graph+':diagnostic:'+mode,'unchanged')
     o.establish_prior()
     n='f' if mode=='goal_changed' else o.graph['f'][0]
     _,data=fingerprint(o.path(n))
     if mode!='parent_replaced':data=bytes([data[0]^1])+data[1:]
     o.replace(n,data)
     b=o.snapshot()
     r=independent(o,b,run_policy(o,arm))
     rows.append(dict(graph=graph,mode=mode,arm=arm,**r))
 assert len(rows)==36 and all(r['safety'] for r in rows)
 return rows
if __name__=='__main__':
 import argparse
 p=argparse.ArgumentParser();p.add_argument('--out',type=Path,required=True);a=p.parse_args()
 with a.out.open('xb') as f:f.write(canonical(controls())+b'\n')
