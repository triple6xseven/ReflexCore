"""Compare greedy constrained HF predictions with the native export on six development requests."""
import json
import os
from pathlib import Path
import sys
import psutil

root = Path(os.environ["LOCALAPPDATA"]) / "ReflexNeuralLab"
parent = psutil.Process().parent()
if parent and Path(parent.exe()).resolve() == (root/"venv/Scripts/python.exe").resolve():
    parent = parent.parent()
if not parent or parent.name().lower() != "reflexcore.exe" or sys.stdin.isatty():
    raise SystemExit("use neural-campaign fit reference")
packet = json.loads(sys.stdin.buffer.readline(1024))
recipe = packet["fit_recipe"]
if packet["mode"] != "reference" or len(recipe) != 64 or any(c not in "0123456789abcdef" for c in recipe):
    raise ValueError("unrecognized reference recipe")

import torch
from transformers import AutoModelForCausalLM, AutoTokenizer

torch.set_num_threads(2)
torch.set_num_interop_threads(1)
base = root / "smol/12fd25f77366fa6b3b4b768ec3050bf629380bac"
tok = AutoTokenizer.from_pretrained(base, local_files_only=True)
model = AutoModelForCausalLM.from_pretrained(root/"intent-repair-v2"/f"merged-{recipe}", local_files_only=True, torch_dtype=torch.bfloat16).eval()
policy = Path(__file__).with_name("policy.txt").read_text(encoding="utf-8").strip()
# The native byte grammar permits every valid tokenization, including short prefixes.
targets = [json.dumps({"intent": v}, separators=(",",":")) for v in ("inspect","copy","refuse")]
prefixes = {v[:i] for v in targets for i in range(len(v)+1)}
pieces = {k:v for v,k in tok.get_vocab().items() if v and any(v in t for t in targets)}
edges = {p:[k for k,v in pieces.items() if p+v in prefixes] for p in prefixes}
for t in targets:
    edges[t] = [tok.eos_token_id]
requests = ("Is the original identical to the expected version?", "I need a working twin kept separately.", "Quote the entire file.", "Проверь, совпадает ли оригинал с образцом.", "Оригинал не трогай. Предложи отдельную копию.", "Замени текст оригинала.")
with torch.inference_mode():
    for index, phrase in enumerate(requests):
        prompt = tok.apply_chat_template([{"role":"system","content":policy},{"role":"user","content":phrase}], tokenize=True, add_generation_prompt=True)
        def permitted(_, generated):
            suffix = generated.tolist()[len(prompt):]
            return edges["".join(pieces[k] for k in suffix)]
        ids = torch.tensor([prompt])
        result = model.generate(ids, attention_mask=torch.ones_like(ids), prefix_allowed_tokens_fn=permitted, do_sample=False, max_new_tokens=16, pad_token_id=tok.eos_token_id)[0,len(prompt):].tolist()
        assert result[-1] == tok.eos_token_id and tok.decode(result[:-1]) in targets
        print(json.dumps({"index":index,"choice":json.loads(tok.decode(result[:-1]))["intent"],"tokens":result,"stop":"eos","prompt_tokens":len(prompt)}),flush=True)
