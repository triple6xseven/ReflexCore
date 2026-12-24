"""Generate exact revision functions with explicit portable OS/Git fixtures."""
from pathlib import Path
import hashlib, sys
base=Path(sys.argv[1]).read_text()
new=Path(sys.argv[2]).read_text()
dest=Path(__file__).parent / "src"
for label, text in [("before_revision",base),("after_revision",new)]:
    field=text[text.index("fn field("):text.index("type Inputs =")]
    revision=text[text.index("fn revision("):text.index("pub(crate) fn run(")]
    if label=="after_revision":
        helper=text[text.index("fn observation_names"):text.index("fn revision(")]
    else:
        helper=""
    revision=revision.replace("fn revision(", "pub fn revision(", 1).replace("m.file_attributes() & 0x400 != 0", "m.file_type().is_symlink()").replace("fs::symlink_metadata(&path)", "metadata(&path)")
    fixtures=r'''
use std::{path::Path, fs, io::Read};
use sha2::{Sha256, Digest};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Inputs = std::collections::BTreeMap<String,String>;
const COMMON: &[&str] = &[];
pub static PROBES: AtomicUsize = AtomicUsize::new(0);
fn metadata(path: &Path) -> std::io::Result<fs::Metadata> {
    PROBES.fetch_add(1,Relaxed);
    fs::symlink_metadata(path)
}
fn scope_paths(_: &str) -> Result<Vec<String>> {Ok(vec![])}
fn git(args: &[&str]) -> Result<Vec<u8>> {
    // Deterministic generated index witness; not real Git or Windows behavior.
    let mut bytes=Vec::new();
    for arg in args {bytes.extend_from_slice(arg.as_bytes());bytes.push(0);}
    Ok(bytes)
}
'''
    (dest/(label+".rs")).write_text(fixtures+field+helper+revision)
