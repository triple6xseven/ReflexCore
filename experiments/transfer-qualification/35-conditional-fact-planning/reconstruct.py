"""Restore exactly the frozen evidence JSON without overwriting different files."""
from pathlib import Path
import hashlib, gzip, base64, json
r=Path(__file__).resolve().parent
manifest=json.loads((r/'payload-manifest.json').read_text())
for name, entry in manifest.items():
    out=r/name
    data=gzip.decompress(base64.b64decode((r/entry['encoded']).read_text()))
    assert len(data)==entry['bytes'] and hashlib.sha256(data).hexdigest()==entry['raw_sha256'], name
    if out.exists():
        if out.read_bytes()!=data:raise RuntimeError('refusing to overwrite '+name)
    else:
        with out.open('xb') as f:f.write(data)
    print(name, entry['raw_sha256'])
