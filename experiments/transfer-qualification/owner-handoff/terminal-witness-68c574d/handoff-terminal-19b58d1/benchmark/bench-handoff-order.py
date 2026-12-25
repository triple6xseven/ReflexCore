"""Unix only. Provide the proposed v2 terminal-recheck inspection source as argv[1].
Run beside order-{shim,driver}.rs. RUSTC may point to a local binary, RUST_SYSROOT
to a nonstandard rustc sysroot. Prints JSON; all fixture data is disposable.
"""
import hashlib,json,os,pathlib,subprocess,sys,tempfile,statistics
P=pathlib.Path
HERE=P(__file__).resolve().parent
src=P(sys.argv[1]).read_bytes()
blob=hashlib.sha1(b'blob '+str(len(src)).encode()+b'\0'+src).hexdigest()
assert blob=='399a63f58a4c68803ca2b77f46421e564457b35e',blob
body=src[src.index(b'fn duplicates('):src.index(b'#[derive(Deserialize)]',src.index(b'fn singleton_groups('))]
def med(v):return round(statistics.median(v),2)
def expected(folder,tool):
    groups={}
    files=sorted(folder.iterdir())
    if tool=='D':
        for f in files:
            if f.stat().st_size:groups.setdefault(f.read_bytes(),[]).append(f.name)
        rows=sorted(v for v in groups.values() if len(v)>1)
    else:
        size=max((x.stat().st_size for x in files),default=0) if tool=='L' else 0
        rows=[[f.name] for f in files if f.stat().st_size==size]
    return ''.join('['+','.join(row)+']' for row in rows)
def execute(base,folder,cheap,order,mode,expected_first,expected_second):
    fields=subprocess.check_output([base/'bench',folder,cheap,order,mode],text=True).rstrip('\n').split('|')
    assert fields[7:]==[expected_first,expected_second],(fields[7:],expected_first,expected_second)
    return list(map(int,fields[:7]))
def experiment():
    if len(sys.argv)>2:
        with open(sys.argv[2],'x'): pass
    report={'source_blob':blob,'archive_commit':'5930100abbe77557d5f43f70e0c64ebd9849ee05','comparison_main':'19b58d11fc9af0db6e2caa791a28786d5d174c85','repetitions_per_cell':24,'fixture_profiles':{}}
    with tempfile.TemporaryDirectory() as d:
        base=P(d);code=base/'bench.rs';code.write_bytes((HERE/'order-shim.rs').read_bytes()+body+(HERE/'order-driver.rs').read_bytes())
        cmd=[os.getenv('RUSTC','rustc')]
        if os.getenv('RUST_SYSROOT'):cmd+=['--sysroot',os.environ['RUST_SYSROOT']]
        subprocess.run(cmd+['--edition','2021','-A','unreachable_patterns','-O',code,'-o',base/'bench'],check=True)
        for profile in ['costly_duplicates','unique_sizes']:
            folder=base/profile;folder.mkdir()
            for i in range(16):
                # Empty file; 14 equal-length files (one confirmed pair); one larger unique file.
                # Control uses all unique lengths, including a zero.
                size=([0]+[262144]*14+[262145])[i] if profile=='costly_duplicates' else i*129
                byte=1 if i in (1,2) else i
                (folder/f'f{i:02}.bin').write_bytes(bytes([byte])*size)
            exp={tool:expected(folder,tool) for tool in 'DEL'};res={}
            for cheap in ['E','L']:
                by_combo={(mode,order):[] for mode in ('raw','verify') for order in ('D','C')}
                for i in range(25):
                    for mode in (('raw','verify') if i%2==0 else ('verify','raw')):
                        for order in (('C','D') if i%2==0 else ('D','C')):
                            a,b=('D',cheap) if order=='D' else (cheap,'D')
                            stat=execute(base,folder,cheap,order,mode,exp[a],exp[b])
                            if i:
                                by_combo[(mode,order)].append(stat)
                                if len(sys.argv)>2:
                                    with open(sys.argv[2],'a') as raw: print(json.dumps([profile,cheap,mode,order,i,stat]),file=raw)
                for mode in ('raw','verify'):
                    for order in ('D','C'):
                        rows=by_combo[mode,order];keys=['first_inspect_us','first_checked_us' if mode=='verify' else 'first_unchecked_us','first_observed_read_bytes','total_observed_read_bytes','total_successful_read_calls','terminal_us','duplicate_checked_us' if mode=='verify' else 'duplicate_unchecked_us']
                        res[f'{cheap}-{mode}-{order}']={k:med([r[j]/(1000 if k.endswith('_us') else 1) for r in rows]) for j,k in enumerate(keys)}
                for mode in ('raw','verify'):
                    dc=by_combo[mode,'D'];cc=by_combo[mode,'C']
                    assert all(x[3]==2*y[3] and x[4]==2*y[4] for x,y in zip(dc,cc))
                    res[f'{cheap}-{mode}-paired_C_minus_D_us']={'first':med([(y[1]-x[1])/1000 for x,y in zip(dc,cc)]),'terminal':med([(y[5]-x[5])/1000 for x,y in zip(dc,cc)]),'duplicate':med([(y[6]-x[6])/1000 for x,y in zip(dc,cc)])}
            report['fixture_profiles'][profile]={'results':res,'expected':exp}
    return report
if __name__=='__main__':print(json.dumps(experiment(),sort_keys=True,indent=2))
