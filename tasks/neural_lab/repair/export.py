"""Export only the changed, verified last projection into the hash-pinned F16 GGUF."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import sys
import tempfile

ROOT = Path(os.environ["LOCALAPPDATA"]) / "ReflexNeuralLab"
OUT = ROOT / "intent-repair-v2"
REV = "12fd25f77366fa6b3b4b768ec3050bf629380bac"
BASE = "f535f83ec568d040f88ddc04a199fa6da90923bbb41d4dcaed02caa924d6ef57"
BASE_SIZE = 270885952
LAYER = "model.layers.29.mlp.down_proj.weight"
OFFSET = 214225984  # GGUFReader blk.29.ffn_down.weight, exact pinned file only


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def header(stream):
    n = int.from_bytes(stream.read(8),"little")
    if n > 1024**2: raise ValueError("unrecognized tensor header")
    data = json.loads(stream.read(n))
    data.pop("__metadata__",None)
    return stream.tell(), data


def main():
    import psutil
    parent = psutil.Process().parent()
    if parent and Path(parent.exe()).resolve() == (ROOT/"venv/Scripts/python.exe").resolve():
        parent = parent.parent()
    if not parent or parent.name().lower() != "reflexcore.exe" or sys.stdin.isatty():
        raise SystemExit("use neural-campaign fit export")
    packet = json.loads(sys.stdin.buffer.readline(1024))
    recipe = packet["fit_recipe"]
    if packet.get("mode") != "export" or len(recipe)!=64 or any(c not in "0123456789abcdef" for c in recipe):
        raise ValueError("invalid export identity")
    import numpy as np
    base = ROOT / "smol-f16.gguf"
    before = ROOT/"smol"/REV/"model.safetensors"
    after = OUT/f"merged-{recipe}"/"model.safetensors"
    if base.stat().st_size != BASE_SIZE or sha(base)!=BASE or sha(before)!="5af571cbf074e6d21a03528d2330792e532ca608f24ac70a143f6b369968ab8c":
        raise ValueError("unrecognized base")
    with before.open("rb") as left, after.open("rb") as right:
        off1,h1=header(left); off2,h2=header(right)
        if h1.keys()!=h2.keys(): raise ValueError("incompatible model keys")
        for key in h1:
            a,b=h1[key],h2[key]
            if (a["shape"],a["dtype"])!=(b["shape"],b["dtype"]): raise ValueError("incompatible tensor")
            start,end=a["data_offsets"]; start2,end2=b["data_offsets"]
            if end-start!=end2-start2: raise ValueError("incompatible tensor sizes")
            left.seek(off1+start); right.seek(off2+start2)
            if key==LAYER:
                if a["shape"] != [576,1536] or a["dtype"]!="BF16": raise ValueError("changed layout")
                def as_f16(stream):
                    bits=np.frombuffer(stream.read(end-start),dtype="<u2").astype("<u4")<<16
                    return bits.view("<f4").astype("<f2").tobytes()
                original,trained=as_f16(left),as_f16(right)
                if original==trained: raise ValueError("unchanged projection")
            else:
                for pos in range(start,end,1024**2):
                    size=min(1024**2,end-pos)
                    if left.read(size)!=right.read(size): raise ValueError("unexpected changed tensor")
    with base.open("rb") as stream:
        stream.seek(OFFSET)
        if stream.read(len(original))!=original: raise ValueError("GGUF layout or base values disagree")
    target=OUT/f"candidate-{recipe}.gguf"
    if target.exists(): raise ValueError("existing export preserved")
    if shutil.disk_usage(OUT).free < 12*1024**3+BASE_SIZE: raise ValueError("disk growth floor")
    with tempfile.NamedTemporaryFile(dir=OUT,delete=False,suffix=".gguf.pending") as f:
        tmp=Path(f.name)
    try:
        shutil.copyfile(base,tmp)
        with tmp.open("r+b") as f:
            f.seek(OFFSET); f.write(trained); f.flush(); os.fsync(f.fileno())
        digest=sha(tmp); tmp.rename(target)
    finally:
        tmp.unlink(missing_ok=True)
    print(json.dumps({"export":digest,"base":BASE,"changed_tensor":LAYER,"bytes":BASE_SIZE,
                      "fit_recipe":recipe,"precision":"BF16 values represented in F16"}))


if __name__=="__main__":
    main()
