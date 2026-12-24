"""Lossless chunks of physical receipts and exact full-file digests."""
import argparse,hashlib,json,pathlib

def save(p,v):p.write_text(json.dumps(v,sort_keys=True,separators=(',',':'),allow_nan=False)+'\n')
def main():
 p=argparse.ArgumentParser();p.add_argument('source',type=pathlib.Path);p.add_argument('out',type=pathlib.Path);a=p.parse_args();a.out.mkdir()
 hashes={}
 for f in sorted(a.source.glob('*.json')):
  hashes[f.name]=hashlib.sha256(f.read_bytes()).hexdigest()
  if f.name=='manifest.json':continue
  if f.name in ('calibration-receipts.json','evaluation-receipts.json','rechecks.json'):
   data=json.loads(f.read_bytes());cols=sorted(data[0]);assert all(set(r)==set(cols) for r in data)
   decoded=[]
   for i in range(0,len(data),256):
    rows=[[r[k] for k in cols] for r in data[i:i+256]]
    save(a.out/(f.stem+'-%02d.json'%(i//256)),{'columns':cols,'rows':rows});decoded.extend(dict(zip(cols,r)) for r in rows)
   assert decoded==data
  else:(a.out/f.name).write_bytes(f.read_bytes())
 save(a.out/'full-output-sha256.json',hashes)
if __name__=='__main__':main()
