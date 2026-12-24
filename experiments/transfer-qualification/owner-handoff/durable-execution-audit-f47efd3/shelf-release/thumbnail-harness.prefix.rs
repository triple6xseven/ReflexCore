// Real codecs and SHA256 from the exact locked dependency versions. The
// portable stand-ins are file stamps and resource headroom only.
use std::{fs::File,io::{Read,Cursor},path::Path};
use serde_json::json;
use sha2::{Sha256,Digest};
type Checked<T>=Result<T,&'static str>;
const INVALID:&str="invalid source";
const META:&str="metadata";
const UNAVAILABLE:&str="unavailable";
const MAX_SOURCE:u64=8*1024*1024;
mod media;
mod neural_runtime {
    pub struct Room { pub available:usize,pub commit:usize }
    pub fn local_resource_headroom()->Result<Room,()> { Ok(Room{available:512*1024*1024,commit:512*1024*1024}) }
}
#[derive(PartialEq,Eq,Debug)]
struct Stamp { id:(u64,u64), bytes:u64, modified:(i64,i64) }
impl Stamp {
    fn capture(file:&File)->Option<Self> {
        use std::os::unix::fs::MetadataExt;
        let meta=file.metadata().ok()?;
        if !meta.is_file() || meta.nlink()!=1 {return None;}
        Some(Self{id:(meta.dev(),meta.ino()),bytes:meta.len(),modified:(meta.mtime(),meta.mtime_nsec())})
    }
}
