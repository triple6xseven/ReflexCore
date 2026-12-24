use std::{fs::{self,File,OpenOptions},io,path::{Path,PathBuf},os::unix::fs::{MetadataExt,OpenOptionsExt},os::fd::AsRawFd,sync::{atomic::{AtomicU64,AtomicBool,Ordering},Mutex}};
pub static ROOT_PINS:AtomicU64=AtomicU64::new(0);
pub static ID_CHECKS:AtomicU64=AtomicU64::new(0);
pub static ATTR_OPENS:AtomicU64=AtomicU64::new(0);
pub static REOPENS:AtomicU64=AtomicU64::new(0);
pub static METADATA:AtomicU64=AtomicU64::new(0);
pub static LINKS:AtomicU64=AtomicU64::new(0);
pub static READ_BYTES:AtomicU64=AtomicU64::new(0);
pub static CHANGE_GENERATION:AtomicBool=AtomicBool::new(false);
pub static WRITER:Mutex<Option<PathBuf>>=Mutex::new(None);
pub fn counts()->[u64;7]{[ROOT_PINS.load(Ordering::Relaxed),ID_CHECKS.load(Ordering::Relaxed),ATTR_OPENS.load(Ordering::Relaxed),REOPENS.load(Ordering::Relaxed),METADATA.load(Ordering::Relaxed),LINKS.load(Ordering::Relaxed),READ_BYTES.load(Ordering::Relaxed)]}
pub fn record_bytes(n:usize){READ_BYTES.fetch_add(n as u64,Ordering::Relaxed);}
pub struct FileIdentity(u64,[u8;16]);
impl FileIdentity{pub fn parts(self)->(u64,[u8;16]){(self.0,self.1)}}
pub struct Directory{pub path:PathBuf,file:File}
impl Directory {pub fn index_handle(&self)->io::Result<&File>{Ok(&self.file)}}
pub fn scope(path:&Path)->io::Result<Directory>{
    ROOT_PINS.fetch_add(1,Ordering::Relaxed);
    let prior=fs::symlink_metadata(path)?;
    if !prior.is_dir()||prior.file_type().is_symlink(){return Err(io::ErrorKind::InvalidData.into())}
    let file=OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW|libc::O_DIRECTORY).open(path)?;
    let current=file.metadata()?;
    if prior.dev()!=current.dev()||prior.ino()!=current.ino()||!current.is_dir(){return Err(io::ErrorKind::InvalidData.into())}
    Ok(Directory{path:path.to_owned(),file})
}
pub fn object_identity(file:&File)->io::Result<FileIdentity>{
    ID_CHECKS.fetch_add(1,Ordering::Relaxed);
    let m=file.metadata()?;let mut id=[0;16];
    id[..8].copy_from_slice(&m.dev().to_le_bytes());id[8..].copy_from_slice(&m.ino().to_le_bytes());Ok(FileIdentity(m.dev(),id))
}
pub fn open(path:&Path,_read:bool,_share:u32)->io::Result<File>{
    ATTR_OPENS.fetch_add(1,Ordering::Relaxed);
    OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK).open(path)
}
pub fn unique_link(file:&File)->io::Result<bool>{LINKS.fetch_add(1,Ordering::Relaxed);Ok(file.metadata()?.nlink()==1)}
pub fn reopen(file:&File)->io::Result<File>{
    REOPENS.fetch_add(1,Ordering::Relaxed);
    if CHANGE_GENERATION.swap(false,Ordering::Relaxed){
        let writer=rusqlite::Connection::open(WRITER.lock().unwrap().as_ref().unwrap()).unwrap();
        writer.execute("UPDATE scope SET generation=generation+1 WHERE id=1",[]).unwrap();
    }
    File::open(format!("/proc/self/fd/{}",file.as_raw_fd()))
}
pub struct Observation{pub directory:bool,pub size:Option<i64>,pub created:Option<i64>,pub modified:Option<i64>,pub attributes:u32}
pub fn observe_handle(_name:String,file:&File)->io::Result<Observation>{
    METADATA.fetch_add(1,Ordering::Relaxed);
    let m=file.metadata()?;
    Ok(Observation{directory:m.is_dir(),size:m.is_file().then_some(m.len() as i64),created:Some(m.ctime()*1000+m.ctime_nsec()/1_000_000),
        modified:Some(m.mtime()*1000+m.mtime_nsec()/1_000_000),attributes:if m.is_dir(){16}else{32}})
}
