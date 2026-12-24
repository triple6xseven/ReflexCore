"""Generate exact FIDX query + snapshot codec host fixture from pinned repo."""
from pathlib import Path
import argparse, re, subprocess

BASE = "948b54412b53c85e5e79190c6c8f917cc3157e3b"
PREFIX = "experiments/file-intelligence-native/src/"

def generate(repo: Path, out: Path) -> None:
    def source(path):
        return subprocess.check_output(["git", "-C", str(repo), "show", f"{BASE}:{path}"]).decode()
    out.mkdir(parents=True, exist_ok=False)
    src = out / "src"
    src.mkdir()
    raw = out / "checkout"
    for path in (PREFIX+"store.rs", PREFIX+"search.rs"):
        p = raw / path
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(source(path))
    patch = Path(__file__).with_name("fidx-query-byte-slices.patch").resolve()
    for args in (["--check"], []):
        subprocess.run(["git","apply",*args,str(patch)],cwd=raw,check=True)
    for variant, base in (("before", True), ("after", False)):
        (src / variant).mkdir()
        for filename in ("store.rs","search.rs"):
            text = source(PREFIX+filename) if base else (raw / (PREFIX+filename)).read_text()
            if filename == "store.rs":
                # Keep the actual byte parser, checksum, ordering and UTF-8 validation,
                # metadata and string accessors. Replace only Windows handle acquisition.
                core = text[text.index("const LEGACY_MAGIC:"):text.index("struct Arena<W>")]
                core = core.replace(core[core.index("    pub(crate) fn open("):core.index("    fn read(file: File,")], "")
                core = core.replace("    fn read(file: File,", "    pub(crate) fn read(file: File,")
                start=core.index("            || metadata.file_attributes()")
                end=core.index("            || !(LEGACY_HEADER_SIZE",start)
                core=core[:start]+core[end:]
                start=core.index("    pub(crate) fn pin_content_root(")
                end=core.index("    pub(crate) fn len(",start)
                core=core[:start]+core[end:]
                text = """use crate::{mapping::ReadView, source};
use serde::Deserialize;
use sha2::{Digest,Sha256};
use std::fs::File;
use std::io;
use std::path::Path;
""" + core
            else:
                text = text.replace("use crate::store::{Row, Snapshot};", "use super::store::{Row, Snapshot};")
            (src/variant/filename).write_text(text)
    (src/"search_contract.rs").write_text(source("src/file_intelligence/search_contract.rs"))
    framed = source("src/file_intelligence/framed_session.rs")
    check = re.search(r"pub\(super\) fn check\(.*?\n}",framed,re.S)[0]
    (src/"framed_session.rs").write_text("use std::{io,sync::atomic::{AtomicBool,Ordering},time::Instant};\n"+check)
    windows = source("src/file_intelligence/windows.rs")
    fold = re.search(r"pub\(super\) fn fold\(.*?\n}",windows,re.S)[0]
    (src/"windows_scan.rs").write_text(fold)
    (src/"main.rs").write_text(Path(__file__).with_name("fixture.rs").read_text())
    (out/"Cargo.toml").write_text('''[package]
name="fidx-byte-query-fixture"
version="0.1.0"
edition="2021"
[dependencies]
memchr="=2.8.3"
serde={version="1",features=["derive"]}
serde_json="=1.0.154"
sha2="=0.10.9"
[profile.release]
opt-level=3
lto="thin"
codegen-units=1
''')

if __name__=="__main__":
    p=argparse.ArgumentParser();p.add_argument('repo',type=Path);p.add_argument('out',type=Path);a=p.parse_args()
    generate(a.repo.resolve(),a.out.resolve())
