"""SmolLM2 b7999 CPU compression comparison with separately generated importance matrices."""
import json
import os
from pathlib import Path
import subprocess
import time
import hashlib

ROOT=Path(os.environ["LOCALAPPDATA"])/"ReflexNeuralLab"
BIN=ROOT/"llama-b7999"
DATA=json.loads(Path(__file__).with_name("cases.json").read_text(encoding="utf-8"))
BACKENDS={
    "llama-completion":"2073a0c9fbd6418d7b9d2faf56173ec1f9535d80d919ac72d7cdf7900a97707b",
    "llama-imatrix":"af0a5c9d7a6f5071066da822599dfb54e15b3a10a89665da1d24095022b49f15",
    "llama-quantize":"774d44ec59e71add37f873fc26fb1d3e1e8aa9f32e2a34ea6a278f768e3e4b99",
}


def invoke(name,args,seconds):
    executable=BIN/(name+".exe")
    with executable.open("rb") as stream:
        if hashlib.file_digest(stream,"sha256").hexdigest()!=BACKENDS[name]:
            raise ValueError("unapproved backend build")
    start=time.monotonic()
    p=subprocess.run([str(executable),*map(str,args)],capture_output=True,timeout=seconds,
                     creationflags=subprocess.CREATE_NO_WINDOW)
    if p.returncode: raise RuntimeError(p.stderr.decode(errors="replace")[-1400:])
    return p.stdout.decode("utf-8",errors="strict"),time.monotonic()-start


def main():
    src=ROOT/"smol-f16.gguf"
    with src.open("rb") as stream:
        assert hashlib.file_digest(stream,"sha256").hexdigest()=="f535f83ec568d040f88ddc04a199fa6da90923bbb41d4dcaed02caa924d6ef57"
    artifacts=[("f16",src)]
    for name,corpus in [("generic","Warm light fell on the garden. A stream ran across the valley. "),
                        ("task"," ".join(row[1] for row in DATA["train"]))]:
        txt=ROOT/(name+".txt")
        txt.write_text((corpus+" ")*32,encoding="utf-8")
        matrix=ROOT/(name+".imatrix")
        invoke("llama-imatrix",["-m",src,"-f",txt,"-o",matrix,"-c",64,"-t",2,"-ngl",0,"--chunks",2],120)
        out=ROOT/(name+"-q4.gguf")
        invoke("llama-quantize",["--imatrix",matrix,src,out,"Q4_K_M",2],120)
        artifacts.append((name,out))
    for lang,text,answer in DATA["test"]:
        for name,model in artifacts:
            prompt="<|im_start|>system\nClassify the request. Output one word: inspect for a comparison of the original, copy for a separate copy proposal, refuse for unsupported, mixed, negated or ambiguous requests.<|im_end|>\n<|im_start|>user\n"+text+"<|im_end|>\n<|im_start|>assistant\n"
            raw,dt=invoke("llama-completion",["-m",model,"-p",prompt,"-n",8,"-c",256,"-t",2,"-ngl",0,"--temp",0,"--seed",42,"--no-display-prompt","--no-conversation","--no-warmup"],60)
            result=raw.strip().removesuffix("[end of text]").strip().lower()
            print(json.dumps(dict(profile=name,bytes=model.stat().st_size,lang=lang,expected=answer,
                                  answer=result,correct=result==answer,wall_s=dt)),flush=True)


if __name__=="__main__": main()
