"""Run one native Focused fixture against a disposable loopback Ollama instance."""
import argparse
import http.client
import json
import os
from pathlib import Path
import runpy
import socket
import subprocess
import tempfile
import time
import shutil
import psutil

ROOT = Path(os.environ["LOCALAPPDATA"]) / "ReflexNeuralLab"


def run(repo):
    harness = runpy.run_path(str(repo / "tasks/Test-FocusedReasoning.py"))
    with socket.socket() as sock:
        sock.bind(("127.0.0.1",0))
        port=sock.getsockname()[1]
    with tempfile.TemporaryDirectory(dir=ROOT) as temp:
        private = Path(temp)
        host = f"127.0.0.1:{port}"
        env = dict(os.environ, OLLAMA_HOST=host, OLLAMA_MODELS=str(private/"models"), OLLAMA_NUM_PARALLEL="1",
                   OLLAMA_CONTEXT_LENGTH="1024", OLLAMA_NO_CLOUD="1", CUDA_VISIBLE_DEVICES="-1",
                   GGML_VK_VISIBLE_DEVICES="-1", OLLAMA_VULKAN="0")
        with (private/"server.log").open("wb") as log:
            server = subprocess.Popen(["ollama","serve"],env=env,stdout=log,stderr=log,
                                      creationflags=subprocess.CREATE_NO_WINDOW)
            try:
                for _ in range(80):
                    if server.poll() is not None: raise RuntimeError("owned server exited")
                    try:
                        with socket.create_connection(("127.0.0.1",port),.2): break
                    except OSError: time.sleep(.1)
                pid = psutil.Process(server.pid)
                assert any(c.laddr.port==port and c.status=="LISTEN" for c in pid.net_connections("tcp"))
                probe=http.client.HTTPConnection("127.0.0.1",port,timeout=120)
                try:
                    probe.request("GET","/api/version")
                    assert probe.getresponse().status==200
                finally:
                    probe.close()
                model = "reflex-smol:pilot"
                import hashlib
                digest="2e8040ceae7815abe0dcb3540b9995eaa1fa0d2ca9e797d0a635ae4433c68c2d"
                artifact=ROOT/"smol-q4.gguf"
                with artifact.open("rb") as stream:
                    assert hashlib.file_digest(stream,"sha256").hexdigest()==digest
                blobs=private/"models"/"blobs"
                blobs.mkdir(parents=True,exist_ok=True)
                os.link(artifact,blobs/("sha256-"+digest))
                client=http.client.HTTPConnection("127.0.0.1",port,timeout=45)
                try:
                    client.request("POST","/api/create",json.dumps({"model":model,"files":{"model.gguf":"sha256:"+digest},
                                   "parameters":{"num_ctx":1024},"stream":False}),{"Content-Type":"application/json"})
                    reply=client.getresponse()
                    result=reply.read(8192)
                    if reply.status != 200: raise RuntimeError((reply.status,result))
                finally:
                    client.close()
                assert server.poll() is None
                os.environ.update(REFLEXCORE_FOCUSED_TRANSPORT="native", REFLEXCORE_NATIVE_OLLAMA_PORT=str(port))
                fixture = private/"fixture"
                (fixture/"tools").mkdir(parents=True)
                shutil.copyfile(repo/"tools/ReflexCore-Fixture.ps1",fixture/"tools/ReflexCore-Fixture.ps1")
                report,workers,metrics = harness["run"](fixture, ["focused","example-copy","--model",model,"--refresh"])
                print(json.dumps({"provider":report["provider"],"status":report["status"],"semantic_choice":report["semantic_choice"],
                      "authority":report["authority"],"foreground_preserved":report["foreground_preserved"],
                      "usage":report["usage"],"workers":workers,**metrics}),flush=True)
                assert report["provider"]["generation_requested"] is True and report["provider"]["reported_output_tokens"]
                if (report["status"],report["semantic_choice"],report["authority"],report["foreground_preserved"]) != (
                    "proposed","copy","inspection_only",True):
                    raise RuntimeError("live Focused semantic/authority regression")
                if report["usage"]["model_calls"] != 1 or report["usage"]["refreshes_started"] > 1:
                    raise RuntimeError("Focused request budget exceeded")
            finally:
                if server.poll() is None:
                    children=psutil.Process(server.pid).children(recursive=True)
                    server.terminate()
                    server.wait(timeout=10)
                    for child in children:
                        try: child.terminate()
                        except psutil.NoSuchProcess: pass
                    psutil.wait_procs(children,timeout=5)

if __name__=="__main__":
    cli=argparse.ArgumentParser()
    cli.add_argument("repo",type=Path)
    run(cli.parse_args().repo)
