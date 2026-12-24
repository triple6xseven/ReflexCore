"""Reconstruct line-chunked receipt files without changing source chunks."""
from pathlib import Path
import json, hashlib
root=Path(__file__).resolve().parent
for item in json.loads((root/'chunks.json').read_text()):
    data=b''.join((root/p).read_bytes() for p in item['parts'])
    assert len(data)==item['size'] and hashlib.sha256(data).hexdigest()==item['sha256']
    (root/item['reconstruct']).write_bytes(data)
    print(item['reconstruct'], item['sha256'])
