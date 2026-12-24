"""Generate exact before/after scanner hot-path fixture from pinned source."""
from pathlib import Path
import argparse,subprocess,re
BASE="65b6f6cc73829d8c43834f1a9244beb88e55a288"
LOCAL="src/local_files.rs"
WINDOWS="src/file_intelligence/windows.rs"
SCAN="src/file_intelligence/scan_walk.rs"
def generate(repo:Path,out:Path):
    def source(path): return subprocess.check_output(["git","-C",str(repo),"show",f"{BASE}:{path}"]).decode()
    def sub(s,a,b):return s[s.index(a):s.index(b,s.index(a)+1)]
    out.mkdir(parents=True,exist_ok=False);src=out/"src";src.mkdir();checkout=out/"checkout"
    for path in [LOCAL,WINDOWS]:
        p=checkout/path;p.parent.mkdir(parents=True,exist_ok=True);p.write_text(source(path))
    patch=Path(__file__).with_name("scanner-entry-allocation.patch").resolve()
    for args in (["--check"],[]):subprocess.run(["git","apply",*args,str(patch)],cwd=checkout,check=True)
    for name in ["before","after"]:
        dst=src/name;dst.mkdir()
        before=name=="before"
        local=source(LOCAL) if before else (checkout/LOCAL).read_text()
        win=source(WINDOWS) if before else (checkout/WINDOWS).read_text()
        l='pub(super) use crate::host::{object_identity,FileIdentity};\n'+re.search(r'const REPARSE:.*?;',local)[0]+"\n"+re.search(r'pub\(crate\) const UNSAFE_ATTRIBUTES:.*?;',local)[0]+"\n"+sub(local,"fn safe_name(","pub(super) fn relative(")
        (dst/"local_files.rs").write_text(l)
        w='''use super::local_files::{self, FileIdentity};
use crate::host::{self,Native,MetadataCompat};
use std::{io,fs::{self,File},path::Path};
'''
        w+=sub(win,"const FILETIME_UNIX_MS:","fn wide(").replace("pub(super) use crate::local_files::","pub(super) use super::local_files::")
        w+=sub(win,"pub(super) fn physical_file_id(","pub(super) fn observe_handle(")
        w+=sub(win,"fn observe_metadata(","pub(super) fn open_directory(")
        w+=sub(win,"pub(super) enum Child","pub(super) struct Entries")
        # Carry the exact native entry materialization and final guards,
        # with a provided native metadata record in place of Windows buffer IO.
        native=sub(win,"                    let flags = entry.FileAttributes;","\n                }\n                Reader::Fallback")
        final=sub(win,'            if name == "." || name == ".." {','\n        }\n    }\n}').replace("continue;","return Ok(None);")
        if not before:final="let name = &entry.name;\n"+final
        bind="let (name, entry)" if before else "let entry"
        w+="\npub fn native(name:String,entry:Native)->io::Result<Option<Child>>{\n"+bind+" = {\n"+native+"\n};\n"+final+"\n}\n"
        fallback=sub(win,"                    let Ok(metadata) = entry.metadata() else {","\n                }\n                Reader::End")
        # Exact branch expression after successful physical metadata acquisition;
        # caller owns native or host metadata failure handling.
        expr=fallback.split("                    };\n",1)[1]
        w+="\npub fn fallback(name:String,metadata:fs::Metadata)->io::Result<Option<Child>>{\n"+bind+" = {\n"+expr+"\n};\n"+final+"\n}\n"
        w+=(Path(__file__).with_name("host_reader.rs").read_text())
        # Public only inside the generated host test crate; production visibility unchanged.
        w=w.replace("pub(super)","pub(crate)")
        (dst/"windows.rs").write_text(w)
        (dst/"scan_walk.rs").write_text(source(SCAN).replace("use crate::{local_files, Result};","use super::local_files;\nuse crate::Result;").replace("pub(super)","pub(crate)"))
    (src/"host.rs").write_text(Path(__file__).with_name("host.rs").read_text())
    (src/"main.rs").write_text(Path(__file__).with_name("fixture.rs").read_text())
    (out/"Cargo.toml").write_text('''[package]
name="scanner-entry-allocation-fixture"
version="0.1.0"
edition="2021"
[dependencies]
serde_json="=1.0.154"
libc="=0.2.191"
[profile.release]
opt-level=3
lto="thin"
codegen-units=1
''')
if __name__=="__main__":
    p=argparse.ArgumentParser();p.add_argument("repo",type=Path);p.add_argument("out",type=Path);a=p.parse_args()
    generate(a.repo.resolve(),a.out.resolve())
