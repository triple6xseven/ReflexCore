"""Rust/Python exact primary warm frozen decision parity; no outcome files opened."""
import argparse,hashlib,json,os,struct,subprocess,tempfile
from pathlib import Path
PLAN=['abcd','abdc','bacd','badc','cdab','cdba','dcab','dcba','none']
def b(x):return struct.pack('>d',x).hex()
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('proof',type=Path);a=p.parse_args()
    root=Path(__file__).resolve().parent
    fr=json.loads((a.proof/'freeze.json').read_text())
    def checked(n):
        raw=(a.proof/(n+'.json')).read_bytes();assert hashlib.sha256(raw).hexdigest()==fr[n]
        return json.loads(raw)
    models,blind,choices=(checked(n) for n in ('models','blind','decisions'))
    out={}
    with tempfile.TemporaryDirectory() as d:
        lib=Path(d)/'libscorer.rlib';exe=Path(d)/'parity';rust=os.environ.get('RUSTC','rustc')
        subprocess.run([rust,'--edition=2021','--crate-name','scorer','--crate-type=rlib','-Dwarnings','-O',str(root/'scorer.rs'),'-o',str(lib)],check=True)
        subprocess.run([rust,'--edition=2021','--extern','scorer='+str(lib),'-Dwarnings','-O',str(root/'parity.rs'),'-o',str(exe)],check=True)
        for domain,rows in blind.items():
            model=models[domain]['warm']
            dec={(x['id'],x['budget']):x for x in choices[domain]}
            assert len(dec)==len(rows)==160 and set(dec)=={(r['id'],r['budget']) for r in rows}
            payload=[' '.join(map(b,model['w0']+model['w1']))]; expected=[]
            for r in rows:
                d=dec[r['id'],r['budget']];gate=model['gates'][str(r['budget'])]
                payload.append(' '.join([str(r['budget']),*map(lambda v:str(int(v)),r['eligible']+[r['settled']]),
                    *map(str,r['costs']),*map(b,r['features']),str(PLAN.index(d['choices']['rule'])),b(gate['residual']),
                    'none' if gate['margin'] is None else b(gate['margin'])]))
                line=[str(PLAN.index(d['choices']['warm_point'])),str(PLAN.index(d['choices']['warm_conservative']))]
                for plan in PLAN:
                    line+=list(map(b,d['warm_predictions'][plan])) if plan in d['warm_predictions'] else ['-','-']
                expected.append(line)
            result=subprocess.run([exe],input='\n'.join(payload)+'\n',text=True,capture_output=True,check=True)
            actual=[l.split() for l in result.stdout.splitlines()]
            assert len(actual)==len(expected)
            for i,(x,y) in enumerate(zip(actual,expected)):
                assert x==y,(domain,i,x,y)
            out[domain]={'cases':len(rows),'choices':2*len(rows),'exact_heads':sum(sum(t!='-' for t in l[2:]) for l in expected)}
    print(json.dumps(out,sort_keys=True,indent=2))
if __name__=='__main__':main()
