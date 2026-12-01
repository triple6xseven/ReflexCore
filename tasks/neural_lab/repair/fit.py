"""One supervised SmolLM2 CPU training slice. Start via neural-campaign fit."""
import hashlib
import json
import math
import os
from pathlib import Path
import sys
import shutil
import tempfile

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from contract import balanced_epoch, corpus, supervised
import checkpoint

BASE_REV = "12fd25f77366fa6b3b4b768ec3050bf629380bac"
WEIGHTS = "5af571cbf074e6d21a03528d2330792e532ca608f24ac70a143f6b369968ab8c"
ROOT = Path(os.environ["LOCALAPPDATA"]) / "ReflexNeuralLab"
OUT = ROOT / "intent-repair-v2"
SEED = 1731


def verify_digest(path, expected):
    with path.open("rb") as stream:
        if hashlib.file_digest(stream, "sha256").hexdigest() != expected:
            raise ValueError(f"changed identity of {path.name}")


def main():
    # The supervised CLI owns and times the entire worker tree. Inadvertent
    # direct invocation exits before importing Torch or loading weights.
    import psutil
    parent = psutil.Process().parent()
    # On Windows the venv redirector can sit between the native supervisor
    # and the base interpreter. Admit only that exact local redirector.
    launcher = ROOT / "venv/Scripts/python.exe"
    if parent is not None and Path(parent.exe()).resolve() == launcher.resolve():
        parent = parent.parent()
    if parent is None or parent.name().lower() != "reflexcore.exe" or sys.stdin.isatty():
        raise SystemExit("use the managed neural-campaign fit command")
    packet = json.loads(sys.stdin.buffer.readline(1024))
    if packet.get("schema") != "reflex.managed.fit.v2" or packet["mode"] not in ("diagnostic","a"):
        raise ValueError("missing managed launch")
    mode = packet["mode"]
    steps = 4 if mode == "diagnostic" else 16
    micro = 1
    recipe = packet["recipe"]
    if len(recipe) != 64:
        raise ValueError("invalid recipe")
    # Reserve room for the largest local export plus the previous checkpoint.
    growth = 640 * 1024**2
    if shutil.disk_usage(ROOT).free < 12*1024**3 + growth:
        raise ValueError("free disk below campaign floor")
    retained = 0
    for directory, folders, files in os.walk(ROOT, onerror=lambda e: (_ for _ in ()).throw(e)):
        for name in folders:
            entry = Path(directory) / name
            if entry.is_symlink() or entry.is_junction():
                raise ValueError("unaccounted redirected lab directory")
        for name in files:
            retained += (Path(directory) / name).stat().st_size
        if retained + growth > 16*1024**3:
            raise ValueError("lab retention allowance exhausted")
    import torch
    from transformers import AutoModelForCausalLM, AutoTokenizer
    torch.use_deterministic_algorithms(True)
    torch.manual_seed(SEED)
    torch.set_num_threads(2)
    torch.set_num_interop_threads(1)
    # Exercise the actual CPU dtype and backward path before reading model weights.
    probe = torch.ones((16,16),dtype=torch.bfloat16,requires_grad=True)
    (probe @ probe.T).float().sum().backward()
    if not torch.isfinite(probe.grad).all() or not probe.grad.any():
        raise ValueError("BF16 CPU backward kernel unavailable")
    base_path = ROOT / "smol" / BASE_REV
    manifest = json.loads((base_path / "manifest.json").read_text())
    if manifest["revision"] != BASE_REV or manifest["files"]["model.safetensors"] != WEIGHTS:
        raise ValueError("base identity")
    for name, required in {
        "tokenizer.json":"9ca9acddb6525a194ec8ac7a87f24fbba7232a9a15ffa1af0c1224fcd888e47c",
        "tokenizer_config.json":"4ec77d44f62efeb38d7e044a1db318f6a939438425312dfa333b8382dbad98df",
        "config.json":"8eb740e8bbe4cff95ea7b4588d17a2432deb16e8075bc5828ff7ba9be94d982a",
    }.items():
        if manifest["files"].get(name) != required:
            raise ValueError("unrecognized base or tokenizer configuration")
    for name, sha in manifest["files"].items():
        if Path(name).name != name:
            raise ValueError("invalid manifest path")
        verify_digest(base_path / name, sha)
    tokenizer = AutoTokenizer.from_pretrained(base_path, local_files_only=True)
    model = AutoModelForCausalLM.from_pretrained(base_path, local_files_only=True, dtype=torch.bfloat16)
    model.eval().requires_grad_(False)
    linear = model.model.layers[-1].mlp.down_proj

    class Adapter(torch.nn.Module):
        def __init__(self):
            super().__init__()
            self.base = linear
            self.down = torch.nn.Linear(linear.in_features, 8, bias=False)
            self.up = torch.nn.Linear(8, linear.out_features, bias=False)
            torch.nn.init.zeros_(self.up.weight)

        def forward(self, x):
            return self.base(x) + self.up(self.down(x.float())).to(x.dtype)

    adapter = Adapter()
    model.model.layers[-1].mlp.down_proj = adapter
    parameters = [adapter.down.weight, adapter.up.weight]
    assert {id(p) for p in parameters} == {id(p) for p in model.parameters() if p.requires_grad}
    versions = [(p,p._version) for p in model.parameters() if not p.requires_grad]
    optimizer = torch.optim.AdamW(parameters, lr=0.001)
    rows = list(balanced_epoch(corpus()["train"], SEED))
    OUT.mkdir(exist_ok=True)
    path = OUT / f"{mode}-{recipe}.json"
    completed = tokens = 0
    saved = checkpoint.read(torch,path,recipe)
    if saved is not None:
        if saved["recipe"] != recipe or saved["seed"] != SEED or not 0 <= saved["step"] <= steps:
            raise ValueError("checkpoint incompatible")
        completed, tokens = saved["step"], saved["tokens"]
        with torch.no_grad():
            for parameter, tensor in zip(parameters,saved["parameters"],strict=True):
                if tensor.shape != parameter.shape or not torch.isfinite(tensor).all():
                    raise ValueError("checkpoint tensor incompatible")
                parameter.copy_(tensor)
        optimizer.load_state_dict(saved["optimizer"])
        torch.set_rng_state(saved["rng"])
    for step in range(completed,steps):
        optimizer.zero_grad(set_to_none=True)
        loss_sum = 0.0
        for index in range(micro):
            ids, labels = supervised(tokenizer,rows[step*micro+index])
            # Only assistant positions contribute gradients. The predecessor
            # logits predict those tokens exactly once, including the final EOS.
            prefix = next(i for i,value in enumerate(labels) if value != -100)
            answer = torch.tensor(ids[prefix:])
            logits = model(input_ids=torch.tensor([ids]),logits_to_keep=len(answer)+1,
                           use_cache=False).logits[0,:-1].float()
            loss = torch.nn.functional.cross_entropy(logits,answer)
            if not torch.isfinite(loss):
                raise ValueError("nonfinite loss")
            (loss/micro).backward()
            tokens += len(ids)
            loss_sum += float(loss.detach())/micro
        norm = sum(float(p.grad.norm()) for p in parameters)
        if not math.isfinite(norm) or norm <= 0:
            raise ValueError("invalid adapter gradients")
        optimizer.step()
        state = {"recipe":recipe,"seed":SEED,"step":step+1,"tokens":tokens,
                 "rng":torch.get_rng_state(),"optimizer":optimizer.state_dict(),
                 "parameters":[p.detach() for p in parameters]}
        checkpoint.save(torch,path,state)
        print(json.dumps({"step":step+1,"loss":loss_sum,"grad_norm":norm,"training_tokens":tokens}),flush=True)
    if any(p._version != version for p,version in versions):
        raise ValueError("frozen tensor changed")
    # Standard merged state dict may be exported to GGUF with the pinned converter.
    # Accumulate the update in FP32, then explicitly round the merged layer to BF16.
    if mode == "a":
        merged = OUT / f"merged-{recipe}"
        stage = Path(tempfile.mkdtemp(prefix="export-stage-",dir=OUT))
        with torch.no_grad():
            linear.weight.copy_(linear.weight.float().addmm(adapter.up.weight,adapter.down.weight))
        model.model.layers[-1].mlp.down_proj = linear
        model.save_pretrained(stage, safe_serialization=True)
        tokenizer.save_pretrained(stage)
        if merged.exists():
            raise ValueError("existing export preserved")
        stage.rename(merged)
    print(json.dumps({"complete":True,"mode":mode,"resumed_at":completed,"steps":steps,
                      "microbatches":steps*micro,"training_tokens":tokens,"base_revision":BASE_REV}),flush=True)


if __name__ == "__main__":
    main()
