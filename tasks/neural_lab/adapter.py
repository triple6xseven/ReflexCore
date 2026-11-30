"""Validate lab adapter identity and dimensions before copying any weights."""
from safetensors import safe_open
import hashlib

def read_adapter(path, expected_sha, base, corpus, shapes):
    if path.stat().st_size>131072: raise ValueError("adapter size")
    with path.open("rb") as f:
        if hashlib.file_digest(f,"sha256").hexdigest()!=expected_sha: raise ValueError("adapter digest")
    with safe_open(str(path),framework="pt",device="cpu") as f:
        if f.metadata()!={"base":base,"corpus":corpus} or set(f.keys())!=set(shapes):
            raise ValueError("incompatible adapter")
        tensors={name:f.get_tensor(name) for name in shapes}
    for name,tensor in tensors.items():
        if tuple(tensor.shape)!=tuple(shapes[name]) or str(tensor.dtype)!="torch.float32" or not tensor.isfinite().all():
            raise ValueError("invalid tensor")
    return tensors
