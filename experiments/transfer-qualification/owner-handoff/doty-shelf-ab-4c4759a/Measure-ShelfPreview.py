"""One-host, fresh-process Shelf preview A/B on owned Windows fixtures only."""
import argparse
import base64
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import runpy
import secrets
import statistics
import zlib
from types import SimpleNamespace

HERE=Path(__file__).resolve().parent
BASE="4c4759a50bac17a66f6dd79e4cfe92a64055e792"
CANDIDATE="fe5f9925c1ceea92a78479c08ab9a09a3a1f34c3"
FIXTURE="4c0394c6c5ddeac15e797c169478b1365d247aa01a5491ea50bad10f2965b993"
DAY_MS=86_400_000

def require(ok,message):
    if not ok:
        raise RuntimeError(message)

def sha(data):
    return hashlib.sha256(data).hexdigest()

def file_sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f,"sha256").hexdigest()

def unpack(item,cap):
    require(set(item)=={"bytes","sha256","zlib_base64"} and type(item["bytes"]) is int
            and 0<item["bytes"]<=cap,"Invalid fixture bounds")
    compressed=base64.b64decode(item["zlib_base64"],validate=True)
    stream=zlib.decompressobj()
    raw=stream.decompress(compressed,item["bytes"]+1)
    require(stream.eof and not stream.unused_data and not stream.unconsumed_tail
            and len(raw)==item["bytes"] and sha(raw)==item["sha256"],"Invalid fixture bytes")
    return raw

def fixtures():
    raw=(HERE/"fixture.json").read_bytes()
    if raw.endswith(b"\r\n"): raw=raw[:-2]+b"\n" # canonical Git LF
    require(len(raw)<1<<20 and sha(raw)==FIXTURE,"Unexpected fixture SHA256")
    data=json.loads(raw)
    require(data["schema"]=="dot-y.shelf.generated-fixtures.v1" and len(data["cases"])==3,"Fixture schema")
    cases=[]
    for case,(name,tolerance) in zip(data["cases"],(("rgb4k.jpg",2),("alpha4k.webp",0),("alpha4k.png",0))):
        require((case["name"],case["tolerance"],case["width"],case["height"],case["preview_width"],case["preview_height"])
                ==(name,tolerance,3840,2160,224,126),"Unexpected fixture case")
        source=unpack(case["image"],8<<20)
        expected=unpack(case["expected"],224*126*4)
        require(len(expected)==224*126*4,"Unexpected reference payload")
        cases.append(dict(name=name,tolerance=tolerance,source=source,expected=expected))
    require(cases[1]["expected"]==cases[2]["expected"],"Lossless reference differs")
    return cases

def check_pixels(case,reply):
    require(reply["status"]=="preview" and (reply["source_width"],reply["source_height"],reply["width"],reply["height"])
            ==(3840,2160,224,126),"Invalid preview dimensions or status")
    pixels=base64.b64decode(reply["pbgra"],validate=True)
    expected=case["expected"]
    require(len(pixels)==len(expected),"Invalid preview length")
    if case["tolerance"]:
        # Independent JPEG decoders may round slightly differently; alpha must
        # remain opaque. A/B comparison below still compares every exact byte.
        require(pixels[3::4]==b"\xff"*(224*126),"Invalid JPEG alpha")
        require(max(abs(a-b) for a,b in zip(pixels,expected))<=case["tolerance"],"JPEG reference mismatch")
    else:
        require(pixels==expected,"Lossless independent reference mismatch")
    return pixels

def percentile(values):
    require(values,"No samples")
    ordered=sorted(values)
    return dict(p50=statistics.median(ordered),p95=ordered[math.ceil(.95*len(ordered))-1])

def summary(samples):
    result={}
    for name in sorted({s["case"] for s in samples}):
        rows=[s for s in samples if s["case"]==name]
        result[name]={}
        bypair={}
        for row in rows:
            arm=row["arm"]
            group=bypair.setdefault(row["pair"],{})
            require(arm not in group,"Duplicate pair arm")
            group[arm]=row
        require(all(set(v)=={"A","B"} and v["A"]["order"]==v["B"]["order"] for v in bypair.values())
                and len(bypair)%2==0 and sum(v["A"]["order"]=="AB" for v in bypair.values())==len(bypair)//2,
                "Unbalanced A/B samples")
        for metric in ("process_ms","cpu_ms","cpu_cycles","peak_working_set_bytes","read_bytes","write_bytes","peak_commit_bytes"):
            out={arm:percentile([s[metric] for s in rows if s["arm"]==arm]) for arm in ("A","B")}
            values=[v["B"][metric]-v["A"][metric] for v in bypair.values()]
            out["paired_delta_B_minus_A"]=dict(median=statistics.median(values),wins=sum(v<0 for v in values),
                ties=sum(v==0 for v in values),by_order={order:statistics.median([
                    v["B"][metric]-v["A"][metric] for v in bypair.values() if v["A"]["order"]==order])
                    for order in ("AB","BA")})
            result[name][metric]=out
        result[name]["pairs"]=len(rows)//2
    return result

def headroom():
    import ctypes
    from ctypes import wintypes
    class Status(ctypes.Structure):
        _fields_=[("length",wintypes.DWORD),("load",wintypes.DWORD)]+[
            (n,ctypes.c_ulonglong) for n in ("total_phys","avail_phys","total_page","avail_page",
                "total_virtual","avail_virtual","extended")]
    value=Status();value.length=ctypes.sizeof(value)
    query=ctypes.WinDLL("kernel32",use_last_error=True).GlobalMemoryStatusEx
    query.argtypes=[ctypes.POINTER(Status)];query.restype=wintypes.BOOL
    require(query(ctypes.byref(value)),"Memory headroom unavailable")
    return dict(total_physical_bytes=value.total_phys,available_physical_bytes=value.avail_phys,
                available_commit_bytes=value.avail_page)

def extended_metrics(fixture):
    """Extend existing measurements on the *same* completed process handle."""
    import ctypes
    from ctypes import wintypes
    sample=fixture.sample_worker
    kernel=ctypes.WinDLL("kernel32",use_last_error=True)
    psapi=ctypes.WinDLL("psapi",use_last_error=True)
    class IO(ctypes.Structure):
        _fields_=[(name,ctypes.c_ulonglong) for name in (
            "ReadOperationCount","WriteOperationCount","OtherOperationCount",
            "ReadTransferCount","WriteTransferCount","OtherTransferCount")]
    io_fn=kernel.GetProcessIoCounters
    io_fn.argtypes=[wintypes.HANDLE,ctypes.POINTER(IO)]
    io_fn.restype=wintypes.BOOL
    cycles_fn=kernel.QueryProcessCycleTime
    cycles_fn.argtypes=[wintypes.HANDLE,ctypes.POINTER(ctypes.c_ulonglong)]
    cycles_fn.restype=wintypes.BOOL
    mem_fn=psapi.GetProcessMemoryInfo
    mem_fn.argtypes=[wintypes.HANDLE,ctypes.POINTER(fixture.ProcessMemory),wintypes.DWORD]
    mem_fn.restype=wintypes.BOOL
    def measure(process):
        costs=sample(process)
        handle=wintypes.HANDLE(int(process._handle))
        counters=IO()
        cycles=ctypes.c_ulonglong()
        require(cycles_fn(handle,ctypes.byref(cycles)) and cycles.value>0,"Process cycle counter unavailable")
        mem=fixture.ProcessMemory()
        mem.cb=ctypes.sizeof(mem)
        require(io_fn(handle,ctypes.byref(counters)) and mem_fn(handle,ctypes.byref(mem),mem.cb),
                "Process IO/commit unavailable")
        costs.update(cpu_cycles=cycles.value,read_bytes=counters.ReadTransferCount,write_bytes=counters.WriteTransferCount,
                     peak_commit_bytes=mem.PeakPagefileUsage)
        require(all(type(v) in (int,float) and v>=0 for v in costs.values())
                and costs["peak_working_set_bytes"]>0 and costs["peak_commit_bytes"]>0,"Invalid process metric")
        return costs
    fixture.sample_worker=measure

def validate_admitted_item(item,case,path,created,added):
    require(set(item)=={"id","kind","path","bytes","observed_utc_ms","expires_utc_ms"},
            "Unexpected admission fields")
    require(item["kind"]=="file" and Path(item["path"])==path
            and type(item["bytes"]) is int and item["bytes"]==len(case["source"]),
            "Wrong admitted item identity or size")
    observed,expires=item["observed_utc_ms"],item["expires_utc_ms"]
    require(type(observed) is int and type(expires) is int
            and added[0]<=observed<=added[1],"Observation outside add window")
    # View::create sets collection.expires=creation+DAY_MS; Collection::insert
    # uses min(receipt.expires, collection.expires). For newly added files in
    # the same collection, creation precedes observation. The common expiry
    # therefore belongs to the collection's earlier creation window, not add.
    require(created[0]<=created[1]<=added[0]<=added[1],"Invalid creation/add clock order")
    require(created[0]+DAY_MS<=expires<=created[1]+DAY_MS
            and observed<expires<=observed+DAY_MS,"Receipt outside collection lease")
    require(file_sha(path)==sha(case["source"]),"Admitted source digest changed")
    return expires

def admission(shelf,workspace,exe,cases):
    owner=secrets.token_hex(32)
    empty,_=shelf.invoke(workspace,exe,dict(action="list",owner=owner))
    require(empty==dict(status="ok",revision=0,collections=[]),"Unexpected initial owner state")
    for case in cases:
        workspace.write(workspace.source/case["name"],case["source"])
    create_start=shelf.batch.windows_utc_ms()
    made,_=shelf.invoke(workspace,exe,dict(action="create",owner=owner,revision=0,name="Synthetic A/B"))
    create_end=shelf.batch.windows_utc_ms()
    require(made["status"]=="ok" and made["revision"]==1 and len(made["collections"])==1,"Create failed")
    cid=shelf.check_collection(made["collections"][0],"Synthetic A/B")
    paths=[str(workspace.source/c["name"]) for c in cases]
    start=shelf.batch.windows_utc_ms()
    state,_=shelf.invoke(workspace,exe,dict(action="add",owner=owner,revision=1,id=cid,paths=paths))
    end=shelf.batch.windows_utc_ms()
    require(state["status"]=="ok" and state["revision"]==2 and len(state["collections"])==1,"Add failed")
    group=state["collections"][0]
    require(group["id"]==cid and group["name"]=="Synthetic A/B" and len(group["items"])==len(cases),"Wrong collection")
    bypath={Path(row["path"]):row for row in group["items"]}
    require(set(bypath)=={Path(path) for path in paths},"Wrong admitted paths")
    selections={}
    common_expiry=None
    for case,path in zip(cases,paths):
        item=bypath[Path(path)]
        expiry=validate_admitted_item(item,case,Path(path),(create_start,create_end),(start,end))
        if common_expiry is None:
            common_expiry=expiry
        require(expiry==common_expiry,"Items did not share the collection lease")
        selections[case["name"]]=(dict(owner=owner,revision=2,id=cid,item=shelf.check_id(item["id"])),item)
    return owner,state,selections

def operation_cases(cases):
    # List includes the shared journal/DPAPI read, check includes the actual
    # source pin and digest. They are controls, not subtractable stage timers.
    return [("list",None,"list")]+[("check/"+c["name"],c,"check") for c in cases]+[
        (c["name"],c,"thumbnail") for c in cases]

def paired_operations(cases,pair):
    operations=operation_cases(cases)
    offset=pair%len(operations)
    for i in list(range(offset,len(operations)))+list(range(offset)):
        name,case,action=operations[i]
        yield name,case,action,"AB" if (pair+i)%2==0 else "BA"

def check_control(reply,state):
    require(reply==state,"Read-only control reply differed from admitted inventory")

def run(args,cases):
    require(os.name=="nt","Windows qualification only")
    for p in (args.baseline,args.candidate):
        require(p.is_file() and p.name.lower()=="reflexcore.exe","Supply exact reflexcore.exe paths")
    require(args.baseline.resolve()!=args.candidate.resolve(),"A/B binaries must be separate")
    require(file_sha(args.baseline)==args.baseline_sha and file_sha(args.candidate)==args.candidate_sha
            and args.baseline_sha!=args.candidate_sha,"Source-build binary SHA mismatch")
    provenance=json.loads(args.provenance.read_text(encoding="utf-8-sig"))
    require(provenance["base"]==BASE and provenance["candidate_source"]==CANDIDATE
            and provenance["baseline_binary"]==args.baseline_sha and provenance["candidate_binary"]==args.candidate_sha,
            "Absent exact build provenance")
    shelf=SimpleNamespace(**runpy.run_path(str(args.repository/"tasks/Test-ShelfInventory.py")))
    fixture=shelf.fixture
    extended_metrics(fixture)
    initial_memory=headroom()
    require(min(initial_memory["available_physical_bytes"],initial_memory["available_commit_bytes"])>=512*1024*1024,"Insufficient UHD memory before fixture")
    workspace=fixture.Workspace()
    samples=[]; arms={"A":args.baseline,"B":args.candidate}
    report=dict(schema="dot-y.shelf.preview-ab.v2",status="in_progress",fixture_sha256=FIXTURE,
                harness_sha256=file_sha(Path(__file__)),provenance=provenance,
                host=dict(os=platform.platform(),release=platform.release(),version=platform.version(),
                          machine=platform.machine(),logical_cpus=os.cpu_count(),python=platform.python_version()),
                pairs_requested=args.pairs,warmup_pairs=4,samples=samples,headroom_before=initial_memory,
                fixture_cases=[dict(name=c["name"],bytes=len(c["source"]),image_sha256=sha(c["source"]),
                                    independent_pixel_sha256=sha(c["expected"]),tolerance=c["tolerance"]) for c in cases],
                target="Positive JPEG/WebP: >=10% process CPU median reduction, no >5% p95 regression if noise permits; streaming PNG negative control, investigate systematic shift; no automatic pass from performance numbers.",
                cycle_target="Positive JPEG/WebP: >=10% process cycle p50 reduction with stable PNG/list/check controls and <=5% p95 regression where noise permits; no conversion from cycles to time, CPU-ms retained as separate coarse metric.",
                method="Same isolated profile, same source and receipt; fresh process each call after four balanced warmups; filesystem cache not flushed; elapsed launch-through-stdout/exit; process-only CPU cycles, CPU-ms, IO and memory, not sampled tree or device GPU. List and check controls bound mixed costs; not subtractable decomposition.")
    def persist():
        # Unique runner-owned output file (no raw pixels, paths, or capabilities).
        args.output.write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
    stage="admission"
    try:
        persist()
        owner,state,selected=admission(shelf,workspace,arms["A"],cases)
        for arm,exe in arms.items():
            current,_=shelf.invoke(workspace,exe,dict(action="list",owner=owner))
            require(current==state,"A/B inventory compatibility failed")
            for key,_ in selected.values():
                current,_=shelf.invoke(workspace,exe,dict(action="check",**key))
                require(current==state,"Receipt verification failed")
        store=shelf.register_outputs(workspace)
        generation=lambda:{p.name:file_sha(p) for p in store.glob("inventory-*.bin")}
        initial_generation=generation()
        require(initial_generation,"No persisted inventory generation")
        initial_source=(fixture.source_witness(workspace.source),fixture.source_witness(workspace.outside))
        stage="negative selection checks"
        # Fixed negative controls, checked independently on both executables.
        key=selected[cases[0]["name"]][0]
        for request in (dict(key,revision=1),dict(key,owner=secrets.token_hex(32)),dict(key,item=secrets.token_hex(16))):
            a,_=shelf.invoke(workspace,arms["A"],dict(action="thumbnail",**request))
            b,_=shelf.invoke(workspace,arms["B"],dict(action="thumbnail",**request))
            require(a==b and a["status"] in ("conflict","unavailable","unsupported"),"Invalid selection was accepted")
        digests={}
        stage="preview warmups"
        before=None
        for pair in range(-4,args.pairs):
            if pair==0:
                require(initial_generation==generation() and initial_source==(fixture.source_witness(workspace.source),fixture.source_witness(workspace.outside)), "Warmup changed source or inventory")
                shelf.register_outputs(workspace)
                before=(fixture.source_witness(workspace.source),fixture.source_witness(workspace.outside),fixture.source_witness(store))
                stage="timed preview pairs"
            memory=headroom()
            require(min(memory["available_physical_bytes"],memory["available_commit_bytes"])>=512*1024*1024,
                    "Insufficient UHD memory headroom")
            # Every operation is paired, including the read-only controls.
            for name,case,action,order in paired_operations(cases,pair):
                key,item=selected[case["name"]] if case else (dict(owner=owner),None)
                observations={}; records=[]
                for arm in order:
                    reply,cost=shelf.invoke(workspace,arms[arm],dict(action=action,**key))
                    record=dict(case=name,operation=action,pair=pair,order=order,arm=arm,**cost,
                                available_physical_bytes=memory["available_physical_bytes"],
                                available_commit_bytes=memory["available_commit_bytes"])
                    if action=="thumbnail":
                        require(reply.get("expires_utc_ms")==item["expires_utc_ms"],"Receipt expiry changed")
                        pixels=check_pixels(case,reply)
                        digest=sha(pixels)
                        require(digests.setdefault(name,digest)==digest,"Repeated pixels changed")
                        record["pixel_sha256"]=digest
                    else:
                        check_control(reply,state)
                        record["verified_readback"]=True
                    observations[arm]=reply
                    records.append(record)
                require(observations["A"]==observations["B"],"Exact A/B reply mismatch")
                if pair>=0:
                    samples.extend(records)
            persist()
        stage="final readback"
        require(len(samples)==args.pairs*len(operation_cases(cases))*2,"Incomplete samples")
        for arm,exe in arms.items():
            result,_=shelf.invoke(workspace,exe,dict(action="list",owner=owner))
            require(result==state,"Read-only benchmark changed inventory")
        require(before==(fixture.source_witness(workspace.source),fixture.source_witness(workspace.outside),fixture.source_witness(store)),
                "Source or inventory changed")
        require(file_sha(args.baseline)==args.baseline_sha and file_sha(args.candidate)==args.candidate_sha,"Binary changed")
        report.update(status="passed",headroom_after=headroom(),checks=dict(negative_cases=3,exact_pixels=digests,receipt=True,exact_read_only_control_replies=True,source_and_store_preserved=True),
                      summary=summary(samples))
    except BaseException as error:
        # Keep the error type only: upstream exception text can include paths
        # or a capability. A failure is never interpreted as an improvement.
        report.update(status="failed",failure_type=type(error).__name__,failure_stage=stage)
        raise
    finally:
        try:
            fixture.owned_worker_shutdown(workspace)
            shelf.register_outputs(workspace)
            workspace.cleanup()
            report["cleanup"]="completed"
        except BaseException:
            report.update(status="failed",cleanup="failed_closed")
            raise
        finally:
            persist()
    print(json.dumps(dict(status=report["status"],summary=report["summary"]),separators=(",",":")))

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fixture-only",action="store_true")
    parser.add_argument("--baseline",type=Path);parser.add_argument("--candidate",type=Path)
    parser.add_argument("--baseline-sha");parser.add_argument("--candidate-sha")
    parser.add_argument("--provenance",type=Path);parser.add_argument("--repository",type=Path)
    parser.add_argument("--output",type=Path);parser.add_argument("--pairs",type=int,default=30)
    args=parser.parse_args()
    cases=fixtures()
    if args.fixture_only:
        for case in cases:
            reply=dict(status="preview",source_width=3840,source_height=2160,width=224,height=126,
                       pbgra=base64.b64encode(case["expected"]).decode("ascii"))
            require(check_pixels(case,reply)==case["expected"],"Reference contract failed")
            bad=dict(reply,pbgra=base64.b64encode(b"\x00"*len(case["expected"])).decode("ascii"))
            try: check_pixels(case,bad)
            except RuntimeError: pass
            else: raise RuntimeError("Negative pixel check failed")
        print("PASS fixture hashes, bounds and independent reference checks")
        return
    require(all((args.baseline,args.candidate,args.baseline_sha,args.candidate_sha,args.provenance,args.repository,args.output))
            and 6<=args.pairs<=60 and args.pairs%2==0,"Require bounded even pairs and all provenance paths")
    require(not args.output.exists(),"Output path must be fresh")
    run(args,cases)
if __name__=="__main__":
    main()
