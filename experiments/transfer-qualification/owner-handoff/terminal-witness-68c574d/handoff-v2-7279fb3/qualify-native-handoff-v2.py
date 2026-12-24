"""Integrator-only native Windows control. Not run in Linux qualification."""
from pathlib import Path
import tempfile,subprocess,os,json,hashlib,time,sys,stat
if os.name!="nt": raise SystemExit("Native Windows required")
exe=Path(sys.argv[1]).resolve(strict=True)
def require(cond,reason):
    if not cond: raise AssertionError(reason)
with tempfile.TemporaryDirectory(prefix="reflex-owned-handoff-v2-") as name:
    root=Path(name).resolve(strict=True)
    require(not (root.lstat().st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT),"reparse fixture")
    folder=root/'selected';folder.mkdir()
    entries={'a.bin':b'first!','b.bin':b'first!','largest.bin':b'longer payload','tied.bin':b'longer payload'}
    # Keep the largest ties distinct bytes to avoid introducing another duplicate group.
    entries['tied.bin']=b'another string'
    assert len(entries['largest.bin'])==len(entries['tied.bin'])
    for n,value in entries.items():(folder/n).write_bytes(value)
    env=dict(os.environ,LOCALAPPDATA=str(root),APPDATA=str(root),TEMP=str(root),TMP=str(root),
        REFLEXCORE_FILE_INTELLIGENCE_DISABLED="1")
    def state():
        return {p.name:(p.stat().st_ino,p.stat().st_mtime_ns,hashlib.sha256(p.read_bytes()).hexdigest()) for p in folder.iterdir()}
    def request(brief,reject=False):
        before=state()
        with subprocess.Popen([str(exe),"handoff","--inspect-folder"],cwd=root,env=env,stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,stderr=subprocess.PIPE) as proc:
            try:
                data=dict(brief=brief,folder=str(folder),model="reflex-owned-fixture-model-not-installed")
                proc.stdin.write((json.dumps(data)+"\n").encode());proc.stdin.flush()
                proc.wait(timeout=20)
                output=proc.stdout.read()
                if reject: require(proc.returncode!=0 and not output,"stop leaked completion")
                else:
                    require(proc.returncode==0 and 0<len(output)<16384,"no complete receipt")
                    r=json.loads(output)
                    require(r["schema"]=="reflexcore.folder.inspection.v2" and r["status"]=="completed" and
                        r["model"] is None and r["model_requests"]==[] and r["model_call_count"]==0 and
                        r["decision_source"]=="deterministic" and r["verification"]=="pinned_inventory","not actual zero-call receipt")
            finally:
                if proc.poll() is None:proc.kill();proc.wait(timeout=5)
        require(state()==before,"inspection changed fixture")
        if not reject:return r
    brief="Find exact duplicates. If none are found, show the largest files."
    r=request(brief)
    require(r["decision_count"]==1 and r["results"]==[dict(tool="find_duplicate_content",groups=[["a.bin","b.bin"]])],"expected duplicate pair")
    (folder/'b.bin').write_bytes(b'second')
    r=request(brief)
    require(r["decision_count"]==2 and r["results"]==[dict(tool="find_duplicate_content",groups=[]),
        dict(tool="find_largest",groups=[["largest.bin"],["tied.bin"]])],"expected verified empty/fallback/ties")
    stop=root/'data/bridge/global-stop.signal';stop.parent.mkdir(parents=True,exist_ok=True);stop.touch()
    os.utime(stop,(time.time(),time.time()+60))
    request(brief,reject=True)
print("Native deterministic conditional, tied maximum, unchanged input, and Stop controls passed.")
