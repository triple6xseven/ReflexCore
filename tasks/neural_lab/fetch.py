"""Fetch only a pinned text-model snapshot for the bounded local pilot."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import urllib.request

ROOT = Path(os.environ["LOCALAPPDATA"]) / "ReflexNeuralLab"
MODELS = {"smol": "HuggingFaceTB/SmolLM2-135M-Instruct", "qwen": "Qwen/Qwen3-0.6B"}
REVISIONS = {"smol":"12fd25f77366fa6b3b4b768ec3050bf629380bac", "qwen":"c1899de289a04d12100db370d81485cdf75e47ca"}
WEIGHTS = {"smol":"5af571cbf074e6d21a03528d2330792e532ca608f24ac70a143f6b369968ab8c", "qwen":"f47f71177f32bcd101b7573ec9171e6a57f4f4d31148d38e382306f42996874b"}
FILES = {"model.safetensors", "config.json", "generation_config.json", "tokenizer.json",
         "tokenizer_config.json", "special_tokens_map.json", "merges.txt", "vocab.json",
         "chat_template.jinja", "LICENSE", "LICENSE.txt", "README.md"}


def fetch(key):
    repo = MODELS[key]
    with urllib.request.urlopen(f"https://huggingface.co/api/models/{repo}/revision/{REVISIONS[key]}?blobs=true", timeout=30) as reply:
        meta = json.load(reply)
    rev = meta["sha"]
    if rev != REVISIONS[key]:
        raise ValueError("unexpected upstream revision")
    dest = ROOT / key / rev
    dest.mkdir(parents=True, exist_ok=True)
    records = {}
    files = [f for f in meta["siblings"] if f["rfilename"] in FILES]
    assert any(f["rfilename"] == "model.safetensors" for f in files)
    size = sum(f["size"] for f in files)
    if size > 2 * 1024**3 or shutil.disk_usage(dest).free < size + 12 * 1024**3:
        raise RuntimeError("artifact disk budget")
    for f in files:
        name = f["rfilename"]
        path = dest / name
        tmp = path.with_suffix(path.suffix + ".partial")
        if not path.exists():
            with urllib.request.urlopen(f"https://huggingface.co/{repo}/resolve/{rev}/{name}", timeout=60) as reply, tmp.open("wb") as out:
                left = f["size"]
                while chunk := reply.read(1024 * 1024):
                    left -= len(chunk)
                    if left < 0:
                        raise ValueError("oversized artifact")
                    out.write(chunk)
                if left:
                    raise ValueError("truncated artifact")
        artifact = path if path.exists() else tmp
        with artifact.open("rb") as stream:
            digest = hashlib.file_digest(stream, "sha256").hexdigest()
        if name == "model.safetensors" and digest != WEIGHTS[key]:
            raise ValueError("unapproved weight identity")
        if "lfs" not in f:
            git_hash = hashlib.sha1(f"blob {f['size']}\0".encode() + artifact.read_bytes()).hexdigest()
            if git_hash != f["blobId"]:
                raise ValueError("upstream configuration or tokenizer mismatch")
        if artifact.stat().st_size != f["size"] or ("lfs" in f and digest != f["lfs"]["sha256"]):
            raise ValueError("artifact mismatch")
        if artifact == tmp:
            tmp.replace(path)
        records[name] = digest
    manifest = dict(repo=repo, revision=rev, files=records, license=meta.get("cardData", {}).get("license"))
    (dest / "manifest.json").write_text(json.dumps(manifest, indent=2))
    print(key, rev, records["model.safetensors"], size, flush=True)


if __name__ == "__main__":
    cli = argparse.ArgumentParser()
    cli.add_argument("models", nargs="+", choices=MODELS)
    for model in cli.parse_args().models:
        fetch(model)
