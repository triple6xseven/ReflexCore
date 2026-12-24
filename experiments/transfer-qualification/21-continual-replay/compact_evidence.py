"""Lossless compact tables and digests, no learned weight files."""
import argparse,hashlib,json,pathlib
def read(p):return json.loads(p.read_bytes())
def save(p,obj):p.write_text(json.dumps(obj,sort_keys=True,separators=(',',':'),allow_nan=False)+"\n")
def compact(rows):
    columns=sorted(rows[0]);assert all(set(r)==set(columns) for r in rows)
    table={'columns':columns,'rows':[[r[k] for k in columns] for r in rows]}
    assert [dict(zip(columns,t)) for t in table['rows']]==rows
    return table
def main():
    p=argparse.ArgumentParser();p.add_argument('source',type=pathlib.Path);p.add_argument('out',type=pathlib.Path);a=p.parse_args()
    a.out.mkdir();hashes={}
    for path in sorted(a.source.glob('*.json')):
        hashes[path.name]=hashlib.sha256(path.read_bytes()).hexdigest()
        if path.name=='manifest.json':continue # reproducible exact case manifest, digest published
        if path.name in ('train-receipts.json','holdout-receipts.json'):
            save(a.out/('compact-'+path.name),compact(read(path)))
        elif path.name=='independent-rechecks.json':
            rows=read(path);flat=[dict(id=r['id'],policy=r['policy'],**{'receipt_'+k:v for k,v in r['receipt'].items()}) for r in rows]
            assert [dict(id=r['id'],policy=r['policy'],receipt={k[8:]:v for k,v in r.items() if k.startswith('receipt_')}) for r in flat]==rows
            save(a.out/('compact-'+path.name),compact(flat))
        else:
            (a.out/path.name).write_bytes(path.read_bytes())
    save(a.out/'full-output-sha256.json',hashes)
if __name__=='__main__':main()
