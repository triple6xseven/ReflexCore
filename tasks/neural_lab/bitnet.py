"""Bounded evaluation using the pinned Windows BitNet CPU build and I2_S artifact."""
import json
import os
from pathlib import Path
import subprocess
import time
import hashlib
from fetch import ROOT

def main():
    model=ROOT/"bitnet.i2_s.gguf"
    with model.open("rb") as f:
        assert hashlib.file_digest(f,"sha256").hexdigest()=="4221b252fdd5fd25e15847adfeb5ee88886506ba50b8a34548374492884c2162"
    binary=ROOT/"bitnet-mingw/bin/llama-cli.exe"
    with binary.open("rb") as stream:
        if hashlib.file_digest(stream,"sha256").hexdigest()!="421908427173f575b6e6f2cfbdab2672c3b4424f035afef6b3b110229f27dc58":
            raise ValueError("unapproved BitNet build")
    env=dict(os.environ)
    env["PATH"]=str(ROOT/"llvm/clang/win/x86_64/x86_64-w64-mingw32/bin")+os.pathsep+str(ROOT/"llvm/clang/win/x86_64/bin")+os.pathsep+env["PATH"]
    system="Classify the request. Output one word: inspect for a comparison of the original, copy for a separate copy proposal, refuse for unsupported, mixed, negated or ambiguous requests."
    rows=json.loads(Path(__file__).with_name("cases.json").read_text(encoding="utf-8"))["test"]
    for i in [0,1,2,4,5,6]:
        lang,text,label=rows[i]
        start=time.monotonic()
        result=subprocess.run([binary,"-m",model,"-sys",system,"-p",text,"-n","8","-c","256","-t","2","-ngl","0",
                               "--temp","0","--seed","42","--single-turn","--no-display-prompt","--no-warmup"],
                              stdin=subprocess.DEVNULL,capture_output=True,env=env,timeout=90,creationflags=subprocess.CREATE_NO_WINDOW)
        raw=result.stdout.decode("utf-8",errors="replace")
        print(json.dumps({"case":i,"lang":lang,"expected":label,"wall":time.monotonic()-start,
                          "returncode":result.returncode,"console":raw[-1500:],"error":result.stderr.decode(errors="replace")[-600:]}),flush=True)
        if result.returncode:break
if __name__=="__main__":main()
