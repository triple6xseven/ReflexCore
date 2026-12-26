"""Branch-only test of serial verified Media Hunter preview bursts on hosted Windows."""
import argparse
import base64
from collections import Counter
from contextlib import contextmanager
import ctypes
from ctypes import wintypes
import hashlib
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import math
import os
import platform
from pathlib import Path
import runpy
import shutil
import stat
import statistics
import struct
import subprocess
import tempfile
from threading import Thread
from time import perf_counter
from types import SimpleNamespace

BASE="7279fb3d251c72a389ce2d57b7fe0a24558c3959"
LIMIT=40*1024

def require(ok,message):
    if not ok: raise RuntimeError(message)

def sha(data): return hashlib.sha256(data).hexdigest()

def fixture_cases(repo):
    fixture=SimpleNamespace(**runpy.run_path(str(repo/"tasks/Test-BrowserMediaRecovery.py")))
    fixtures=[]
    for i,(w,h,color) in enumerate(((64,32,(230,40,35)),(64,32,(15,60,200,127)),(320,200,(22,180,90)),
            (800,600,(90,22,180)),(1920,1080,(165,80,40,200)),(3840,2160,(19,47,211,255)))):
        name=f"case-{i}.png";a=color[3] if len(color)==4 else 255
        expected=bytes([*((v*a+127)//255 for v in reversed(color[:3])),a])
        fixtures.append(dict(name=name,width=w,height=h,source=fixture.png(color,w,h),pixel=expected))
    fixtures.extend([dict(name="case-6.jpg",width=64,height=32,source=fixture.jpeg_sample(),pixel=None),
        dict(name="case-7.webp",width=64,height=32,source=base64.b64decode(
        "UklGRkwAAABXRUJQVlA4IEAAAACQAwCdASpAACAAPm02mEikIyKhJAgAgA2JZwB2APwAAEEaSMNAAP"
        "6uF//+IZ6PUvD///OwWqs32v9YQcI4AAAA"),pixel=None)])
    return fixtures

def request(row): return {k:row[k] for k in ("id","name","bytes","width","height")}

def line(value): return json.dumps(value,ensure_ascii=True,separators=(",",":")).encode()+b"\n"

def frame(value):
    data=line(value);return struct.pack("<I",len(data))+data

def exact(stream,n):
    out=bytearray()
    while len(out)<n:
        piece=stream.read(n-len(out))
        require(piece,"Unexpected preview pipe EOF")
        out.extend(piece)
    return bytes(out)

def decode(stream):
    n,=struct.unpack("<I",exact(stream,4));require(0<n<=LIMIT,"Response frame outside limit")
    return json.loads(exact(stream,n))

def verify(reply,selection,case):
    require(set(reply)=={"status","id","width","height","source_width","source_height","pbgra"} and reply["status"]=="preview" and reply["id"]==selection["id"]
            and (reply["source_width"],reply["source_height"])==(case["width"],case["height"]),"Preview identity mismatch")
    w,h=reply["width"],reply["height"]
    expected={"case-0.png":(64,32),"case-1.png":(64,32),"case-2.png":(96,60),"case-3.png":(85,64),"case-4.png":(96,54),"case-5.png":(96,54),"case-6.jpg":(64,32),"case-7.webp":(64,32)}
    require((w,h)==expected[case["name"]],"Exact preview geometry differs")
    pix=base64.b64decode(reply["pbgra"],validate=True);require(len(pix)==w*h*4,"Bad pixel size")
    if case["pixel"] is not None: require(pix==case["pixel"]*(w*h),"Independent PNG pixels differ")
    return sha(pix)

def headroom():
    class Status(ctypes.Structure):
        _fields_=[("length",wintypes.DWORD),("load",wintypes.DWORD)]+[(k,ctypes.c_ulonglong) for k in ("total","available","page_total","page_available","virtual_total","virtual_available","extended")]
    result=Status();result.length=ctypes.sizeof(result)
    q=ctypes.WinDLL("kernel32",use_last_error=True).GlobalMemoryStatusEx;q.argtypes=[ctypes.POINTER(Status)];q.restype=wintypes.BOOL
    require(q(ctypes.byref(result)) and min(result.available,result.page_available)>=512*1024*1024,"Insufficient host headroom")
    return dict(total_physical_bytes=result.total,available_physical_bytes=result.available,available_commit_bytes=result.page_available)

def metric_reader(repo):
    f=SimpleNamespace(**runpy.run_path(str(repo/"tasks/Test-FileIntelligence.py")))
    kernel=ctypes.WinDLL("kernel32",use_last_error=True);psapi=ctypes.WinDLL("psapi",use_last_error=True)
    cycles=kernel.QueryProcessCycleTime;cycles.argtypes=[wintypes.HANDLE,ctypes.POINTER(ctypes.c_ulonglong)];cycles.restype=wintypes.BOOL
    mem=psapi.GetProcessMemoryInfo;mem.argtypes=[wintypes.HANDLE,ctypes.POINTER(f.ProcessMemory),wintypes.DWORD];mem.restype=wintypes.BOOL
    class IO(ctypes.Structure):
        _fields_=[(x,ctypes.c_ulonglong) for x in ("ro","wo","oo","read","write","other")]
    query_io=kernel.GetProcessIoCounters;query_io.argtypes=[wintypes.HANDLE,ctypes.POINTER(IO)];query_io.restype=wintypes.BOOL
    def measure(child):
        start=perf_counter()
        h=wintypes.HANDLE(int(child._handle));v=ctypes.c_ulonglong();m=f.ProcessMemory();m.cb=ctypes.sizeof(m);i=IO()
        require(cycles(h,ctypes.byref(v)) and v.value>0 and mem(h,ctypes.byref(m),m.cb) and query_io(h,ctypes.byref(i)),"Process metrics unavailable")
        result=f.sample_worker(child);require(all(x is not None and x>=0 for x in result.values()),"Invalid CPU/WS")
        return dict(**result,cpu_cycles=v.value,peak_commit_bytes=m.PeakPagefileUsage,read_bytes=i.read,write_bytes=i.write,measurement_ms=(perf_counter()-start)*1000)
    def live(child):
        h=wintypes.HANDLE(int(child._handle));m=f.ProcessMemory();m.cb=ctypes.sizeof(m)
        require(child.poll() is None and mem(h,ctypes.byref(m),m.cb),"Live session metric unavailable")
        return dict(working_set_bytes=m.WorkingSetSize,private_commit_bytes=m.PrivateUsage)
    return measure,live

def combine(samples,elapsed):
    overhead=sum(s["measurement_ms"] for s in samples)
    require(elapsed*1000>=overhead,"Invalid instrumentation timing")
    return dict(processes=len(samples),wall_including_metrics_ms=elapsed*1000,measurement_ms=overhead,elapsed_ms=elapsed*1000-overhead,
        **{k:sum(s[k] for s in samples) for k in ("cpu_cycles","cpu_ms","read_bytes","write_bytes")},
        **{k:max(s[k] for s in samples) for k in ("peak_working_set_bytes","peak_commit_bytes")})

def summary(samples):
    out={}
    for n in sorted({s["count"] for s in samples}):
        pair={}
        for v in (s for s in samples if s["count"]==n):
            p=pair.setdefault(v["pair"],{});require(v["arm"] not in p,"duplicate arm");p[v["arm"]]=v
        require(len(pair)==30 and all(set(p)=={"A","B"} and p["A"]["order"]==p["B"]["order"] for p in pair.values()),"incomplete pairs")
        require(sum(p["A"]["order"]=="AB" for p in pair.values())==15,"unbalanced pairs")
        out[n]={}
        for k in ("elapsed_ms","wall_including_metrics_ms","measurement_ms","cpu_cycles","cpu_ms","peak_working_set_bytes","peak_commit_bytes","read_bytes","write_bytes","processes"):
            vals={a:sorted(p[a][k] for p in pair.values()) for a in "AB"}
            diff=[p["B"][k]-p["A"][k] for p in pair.values()]
            out[n][k]=dict(A=dict(p50=statistics.median(vals["A"]),p95=vals["A"][28]),B=dict(p50=statistics.median(vals["B"]),p95=vals["B"][28]),paired_median=statistics.median(diff),wins=sum(x<0 for x in diff),ties=sum(x==0 for x in diff))
    return out

@contextmanager
def owned_temp():
    root=Path(os.environ["RUNNER_TEMP"]).resolve(strict=True)
    path=Path(tempfile.mkdtemp(prefix="dot-y-burst-",dir=root));identity=path.stat()
    try:
        yield path
    finally:
        # Prefer leaving an isolated runner directory to deleting any changed
        # identity or redirected component. Same rule as native fixture suite.
        require(path.parent==root and path.resolve(strict=True)==path and os.path.samestat(identity,path.stat()),"Scratch identity changed")
        for entry in path.rglob("*"):
            require(not entry.lstat().st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT,"Refusing redirected scratch entry")
        shutil.rmtree(path);require(not path.exists(),"Scratch cleanup failed")

def run(repo,exe,report_path):
    require(os.name=="nt" and os.environ.get("RUNNER_ENVIRONMENT")=="github-hosted" and os.environ.get("GITHUB_REPOSITORY")=="triple6xseven/ReflexCore","Hosted Windows only")
    cases=fixture_cases(repo);measure,live=metric_reader(repo);calls=Counter();samples=[]
    report=dict(schema="dot-y.media-burst.v1",status="running",base=BASE,head=os.environ["GITHUB_SHA"],binary_sha256=sha(exe.read_bytes()),host=dict(os=platform.platform(),processor=platform.processor(),logical_cpus=os.cpu_count(),python=platform.python_version(),image_os=os.environ.get("ImageOS"),image_version=os.environ.get("ImageVersion")),
        compiler=subprocess.check_output(["rustc","-vV"],cwd=repo).decode().strip(),cargo_lock_sha256=sha((repo/"Cargo.lock").read_bytes()),fixture=[dict(name=c["name"],sha256=sha(c["source"]),width=c["width"],height=c["height"]) for c in cases],samples=samples,headroom_before=headroom())
    def save(): report_path.write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
    save();stage="admission"
    try:
        # Using the provider-owned disposable runner root, no user directory.
        with owned_temp() as work:
            profile=work/"profile";folder=work/"files";profile.mkdir();folder.mkdir()
            env=dict(os.environ,LOCALAPPDATA=str(profile),APPDATA=str(profile),TEMP=str(work),TMP=str(work),REFLEXCORE_FILE_INTELLIGENCE_DISABLED="1")
            env.pop("REFLEXCORE_QUEUE_MANIFEST",None)
            opt=dict(cwd=work,env=env,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,creationflags=subprocess.CREATE_NO_WINDOW)
            sources={"/"+c["name"]:c["source"] for c in cases}
            class Handler(BaseHTTPRequestHandler):
                def log_message(self,*_): pass
                def do_GET(self):
                    if self.path not in sources or "Cookie" in self.headers or "Authorization" in self.headers:
                        self.send_error(403);return
                    calls[self.path]+=1;data=sources[self.path]
                    self.send_response(200);self.send_header("Content-Type",{".png":"image/png",".jpg":"image/jpeg",".webp":"image/webp"}[Path(self.path).suffix]);self.send_header("Content-Length",str(len(data)));self.end_headers();self.wfile.write(data)
            def invoke(command,payload=None,metrics=False):
                with subprocess.Popen([str(exe),"browser",command],**opt) as child:
                    try:
                        raw,err=child.communicate(line(payload) if payload is not None else b"",timeout=35)
                        require(child.returncode==0 and not err,"Native child failed")
                        return json.loads(raw) if raw else None,measure(child) if metrics else None
                    finally:
                        if child.poll() is None:child.kill();child.wait(timeout=5)
            with HTTPServer(("127.0.0.1",0),Handler) as server:
                thread=Thread(target=server.serve_forever,daemon=True);thread.start()
                try:
                    for c in cases:
                        value,_=invoke("queue-png",dict(url=f"http://127.0.0.1:{server.server_port}/{c['name']}",output=str(folder/c["name"]),width=c["width"],height=c["height"]))
                        require(value["status"]=="ok","Enqueue failed")
                    value,_=invoke("run-media");require(value is None,"Unexpected run-media output")
                finally:server.shutdown();thread.join(timeout=3)
            require(calls==Counter({"/"+c["name"]:1 for c in cases}),"Unexpected HTTP requests")
            state,_=invoke("media-status");require(state["status"]=="ok" and len(state["jobs"])==8 and len({j["id"] for j in state["jobs"]})==8,"Wrong queue state")
            selections=[]
            for c in cases:
                matches=[x for x in state["jobs"] if x["name"]==c["name"] and x["status"]=="verified"]
                require(len(matches)==1 and (folder/c["name"]).read_bytes()==c["source"] and (matches[0]["width"],matches[0]["height"],matches[0]["bytes"])==(c["width"],c["height"],len(c["source"])),"Publication readback failed")
                selections.append(request(matches[0]))
            journal=profile/"ReflexCore"/"MediaHunter"/"queue.bin";witness=(journal.stat(),sha(journal.read_bytes()));initial={c["name"]:(folder/c["name"]).stat() for c in cases}
            def unchanged():
                require(os.path.samestat(witness[0],journal.stat()) and sha(journal.read_bytes())==witness[1],"Queue changed")
                for c in cases:
                    p=folder/c["name"];require(os.path.samestat(initial[c["name"]],p.stat()) and p.read_bytes()==c["source"],"Source changed")
            def start():return subprocess.Popen([str(exe),"browser","media-thumbnail-burst-experiment"],**opt)
            def exchange(child,selection):child.stdin.write(frame(selection));child.stdin.flush();return decode(child.stdout)
            def finish(child):
                child.stdin.close();child.stdin=None
                raw,err=child.communicate(timeout=10);require(child.returncode==0 and not raw and not err,"Burst exit unconfirmed");return measure(child)
            def kill(child):
                if child.poll() is None:child.kill();child.wait(timeout=5)
            stage="negative"
            with start() as child:
                try:
                    for bad in (dict(selections[0],id="f"*56),dict(selections[0],bytes=selections[0]["bytes"]+1),dict(selections[0],path=str(folder/cases[0]["name"]))):
                        a,_=invoke("media-thumbnail",bad);b=exchange(child,bad);require(a==b and a["status"]=="failed" and "pbgra" not in a,"Invalid selection accepted")
                    # No cache: admit once, rename and replace same bytes with new identity,
                    # then restore original and verify the exact same result in this worker.
                    c=cases[0];p=folder/c["name"];held=folder/"held.png"
                    original=exchange(child,selections[0]);verify(original,selections[0],c);report["live_after_small_reply"]=live(child)
                    p.rename(held)
                    try:
                        p.write_bytes(c["source"]);require(not os.path.samestat(initial[c["name"]],p.stat()),"Replacement identity not distinct")
                        refused=exchange(child,selections[0]);require(refused["status"]=="failed" and "pbgra" not in refused,"Session reused stale authorization")
                    finally:
                        if p.exists():p.unlink()
                        held.rename(p)
                    require(exchange(child,selections[0])==original,"Restored source mismatch");finish(child)
                finally:kill(child)
            # Partial frame EOF and no-input idle return without reply; 16 is hard limit.
            for partial in (b"",struct.pack("<I",60)+b"{"):
                with start() as child:
                    try:
                        if partial:child.stdin.write(partial);child.stdin.flush();finish(child)
                        else:
                            child.wait(timeout=5);require(child.returncode==0 and not child.stdout.read() and not child.stderr.read(),"Idle process remained")
                    finally:kill(child)
            with start() as child:
                try:
                    for _ in range(16):verify(exchange(child,selections[0]),selections[0],cases[0])
                    child.wait(timeout=5);require(child.returncode==0 and not child.stdout.read() and not child.stderr.read(),"Burst request cap not enforced")
                finally:kill(child)
            # Exercise a large reply while refusing to consume stdout. If the
            # pipe has enough capacity it can finish and retire idle; if not,
            # the watchdog stops it. Never permit a stuck owned worker.
            with start() as child:
                try:
                    child.stdin.write(frame(selections[5]));child.stdin.flush();child.wait(timeout=12)
                    raw=child.stdout.read();err=child.stderr.read()
                    require(child.returncode in (0,124) and len(raw)<=LIMIT+4 and not err,"Blocked output did not retire")
                    report["unread_output_exit_code"]=child.returncode
                finally:kill(child)
            with start() as child:
                try:
                    verify(exchange(child,selections[5]),selections[5],cases[5]);report["live_after_uhd_reply"]=live(child);finish(child)
                finally:kill(child)
            unchanged();stage="paired"
            def arm(letter,indices):
                replies=[];cost=[];begin=perf_counter()
                if letter=="A":
                    for i in indices:
                        reply,m=invoke("media-thumbnail",selections[i],True);replies.append(reply);cost.append(m)
                else:
                    with start() as child:
                        try:
                            for i in indices:replies.append(exchange(child,selections[i]))
                            cost.append(finish(child))
                        finally:kill(child)
                elapsed=perf_counter()-begin
                for i,reply in zip(indices,replies):verify(reply,selections[i],cases[i])
                return replies,combine(cost,elapsed)
            for pair in range(-4,30):
                counts=(1,4,8);counts=counts[pair%3:]+counts[:pair%3]
                for n in counts:
                    # One, four, or eight distinct visible rows. Four uses small+JPEG/WebP+UHD.
                    indices={1:[0],4:[0,6,7,5],8:list(range(8))}[n]
                    order="AB" if (pair+n)%2==0 else "BA";answers={};records=[];memory=headroom()
                    for letter in order:
                        answers[letter],cost=arm(letter,indices);records.append(dict(count=n,pair=pair,arm=letter,order=order,**cost,**memory))
                    require(answers["A"]==answers["B"],"Full reply parity failed")
                    if pair>=0:samples.extend(records)
                save()
            unchanged();require(len(samples)==180,"Incomplete sample count")
            require(sha(exe.read_bytes())==report["binary_sha256"],"Binary changed")
            report.update(summary=summary(samples),headroom_after=headroom(),checks=dict(exact_replies=True,independent_png=True,source_and_queue_preserved=True,negative_selection=True,replacement_refused=True,idle_and_eof=True,unread_output_retired=True,cap16=True),status="passed")
        report["cleanup"]="complete";save();print(json.dumps(dict(status=report["status"],summary=report["summary"]),separators=(",",":")))
    except BaseException as error:
        report.update(status="failed",failure_stage=stage,failure_type=type(error).__name__);save();raise

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("--repository",type=Path,required=True);p.add_argument("--exe",type=Path,required=True);p.add_argument("--output",type=Path,required=True);args=p.parse_args()
    require(not args.output.exists(),"Fresh output required");run(args.repository.resolve(strict=True),args.exe.resolve(strict=True),args.output)
