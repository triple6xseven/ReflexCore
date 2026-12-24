#![allow(non_snake_case)]
use std::{fs::{self,File,Metadata,ReadDir},io,path::Path,sync::atomic::{AtomicU64,AtomicBool,Ordering},os::unix::fs::MetadataExt};
pub static READ_DIR:AtomicU64=AtomicU64::new(0);
pub static META:AtomicU64=AtomicU64::new(0);
pub static OPEN:AtomicU64=AtomicU64::new(0);
pub static ID:AtomicU64=AtomicU64::new(0);
pub static SWAP:AtomicBool=AtomicBool::new(false);
pub fn counts()->[u64;4]{[READ_DIR.load(Ordering::Relaxed),META.load(Ordering::Relaxed),OPEN.load(Ordering::Relaxed),ID.load(Ordering::Relaxed)]}
pub fn read_dir(path:&Path)->io::Result<ReadDir>{READ_DIR.fetch_add(1,Ordering::Relaxed);fs::read_dir(path)}
pub fn metadata(path:&Path)->io::Result<Metadata>{META.fetch_add(1,Ordering::Relaxed);fs::symlink_metadata(path)}
pub struct FileIdentity(u64,[u8;16]);
impl FileIdentity{pub fn parts(self)->(u64,[u8;16]){(self.0,self.1)}}
fn file_id(m:&Metadata)->FileIdentity{
    let mut id=[0;16];id[..8].copy_from_slice(&m.dev().to_le_bytes());id[8..].copy_from_slice(&m.ino().to_le_bytes());FileIdentity(m.dev(),id)
}
pub fn object_identity(file:&File)->io::Result<FileIdentity>{ID.fetch_add(1,Ordering::Relaxed);Ok(file_id(&file.metadata()?))}
pub fn open_directory(path:&Path)->io::Result<File>{
    OPEN.fetch_add(1,Ordering::Relaxed);
    let prior=metadata(path)?;if !prior.is_dir()||prior.file_type().is_symlink(){return Err(io::ErrorKind::InvalidData.into())}
    let fd=File::open(path)?;let current=fd.metadata()?;
    if prior.dev()!=current.dev()||prior.ino()!=current.ino()||!current.is_dir(){return Err(io::ErrorKind::InvalidData.into())}Ok(fd)
}
pub trait MetadataCompat{
    fn file_attributes(&self)->u32;
    fn file_size(&self)->u64;
    fn creation_time(&self)->u64;
    fn last_write_time(&self)->u64;
}
const EPOCH:i64=116_444_736_000_000_000;
impl MetadataCompat for Metadata{
    fn file_attributes(&self)->u32{if self.file_type().is_symlink(){0x400}else if self.is_dir(){16}else{32}}
    fn file_size(&self)->u64{self.len()}
    fn creation_time(&self)->u64{(EPOCH+self.ctime()*10_000_000+self.ctime_nsec()/100)as u64}
    fn last_write_time(&self)->u64{(EPOCH+self.mtime()*10_000_000+self.mtime_nsec()/100)as u64}
}
#[derive(Clone,Copy)]pub struct Identifier{pub Identifier:[u8;16]}
#[derive(Clone,Copy)]pub struct Native{pub FileAttributes:u32,pub FileId:Identifier,pub EndOfFile:i64,pub CreationTime:i64,pub LastWriteTime:i64}
impl Native{
    pub fn capture(m:&Metadata)->Self{Self{FileAttributes:m.file_attributes(),FileId:Identifier{Identifier:file_id(m).1},EndOfFile:m.len() as i64,CreationTime:m.creation_time()as i64,LastWriteTime:m.last_write_time()as i64}}
}
// Explicitly replace the directory after capturing its old identity,
// only in a generated fixture and only when armed by the test.
pub fn maybe_replace(path:&Path,name:&str)->io::Result<()>{
    if name=="replace-child"&&SWAP.swap(false,Ordering::Relaxed){
        let original=path.join(name);let retired=path.parent().unwrap().join("retired-original");
        fs::rename(&original,&retired)?;fs::create_dir(&original)?;fs::write(original.join("new.txt"),b"new")?;
    }Ok(())
}
