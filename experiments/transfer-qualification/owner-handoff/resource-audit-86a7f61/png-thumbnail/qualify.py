"""Generate exact before/after PNG frame host fixture."""
from pathlib import Path
import argparse,subprocess
BASE="86a7f616e5687d5d364f6625624a842770183b58"
TARGET="src/batch/shelf/inventory/thumbnail.rs"
def generate(repo:Path,out:Path):
    def source(path): return subprocess.check_output(["git","-C",str(repo),"show",f"{BASE}:{path}"]).decode()
    def sub(s,a,b):return s[s.index(a):s.index(b,s.index(a)+1)]
    out.mkdir(parents=True,exist_ok=False);src=out/"src";src.mkdir();checkout=out/"checkout"
    p=checkout/TARGET;p.parent.mkdir(parents=True);before=source(TARGET);p.write_text(before)
    patch=Path(__file__).with_name("streamed-png-thumbnail.patch").resolve()
    for args in (["--check"],[]):subprocess.run(["git","apply",*args,str(patch)],cwd=checkout,check=True)
    after=p.read_text()
    for name,text in (("before",before),("after",after)):
        # Keep actual PNG/new streaming, generic decode dispatch, frame digest
        # and both Stamp check callsites. Release/IPC journal excluded from host fixture.
        content='use super::*;\n'+sub(text,'use base64::','pub(super) fn render(')
        content+=text[text.index('#[cfg(test)]\nmod tests'):]+'''
pub fn subject(ext:&str,bytes:Vec<u8>,w:u32,h:u32)->Checked<Vec<f32>>{
    Ok(subject_pixels(ext,bytes,w,h)?.0)
}
'''
        # original 'use super::*' is before base64 line; avoid shadowing
        (src/(name+".rs")).write_text(content)
    photo=source("src/browser_media/photo.rs")
    (src/"media.rs").write_text('''use super::*;
const INVALID:&str="invalid";
const PIXEL_LIMIT:u32=3840*2160;
const LEGACY_PIXELS:u32=8_000_000;
pub fn decode_jpeg(_: &[u8],_:Option<(u32,u32)>)->Checked<(u32,u32,Vec<u8>)>{panic!("PNG-only host qualification")}
'''+sub(photo,"pub(crate) const MEMORY:", "#[derive(Clone, Copy, PartialEq, Eq)]"))
    pixels=source("src/vision/clip/pixels.rs").replace("pub(super) Vec<f32>","pub(crate) Vec<f32>")
    (src/"pixels.rs").write_text(pixels)
    (src/"main.rs").write_text(Path(__file__).with_name("fixture.rs").read_text())
    (out/"Cargo.toml").write_text('''[package]
name="stream-png-thumb-fixture"
version="0.1.0"
edition="2021"
[dependencies]
png="=0.18.1"
sha2="=0.10.9"
base64="=0.22.1"
serde_json="=1.0.154"
flate2="=1.1.11"
crc32fast="=1.5.6"
libc="=0.2.191"
[profile.release]
opt-level=3
lto="thin"
codegen-units=1
''')
if __name__=="__main__":
    p=argparse.ArgumentParser();p.add_argument("repo",type=Path);p.add_argument("out",type=Path);a=p.parse_args()
    generate(a.repo.resolve(),a.out.resolve())
