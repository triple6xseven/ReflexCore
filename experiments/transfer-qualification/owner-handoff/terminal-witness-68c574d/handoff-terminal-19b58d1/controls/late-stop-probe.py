"""Operator-only late Stop qualification. No production files or installed binaries are modified."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import stat
import subprocess
import sys
import tempfile
import time

SOURCE_HASH = 'cb4ee966032ed2362e7c476180380a6c5713c8aef53510b5c7669c79e5feb87a'
ANCHOR = b'    check()?;\n    println!("{payload}");'
GATE = b'''    // Disposable acceptance binary only. Files here are in an isolated CWD.
    {
        use std::{fs, path::Path, thread, time::{Duration, Instant}};
        let until = Instant::now() + Duration::from_secs(12);
        if cancelled() { return Err("probe: already cancelled".into()); }
        fs::create_dir("probe.ready")?;
        loop {
            let expected = Path::new("probe.expect-stop").is_dir();
            let live = Path::new("probe.expect-live").is_dir();
            if expected && live { return Err("probe: contradictory requests".into()); }
            if (expected && cancelled()) || (live && !cancelled()) { break; }
            if Instant::now() >= until { return Err("probe: no acknowledgment".into()); }
            thread::sleep(Duration::from_millis(2));
        }
        fs::create_dir("probe.ack")?;
        while !Path::new("probe.release").is_dir() {
            if Instant::now() >= until { return Err("probe: no release".into()); }
            thread::sleep(Duration::from_millis(2));
        }
    }
'''

def require(cond, msg):
    if not cond: raise AssertionError(msg)

def emit(src, directory):
    data = src.read_bytes().replace(b'\r\n', b'\n')
    require(hashlib.sha256(data).hexdigest()==SOURCE_HASH, 'exact reviewed candidate required')
    require(data.count(ANCHOR)==1, 'unique final boundary required')
    directory.mkdir(exist_ok=False)
    guarded = data.replace(ANCHOR, GATE+ANCHOR)
    mutant = data.replace(ANCHOR, GATE+b'    println!("{payload}");')
    for name,val in [('guarded.rs',guarded),('mutant.rs',mutant)]:
        (directory/name).write_bytes(val)
    return {p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in directory.iterdir()}

BRIEF='Find exact duplicates. If none are found, show the largest files.'
SCHEMA='reflexcore.folder.inspection.v2'

def wait_phase(path, proc, timeout):
    deadline=time.monotonic()+timeout
    while not path.is_dir():
        if proc.poll() is not None: raise AssertionError(f'child exited before {path.name}: rc={proc.returncode}')
        if time.monotonic() > deadline: raise AssertionError(f'timed out before {path.name}')
        time.sleep(.005)
    require(proc.poll() is None, f'child not live at {path.name}')

def snapshot(folder):
    return {p.name:(p.stat().st_ino,p.stat().st_mtime_ns,hashlib.sha256(p.read_bytes()).hexdigest())
            for p in folder.iterdir()}

def one(command, signal, guarded, timeout=8):
    with tempfile.TemporaryDirectory(prefix='reflex-late-stop-') as td:
        root=Path(td).resolve(strict=True)
        if os.name=='nt': require(not (root.lstat().st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT),'reparse root')
        folder=root/'selected';folder.mkdir()
        for name in ['a.bin','b.bin']: (folder/name).write_bytes(b'owned equal test content')
        before=snapshot(folder)
        stop=root/'data/bridge/global-stop.signal';stop.parent.mkdir(parents=True)
        require(not stop.exists(),'prior global stop')
        env={k:v for k,v in os.environ.items() if not k.upper().startswith('REFLEXCORE_')}
        env.update(LOCALAPPDATA=td,APPDATA=td,TEMP=td,TMP=td,REFLEXCORE_FILE_INTELLIGENCE_DISABLED='1')
        with subprocess.Popen(command,cwd=td,env=env,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE) as p:
            try:
                wire={'brief':BRIEF,'folder':str(folder),'model':'reflex-owned-fixture-model-not-installed'}
                p.stdin.write((json.dumps(wire)+'\n').encode());p.stdin.flush()
                wait_phase(root/'probe.ready',p,timeout)
                if signal=='live':
                    (root/'probe.expect-live').mkdir()
                else:
                    if signal=='eof': p.stdin.close()
                    elif signal=='global':
                        stop.touch(exist_ok=False);now=time.time();os.utime(stop,(now,now+60))
                    else: raise ValueError(signal)
                    (root/'probe.expect-stop').mkdir()
                wait_phase(root/'probe.ack',p,timeout)
                (root/'probe.release').mkdir()
                p.wait(timeout=timeout)
                out=p.stdout.read(16385);err=p.stderr.read(16385)
                require(len(out)<=16384 and len(err)<=16384,'unexpected output volume')
                if guarded and signal!='live':
                    require(p.returncode!=0 and out==b'' and b'folder inspection stopped' in err,
                            f'not a clean Stop (rc={p.returncode}, stdout={len(out)}, stderr={err[-300:]!r})')
                else:
                    require(p.returncode==0,'missing successful witness')
                    r=json.loads(out)
                    require(r['schema']==SCHEMA and r['status']=='completed' and r['model'] is None
                            and r['model_requests']==[] and r['model_call_count']==0 and r['decision_count']==1
                            and r['decision_source']=='deterministic' and r['verification']=='pinned_inventory'
                            and r['results']==[{'tool':'find_duplicate_content','groups':[['a.bin','b.bin']]}],
                            'not an actual deterministic duplicate completion')
            finally:
                if p.poll() is None: p.kill();p.wait(timeout=4)
        require(snapshot(folder)==before,'fixture was mutated')

def run_matrix(guard, mutant):
    for name,cmd,isguard in [('guarded',guard,True),('mutant',mutant,False)]:
        for signal in ['live','global','eof']:
            one(cmd,signal,isguard)
            print(name,signal, 'stopped' if isguard and signal!='live' else 'completed')

def fake(mode):
    # This child tests the driver only: it is NOT ReflexCore.
    import threading
    request=json.loads(sys.stdin.buffer.readline())
    assert request['brief']==BRIEF
    eof=threading.Event()
    def owner(): sys.stdin.buffer.read(1);eof.set()
    threading.Thread(target=owner,daemon=True).start()
    if mode=='early': os._exit(3)
    Path('probe.ready').mkdir()
    until=time.monotonic()+10
    def stopped(): return eof.is_set() or Path('data/bridge/global-stop.signal').exists()
    while not ((Path('probe.expect-live').is_dir() and not stopped()) or
               (Path('probe.expect-stop').is_dir() and stopped() and mode!='dead')):
        if time.monotonic()>until: os._exit(4)
        time.sleep(.002)
    Path('probe.ack').mkdir()
    while not Path('probe.release').is_dir(): time.sleep(.002)
    if mode not in ('mutant','lie') and stopped():
        if mode=='leak': print('junk',flush=True)
        print('unrelated error' if mode=='crash' else 'folder inspection stopped',file=sys.stderr,flush=True)
        os._exit(2)
    result={'schema':SCHEMA,'status':'completed','model':None,'model_requests':[],
            'model_call_count':0,'decision_count':1,'decision_source':'deterministic',
            'verification':'pinned_inventory','results':[{'tool':'find_duplicate_content','groups':[['a.bin','b.bin']]}]}
    print(json.dumps(result),flush=True);os._exit(0)

def main():
    parser=argparse.ArgumentParser(description=__doc__);sub=parser.add_subparsers(dest='op',required=True)
    arg=sub.add_parser('emit');arg.add_argument('source',type=Path);arg.add_argument('directory',type=Path)
    arg=sub.add_parser('windows');arg.add_argument('guarded',type=Path);arg.add_argument('mutant',type=Path)
    arg=sub.add_parser('selftest');arg.add_argument('source',type=Path)
    arg=sub.add_parser('_fake');arg.add_argument('mode')
    a=parser.parse_args()
    if a.op=='_fake': return fake(a.mode)
    if a.op=='emit': return print(json.dumps(emit(a.source,a.directory),sort_keys=True))
    if a.op=='windows':
        require(os.name=='nt','native Windows required; do not run this as a host benchmark')
        exe=[p.resolve(strict=True) for p in (a.guarded,a.mutant)]
        pins=[hashlib.sha256(p.read_bytes()).hexdigest() for p in exe]
        require(pins[0]!=pins[1],'same binary twice')
        print('Ordered executable SHA-256:',*pins)
        return run_matrix(*[[str(p),'handoff','--inspect-folder'] for p in exe])
    with tempfile.TemporaryDirectory() as td:
        pins=emit(a.source,Path(td)/'emit')
        print('Fixture source pins',json.dumps(pins,sort_keys=True))
        bad=Path(td)/'wrong.rs';bad.write_text('different')
        try: emit(bad,Path(td)/'bad')
        except AssertionError: pass
        else: raise AssertionError('unguarded source input')
    def child(mode): return [sys.executable,str(Path(__file__).resolve()),'_fake',mode]
    run_matrix(child('guarded'),child('mutant'))
    for mode in ['early','dead','leak','crash','lie']:
        try: one(child(mode),'eof',True,timeout=1.5)
        except AssertionError: pass
        else: raise AssertionError(f'accepted {mode} false positive')
    print('Offline driver: 6 matched outcomes and 5 false-positive controls; changed source rejected. NOT native evidence.')
if __name__=='__main__': main()
