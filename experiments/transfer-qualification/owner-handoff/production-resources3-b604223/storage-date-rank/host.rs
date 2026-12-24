use std::{fs::{self,File},io,path::{Path,PathBuf},os::unix::fs::MetadataExt,sync::{atomic::{AtomicU64,AtomicBool,Ordering},Mutex}};
pub static ROOT:AtomicU64=AtomicU64::new(0);
pub static ID:AtomicU64=AtomicU64::new(0);
pub static CAP:AtomicU64=AtomicU64::new(0);
pub static CAPACITY_SAMPLE:Mutex<Option<(u64,u64)>>=Mutex::new(None);
// A separate writer runs between load_scope and ranked queries in the reader.
pub static WRITE_ON_CAPACITY:AtomicBool=AtomicBool::new(false);
pub static WRITER:Mutex<Option<PathBuf>>=Mutex::new(None);
pub fn counts()->[u64;3]{[ROOT.load(Ordering::Relaxed),ID.load(Ordering::Relaxed),CAP.load(Ordering::Relaxed)]}
pub struct FileIdentity(u64,[u8;16]);
impl FileIdentity{pub fn parts(self)->(u64,[u8;16]){(self.0,self.1)}}
pub struct Directory{pub path:PathBuf,file:File}
impl Directory {pub fn index_handle(&self)->io::Result<&File>{Ok(&self.file)}}
pub fn scope(path:&Path)->io::Result<Directory>{
    ROOT.fetch_add(1,Ordering::Relaxed);
    let prior=fs::symlink_metadata(path)?;
    if !prior.is_dir()||prior.file_type().is_symlink(){return Err(io::ErrorKind::InvalidData.into())}
    let file=File::open(path)?;
    let current=file.metadata()?;
    if prior.dev()!=current.dev()||prior.ino()!=current.ino()||!current.is_dir(){return Err(io::ErrorKind::InvalidData.into())}
    Ok(Directory{path:path.to_owned(),file})
}
pub fn object_identity(file:&File)->io::Result<FileIdentity>{
    ID.fetch_add(1,Ordering::Relaxed);
    let m=file.metadata()?;let mut id=[0;16];
    id[..8].copy_from_slice(&m.dev().to_le_bytes());id[8..].copy_from_slice(&m.ino().to_le_bytes());
    Ok(FileIdentity(m.dev(),id))
}
pub fn init_capacity(directory:&Path){
    use std::{ffi::CString,os::unix::ffi::OsStrExt};
    let path=CString::new(directory.as_os_str().as_bytes()).unwrap();
    let mut info=std::mem::MaybeUninit::<libc::statvfs>::zeroed();
    assert_eq!(unsafe{libc::statvfs(path.as_ptr(),info.as_mut_ptr())},0);
    let info=unsafe{info.assume_init()};
    *CAPACITY_SAMPLE.lock().unwrap()=Some((info.f_blocks*info.f_frsize,info.f_bavail*info.f_frsize));
}
pub fn capacity(_: &Directory)->(Option<u64>,Option<u64>){
    CAP.fetch_add(1,Ordering::Relaxed);
    if WRITE_ON_CAPACITY.swap(false,Ordering::Relaxed){
        let writer=rusqlite::Connection::open(WRITER.lock().unwrap().as_ref().unwrap()).unwrap();
        writer.execute("UPDATE entry SET modified=999999999 WHERE id=1",[]).unwrap();
        writer.execute("UPDATE scope SET generation=generation+1 WHERE id=1",[]).unwrap();
    }
    let sample=CAPACITY_SAMPLE.lock().unwrap().unwrap();
    (Some(sample.0),Some(sample.1))
}
