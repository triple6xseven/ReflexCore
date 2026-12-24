"""Lossless textual encoding for generated qualification evidence. No weight files."""
import argparse,base64,gzip,hashlib,json,pathlib
MAX_RAW=8*1024*1024
CHUNK=75000
def sha(x):return hashlib.sha256(x).hexdigest()
def save(p,v):p.write_text(json.dumps(v,sort_keys=True,separators=(',',':'),allow_nan=False)+'\n')
def pack(src,out):
 out.mkdir();index={}
 for p in sorted(src.glob('*.json')):
  raw=p.read_bytes()
  if len(raw)>MAX_RAW:raise ValueError('oversized evidence')
  if p.name in ('report.json','freeze.json','training.json','split-proof.json'):
   (out/p.name).write_bytes(raw);index[p.name]={'bytes':len(raw),'sha256':sha(raw),'identity':True};continue
  enc=gzip.compress(raw,compresslevel=9,mtime=0);parts=[]
  for i in range(0,len(enc),CHUNK):
   f=p.stem+'-%03d.b64'%(i//CHUNK);b=enc[i:i+CHUNK];(out/f).write_bytes(base64.b64encode(b)+b'\n');parts.append(f)
  assert gzip.decompress(enc)==raw
  index[p.name]={'bytes':len(raw),'sha256':sha(raw),'compressed_sha256':sha(enc),'parts':parts}
 save(out/'index.json',index)
def unpack(src,out):
 out.mkdir();index=json.loads((src/'index.json').read_bytes())
 for fname,d in index.items():
  if pathlib.Path(fname).name!=fname or not fname.endswith('.json') or not 0<=d['bytes']<=MAX_RAW:raise ValueError('bad index')
  if d.get('identity'):raw=(src/fname).read_bytes()
  else:
   parts=d['parts']
   if not parts or any(pathlib.Path(f).name!=f for f in parts):raise ValueError('bad part')
   enc=b''.join(base64.b64decode((src/f).read_bytes().strip(),validate=True) for f in parts)
   if sha(enc)!=d['compressed_sha256']:raise ValueError('modified compressed evidence')
   import io
   with gzip.GzipFile(fileobj=io.BytesIO(enc)) as z:raw=z.read(MAX_RAW+1)
  if len(raw)!=d['bytes'] or sha(raw)!=d['sha256']:raise ValueError('modified raw evidence')
  (out/fname).write_bytes(raw)
if __name__=='__main__':
 p=argparse.ArgumentParser();p.add_argument('mode',choices=('pack','unpack'));p.add_argument('src',type=pathlib.Path);p.add_argument('out',type=pathlib.Path);a=p.parse_args()
 (pack if a.mode=='pack' else unpack)(a.src,a.out)
