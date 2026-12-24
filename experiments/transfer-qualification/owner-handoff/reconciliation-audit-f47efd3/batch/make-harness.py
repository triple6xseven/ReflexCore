import sys
from pathlib import Path
base=Path(sys.argv[1]).read_text()
prefix='''use std::io::{self, BufRead, Cursor, Seek, Write};
use std::sync::atomic::{AtomicBool, Ordering};
type Checked<T> = Result<T, &'static str>;
const INVALID: &str = "invalid WebP";
const META: &str = "metadata refused";
const WRITE: &str = "write failure";
const MISMATCH: &str = "PNG readback did not match the decoded source.";
const CANCEL: &str = "Cancelled before publication.";
mod media {
    // Exact dimension and buffer limits. The tiny image tests do not enter
    // Windows host-memory sampling (that branch starts past 8M pixels).
    pub fn valid_dimensions(w: u32,h:u32)->bool { (1..=8192).contains(&w) && (1..=8192).contains(&h) && w*h <= 3840*2160 }
    pub fn check_decode_budget(w:u32,h:u32)->super::Checked<()> { if !valid_dimensions(w,h) || w*h>8_000_000 { return Err(super::INVALID); } Ok(()) }
    pub fn image_buffer(w:u32,h:u32,count:Option<usize>)->super::Checked<Vec<u8>> { if !valid_dimensions(w,h) { return Err(super::INVALID); } let len=count.filter(|&n|(1..=(w*h*4) as usize).contains(&n)).ok_or(super::INVALID)?; let mut bytes=Vec::new(); bytes.try_reserve_exact(len).map_err(|_|"memory")?; bytes.resize(len,0); Ok(bytes) }
}
'''
# Pull exact active, chunk, inspect and Image source + tests.
embedded = base[base.index('fn active('):base.index('\nfn ordinary(')]
tests=base[base.index('#[cfg(test)]\nmod tests'):]
Path('src/lib.rs').write_text(prefix+embedded+'\n'+tests)
