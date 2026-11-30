"""Serial bounded CPU pilot. Each invocation handles one model / experiment arm."""
import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import time

import psutil
import torch
from safetensors.torch import save_file
from adapter import read_adapter
from transformers import AutoModelForCausalLM, AutoTokenizer, __version__
from fetch import ROOT, REVISIONS, WEIGHTS
from resources import check

CASES = Path(__file__).with_name("cases.json")
TRAIN = Path(__file__).with_name("train-v1.json")
INSTRUCTION = "Classify the request. Output one word: inspect for a comparison of the original, copy for a separate copy proposal, refuse for unsupported, mixed, negated or ambiguous requests."


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


class LowRank(torch.nn.Module):
    def __init__(self, base):
        super().__init__()
        self.base = base
        self.down = torch.nn.Linear(base.in_features, 4, bias=False)
        self.up = torch.nn.Linear(4, base.out_features, bias=False)
        torch.nn.init.zeros_(self.up.weight)

    def forward(self, x):
        return self.base(x) + self.up(self.down(x.float())).to(x.dtype)


def run(key, tune, train_only=False):
    start = time.monotonic()
    check(key,cold=True)
    torch.manual_seed(42)
    torch.set_num_threads(2)
    root = ROOT / key / REVISIONS[key]
    manifest = json.loads((root / "manifest.json").read_text())
    if manifest["revision"] != REVISIONS[key] or manifest["files"].get("model.safetensors") != WEIGHTS[key]:
        raise ValueError("unexpected base model")
    for name, sha in manifest["files"].items():
        if digest(root / name) != sha:
            raise ValueError("model or template identity mismatch")
    tokenizer = AutoTokenizer.from_pretrained(root, local_files_only=True)
    model = AutoModelForCausalLM.from_pretrained(root, local_files_only=True, torch_dtype=torch.bfloat16)
    model.eval()
    total = sum(p.numel() for p in model.parameters())
    def inputs(text):
        chat = [{"role":"system","content":INSTRUCTION},{"role":"user","content":text}]
        prompt = tokenizer.apply_chat_template(chat, tokenize=False, add_generation_prompt=True, enable_thinking=False)
        return tokenizer(prompt, add_special_tokens=False, return_tensors="pt").input_ids

    def guard():
        check(key,cold=False)
        if time.monotonic()-start > 900:
            raise RuntimeError("experimental pilot time or RAM floor")

    checkpoint = None
    trainable = 0
    if tune:
        assert key == "smol"
        model.requires_grad_(False)
        mlp = model.model.layers[-1].mlp
        adapter = LowRank(mlp.down_proj)
        mlp.down_proj = adapter
        params = dict((n,p) for n,p in model.named_parameters() if p.requires_grad)
        trainable = sum(p.numel() for p in params.values())
        optimizer = torch.optim.AdamW(params.values(), lr=0.003)
        training = json.loads(TRAIN.read_text(encoding="utf-8"))
        for step in range(24):
            guard()
            _, text, label = training[step % len(training)]
            prefix = inputs(text)
            target = tokenizer(label,add_special_tokens=False,return_tensors="pt").input_ids
            ids = torch.cat((prefix,target),dim=1)
            labels = ids.clone()
            labels[:,:prefix.shape[1]] = -100
            optimizer.zero_grad()
            loss = model(input_ids=ids,labels=labels,use_cache=False).loss
            loss.backward()
            optimizer.step()
        import tempfile
        outdir=ROOT/"candidates"
        outdir.mkdir(exist_ok=True)
        with tempfile.NamedTemporaryFile(dir=outdir,suffix=".partial",delete=False) as pending:
            tmp=Path(pending.name)
        save_file({n:p.detach().contiguous() for n,p in params.items()},str(tmp),
                  metadata={"base":manifest["files"]["model.safetensors"],"corpus":digest(TRAIN)})
        checkpoint=digest(tmp)
        path=outdir/(checkpoint+".safetensors")
        try:
            try: os.link(tmp,path)
            except FileExistsError: pass
        finally:
            tmp.unlink()
        stored = read_adapter(path,checkpoint,manifest["files"]["model.safetensors"],digest(TRAIN),
                              {n:p.shape for n,p in params.items()})
        with torch.no_grad():
            for n,p in params.items():
                p.copy_(stored[n])
        assert torch.count_nonzero(adapter.up.weight)
    print(json.dumps(dict(profile=key, revision=REVISIONS[key], tuned=tune, total=total,
          trainable=trainable, adapter=checkpoint, training_data=digest(TRAIN), torch=torch.__version__,
          transformers=__version__, setup_training_s=time.monotonic()-start)),flush=True)
    if train_only:
        return
    for lang,text,label in json.loads(CASES.read_text(encoding="utf-8"))["test"]:
        guard()
        ids = inputs(text)
        ts = time.monotonic()
        with torch.inference_mode():
            output = model.generate(input_ids=ids,attention_mask=torch.ones_like(ids),do_sample=False,
                    max_new_tokens=8,pad_token_id=tokenizer.eos_token_id)
        tok = output[0,ids.shape[1]:]
        answer = tokenizer.decode(tok,skip_special_tokens=True).strip().lower()
        print(json.dumps(dict(lang=lang,label=label,answer=answer,correct=answer==label,
                input_tokens=ids.shape[1],output_tokens=len(tok),seconds=time.monotonic()-ts,
                available=psutil.virtual_memory().available,private=psutil.Process().memory_info().private)),flush=True)

if __name__ == "__main__":
    cli=argparse.ArgumentParser()
    cli.add_argument("key",choices=REVISIONS)
    cli.add_argument("--tune",action="store_true")
    cli.add_argument("--train-only",action="store_true",help="Stop after writing the content-addressed candidate, before reading evaluation rows")
    args=cli.parse_args()
    if args.train_only and not args.tune: cli.error("--train-only requires --tune")
    run(args.key,args.tune,args.train_only)
