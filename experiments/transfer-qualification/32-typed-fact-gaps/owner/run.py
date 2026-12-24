"""Compile the pinned production Fact and reconciliation decision logic in isolation."""
import argparse, hashlib, re, subprocess, tempfile, os
from pathlib import Path
BASE='876a17c52a0aea6b606e592926479a16480b7e88'
HERE=Path(__file__).resolve().parent
def read(repo,path,sha):
    b=subprocess.check_output(['git','-C',str(repo),'show',BASE+':'+path])
    if hashlib.sha256(b).hexdigest()!=sha: raise ValueError('source SHA mismatch: '+path)
    return b.decode().replace('\r\n','\n')
def strip(s):
    # Serialization derives/attributes are irrelevant to the extracted pure decision.
    return re.sub(r'^\s*#\[serde[^\n]*\]\n','\n',s,flags=re.M).replace(', Serialize','').replace('#[derive(Serialize)]','')
def part(s,a,b):
    return s[s.index(a):s.index(b,s.index(a))]
def main():
    p=argparse.ArgumentParser();p.add_argument('repo',type=Path);a=p.parse_args()
    w=read(a.repo,'src/world.rs','eb6979f73f9a483b7ca5d9e4ae1b7bcce24f52b2ca260911137ab0d6d7814e4d')
    r=read(a.repo,'src/world/tracking/reconcile.rs','fb5c12f3f98b17a29ca8c26c6854f1350359b231e3f273359cf8572d8fb6b48e')
    v=read(a.repo,'src/skill_registry/saved_text.rs','5706d2ecf0a046b8c4f6c078ab0741761c55e0ebaffbb546861092dc603ba93d')
    name=re.search(r'const CONTRACT: u32 = (\d+);',v).group(1)
    definitions=part(w,'#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]\n#[serde(rename_all = "snake_case")]\nenum Reason','struct Stream {')
    definitions=definitions.replace('skill_registry::admission::FIXTURE_DISK_VERIFIER_VERSION',name)
    ui=part(w,'fn unknown_ui(','pub(crate) fn cognitive(')
    enums=part(r,'#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]','impl Index {')
    decision=part(r,"impl Evidence<'_> {","    fn verdict(")+'}\n'
    s='#![allow(dead_code)]\nuse std::time::{Instant,Duration};\nconst MAX_CAPTURE_MS:u64=750;\n'+strip(definitions+ui+enums+decision)+(HERE/'tests.rs').read_text()
    with tempfile.TemporaryDirectory(prefix='fact-gap32-') as d:
        path=Path(d)/'lib.rs'; path.write_text(s)
        exe=Path(d)/'tests'
        subprocess.run([os.environ.get('RUSTC','rustc'),'--edition=2021','--test',str(path),'-o',str(exe)],check=True)
        subprocess.run([str(exe),'--test-threads=1','--nocapture'],check=True)
if __name__=='__main__':main()
