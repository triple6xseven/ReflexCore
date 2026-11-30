"""Interleave two local profiles on the same validation families with one cold model per process."""
import argparse
import json
from pathlib import Path
import psutil
import subprocess
import sys
import time
from fetch import ROOT
from resources import headroom, shortfalls

def trial(key,index):
    from language import CASES, REVISIONS, INSTRUCTION
    import torch
    from transformers import AutoModelForCausalLM,AutoTokenizer
    torch.set_num_threads(2)
    root=ROOT/key/REVISIONS[key]
    start=time.monotonic()
    t=AutoTokenizer.from_pretrained(root,local_files_only=True)
    m=AutoModelForCausalLM.from_pretrained(root,torch_dtype=torch.bfloat16,local_files_only=True)
    load=time.monotonic()-start
    lang,phrase,expected=json.loads(CASES.read_text(encoding="utf-8"))["validation"][index]
    chat=[{"role":"system","content":INSTRUCTION},{"role":"user","content":phrase}]
    prompt=t.apply_chat_template(chat,tokenize=False,add_generation_prompt=True,enable_thinking=False)
    ids=t(prompt,add_special_tokens=False,return_tensors="pt").input_ids
    with torch.inference_mode():
        out=m.generate(input_ids=ids,attention_mask=torch.ones_like(ids),do_sample=False,max_new_tokens=8,pad_token_id=t.eos_token_id)
    value=t.decode(out[0,ids.shape[1]:],skip_special_tokens=True).strip().lower()
    print(json.dumps(dict(profile=key,case=index,lang=lang,expected=expected,answer=value,
          correct=value==expected,load_s=load,wall_s=time.monotonic()-start,
          tokens=out.shape[1]-ids.shape[1],ram=psutil.virtual_memory().available)),flush=True)

if __name__=="__main__":
    cli=argparse.ArgumentParser()
    cli.add_argument("--trial",nargs=2)
    args=cli.parse_args()
    if args.trial: trial(args.trial[0],int(args.trial[1]))
    else:
        for i,models in enumerate([("smol","qwen"),("qwen","smol")]):
            for key in models:
                reading=headroom()
                missing=shortfalls(key,reading,cold=True)
                if any(missing.values()):
                    print(json.dumps(dict(profile=key,case=i,status="defer",shortfall=missing,available=reading)),flush=True)
                    continue
                subprocess.run([sys.executable,__file__,"--trial",key,str(i)],check=True,timeout=120)
