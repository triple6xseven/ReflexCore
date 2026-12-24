"""Lossless compact chunks with full uncompressed file digests."""
import argparse,hashlib,json,pathlib
def save(p,v):p.write_text(json.dumps(v,sort_keys=True,separators=(',',':'),allow_nan=False)+'\n')
def main():
 p=argparse.ArgumentParser();p.add_argument('source',type=pathlib.Path);p.add_argument('out',type=pathlib.Path);a=p.parse_args();a.out.mkdir()
 hashes={}
 for f in sorted(a.source.glob('*.json')):
  raw=f.read_bytes();hashes[f.name]=hashlib.sha256(raw).hexdigest()
  if f.name=='manifest.json':continue
  data=json.loads(raw)
  if isinstance(data,list):
   cols=sorted(data[0]);assert all(set(r)==set(cols) for r in data);decoded=[]
   for i in range(0,len(data),64 if f.name=='observation-witnesses.json' else 128):
    size=64 if f.name=='observation-witnesses.json' else 128
    vals=[[r[k] for k in cols] for r in data[i:i+size]]
    save(a.out/(f.stem+'-%02d.json'%(i//size)),{'columns':cols,'rows':vals});decoded.extend(dict(zip(cols,r)) for r in vals)
   assert decoded==data
  elif f.name=='training-labels.json':
   # Matched fit rows, both views, no weights.
   for k,rows in data.items():
    for i in range(0,len(rows),256):save(a.out/('labels-'+k+'-%02d.json'%(i//256)),rows[i:i+256])
  else:(a.out/f.name).write_bytes(raw)
 save(a.out/'full-output-sha256.json',hashes)
if __name__=='__main__':main()
