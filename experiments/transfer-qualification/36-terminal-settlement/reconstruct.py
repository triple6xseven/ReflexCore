"""Reconstruct raw frozen artifacts from portable text payloads."""
import base64,gzip,hashlib,json
from pathlib import Path
p=Path(__file__).parent
manifest=json.loads((p/'payload-manifest.json').read_text())
for name,witness in manifest.items():
    raw=gzip.decompress(base64.b64decode((p/'payload'/witness['file']).read_bytes(),validate=True))
    assert hashlib.sha256(raw).hexdigest()==witness['sha256']
    dst=p/name
    if dst.exists() and dst.read_bytes()!=raw: raise RuntimeError(f"refuse overwrite {name}")
    dst.write_bytes(raw)
