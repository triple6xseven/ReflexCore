"""Single disposable six-cell overfit run under the native managed worker."""
import hashlib
import json
import math
import os
from pathlib import Path
import shutil
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from contract import POLICY, corpus, supervised
from fit import BASE_REV, ROOT, SEED, WEIGHTS, verify_digest
import checkpoint

OUT = ROOT / "intent-repair-v3"
STEPS = 24


def worker_packet():
    import psutil
    parent = psutil.Process().parent()
    if parent and Path(parent.exe()).resolve() == (ROOT / "venv/Scripts/python.exe").resolve():
        parent = parent.parent()
    if not parent or parent.name().lower() != "reflexcore.exe" or sys.stdin.isatty():
        raise SystemExit("use the managed neural-campaign fit sanity-v3 command")
    packet = json.loads(sys.stdin.buffer.readline(2048))
    if (packet.get("schema") != "reflex.managed.fit.v2" or packet.get("mode") != "sanity-v3"
            or packet["ledger_attempt"] < 1 or len(packet["recipe"]) != 64):
        raise ValueError("unrecognized supervised launch")
    return packet


def emit(packet, **values):
    print(json.dumps({"ledger_attempt": packet["ledger_attempt"], "recipe": packet["recipe"], **values}),
          flush=True)


def main():
    packet = worker_packet()
    growth = 128 * 1024**2
    if shutil.disk_usage(ROOT).free < 12 * 1024**3 + growth:
        raise ValueError("disk headroom below study floor")
    total = 0
    for folder, dirs, names in os.walk(ROOT, onerror=lambda e: (_ for _ in ()).throw(e)):
        for directory in dirs:
            path = Path(folder) / directory
            if path.is_symlink() or path.is_junction():
                raise ValueError("redirected lab subtree")
        total += sum((Path(folder) / name).stat().st_size for name in names)
        if total + growth > 16 * 1024**3:
            raise ValueError("lab retention cap")
    base = ROOT / "smol" / BASE_REV
    for name, digest in {
        "model.safetensors": WEIGHTS,
        "tokenizer.json": "9ca9acddb6525a194ec8ac7a87f24fbba7232a9a15ffa1af0c1224fcd888e47c",
        "tokenizer_config.json": "4ec77d44f62efeb38d7e044a1db318f6a939438425312dfa333b8382dbad98df",
        "config.json": "8eb740e8bbe4cff95ea7b4588d17a2432deb16e8075bc5828ff7ba9be94d982a",
    }.items():
        verify_digest(base / name, digest)

    import torch
    from transformers import AutoModelForCausalLM, AutoTokenizer
    torch.use_deterministic_algorithms(True)
    torch.manual_seed(SEED)
    torch.set_num_threads(2)
    torch.set_num_interop_threads(1)
    tokenizer = AutoTokenizer.from_pretrained(base, local_files_only=True)
    model = AutoModelForCausalLM.from_pretrained(base, local_files_only=True, dtype=torch.bfloat16)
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
    before_weights = [p.detach().clone() for p in parameters]
    frozen = [(p, p._version) for p in model.parameters() if not p.requires_grad]
    optimizer = torch.optim.AdamW(parameters, lr=0.001)
    # First plain training row in each of the six fixed English/Russian cells.
    cells = {}
    for row in corpus()["train"]:
        cells.setdefault((row["language"], row["label"]), row)
    rows = [cells[key] for key in sorted(cells)]
    assert len(rows) == 6
    samples = []
    for row in rows:
        ids, labels = supervised(tokenizer, row)
        prompt_length = next(i for i, label in enumerate(labels) if label != -100)
        if not 0 < prompt_length < len(ids) or ids[-1] != tokenizer.eos_token_id or prompt_length + 16 > 256:
            raise ValueError("invalid pinned prompt or target boundary")
        row_id = hashlib.sha256(json.dumps(row, sort_keys=True, ensure_ascii=False).encode()).hexdigest()
        samples.append((row, row_id, ids, prompt_length))
    answers = {json.dumps({"intent": label}, separators=(",", ":")): label for label in ("inspect", "copy", "refuse")}
    prefixes = {text[:i] for text in answers for i in range(len(text)+1)}
    pieces = {idx: text for text, idx in tokenizer.get_vocab().items() if text and any(text in a for a in answers)}
    edges = {prefix: [idx for idx, text in pieces.items() if prefix + text in prefixes] for prefix in prefixes}
    for answer in answers:
        edges[answer] = [tokenizer.eos_token_id]

    def target_loss(ids, prefix):
        target = torch.tensor(ids[prefix:])
        logits = model(input_ids=torch.tensor([ids]), logits_to_keep=len(target)+1, use_cache=False).logits[0, :-1].float()
        value = torch.nn.functional.cross_entropy(logits, target, reduction="sum")
        if not torch.isfinite(value):
            raise ValueError("nonfinite target loss")
        return value

    def assess(phase):
        correct = 0
        target_tokens = 0
        total_loss = 0.0
        with torch.inference_mode():
            for row, row_id, ids, prefix in samples:
                def permitted(_, generated):
                    return edges["".join(pieces[i] for i in generated.tolist()[prefix:])]
                prompt = torch.tensor([ids[:prefix]])
                generated = model.generate(prompt, attention_mask=torch.ones_like(prompt), prefix_allowed_tokens_fn=permitted,
                                           do_sample=False, max_new_tokens=16, pad_token_id=tokenizer.eos_token_id)[0, prefix:].tolist()
                choice = answers.get(tokenizer.decode(generated[:-1])) if generated and generated[-1] == tokenizer.eos_token_id else None
                loss = float(target_loss(ids, prefix))
                correct += choice == row["label"]
                target_tokens += len(ids) - prefix
                total_loss += loss
                emit(packet, phase=phase, row_id=row_id, language=row["language"], expected=row["label"], choice=choice,
                     generated_tokens=len(generated), target_tokens=len(ids)-prefix, target_loss_sum=loss)
        return correct, total_loss / target_tokens

    OUT.mkdir(exist_ok=True)
    path = OUT / f"sanity-{packet['recipe']}.json"
    if path.exists():
        raise ValueError("existing sanity checkpoint will be preserved")
    before_correct, before_loss = assess("before")
    tokens = target_tokens = 0
    for step in range(STEPS):
        _, _, ids, prefix = samples[step % len(samples)]
        target_count = len(ids) - prefix
        optimizer.zero_grad(set_to_none=True)
        loss = target_loss(ids, prefix) / target_count
        loss.backward()
        gradient_norm = sum(float(p.grad.norm()) for p in parameters)
        if not math.isfinite(gradient_norm) or gradient_norm <= 0:
            raise ValueError("adapter gradients unavailable")
        optimizer.step()
        tokens += len(ids)
        target_tokens += target_count
        checkpoint.save(torch, path, {
            "recipe":packet["recipe"], "seed":SEED, "step":step+1, "tokens":tokens, "target_tokens":target_tokens,
            "rng":torch.get_rng_state(), "optimizer":optimizer.state_dict(), "parameters":[p.detach() for p in parameters],
        })
        emit(packet, phase="training", updates=step+1, microbatches=step+1, target_tokens=target_tokens, total_tokens=tokens)
    if any(p._version != version for p, version in frozen) or not all(
        torch.isfinite(p).all() and not torch.equal(p, before) for p, before in zip(parameters, before_weights)
    ):
        raise ValueError("base modified or adapter did not learn")
    restored = checkpoint.read(torch, path, packet["recipe"])
    if restored["step"] != STEPS or not all(torch.equal(p, saved) for p, saved in zip(parameters, restored["parameters"])):
        raise ValueError("checkpoint failed independent reopen")
    after_correct, after_loss = assess("after")
    passed = after_correct >= 5 and after_correct > before_correct and after_loss <= before_loss * 0.9
    emit(packet, phase="sanity_result", passed=passed, before_correct=before_correct, after_correct=after_correct,
         before_loss=before_loss, after_loss=after_loss, distinct_rows=6, study_generations=12, standalone_forwards=12,
         updates=STEPS, microbatches=STEPS, target_tokens=target_tokens, total_tokens=tokens,
         checkpoint=json.loads(path.read_bytes())["sha256"], torch_version=torch.__version__)


if __name__ == "__main__":
    main()
