// Portable exact publication-control-flow check with POSIX owned file stand-ins.
// This is NOT a native Windows DELETE_ON_CLOSE or NTFS sharing test.
#![allow(dead_code)]
use std::{cell::{Cell,RefCell}, fs, io::{self,Write,Read,Seek,SeekFrom},
          path::{Path,PathBuf}, os::unix::fs::MetadataExt};
type Checked<T> = Result<T,&'static str>;
const MISMATCH:&str="readback mismatch";
const REFUSED:&str="foreign reader";
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct FileIdentity(u64,u64);
thread_local!{
    static FAIL_HOLD:Cell<bool>=const{Cell::new(false)};
    static FAIL_FINAL:Cell<bool>=const{Cell::new(false)};
    static REPLACE_FINAL_EQUAL:Cell<bool>=const{Cell::new(false)};
    static HOLD_OPEN:Cell<bool>=const{Cell::new(false)};
    static EVENTS:RefCell<Vec<&'static str>>=const{RefCell::new(Vec::new())};
}
fn event(s:&'static str){EVENTS.with(|e|e.borrow_mut().push(s));}
struct File{
    inner:fs::File,path:PathBuf,delete_on_drop:bool,is_hold:bool,
}
impl File{
    fn new(path:&Path,delete_on_drop:bool)->io::Result<Self>{
        let inner=fs::OpenOptions::new().read(true).write(true).create_new(true).open(path)?;
        Ok(Self{inner,path:path.to_owned(),delete_on_drop,is_hold:false})
    }
    fn write_all(&self,bytes:&[u8])->io::Result<()>{(&self.inner).write_all(bytes)}
    fn metadata(&self)->io::Result<fs::Metadata>{self.inner.metadata()}
}
impl Read for File{
    fn read(&mut self,buf:&mut[u8])->io::Result<usize>{self.inner.read(buf)}
}
impl Seek for File{
    fn seek(&mut self,pos:SeekFrom)->io::Result<u64>{self.inner.seek(pos)}
}
impl Drop for File{
    fn drop(&mut self){
        if self.delete_on_drop{
            fs::remove_file(&self.path).unwrap();
            event("drop_stage_only");
        }
        if self.is_hold{
            HOLD_OPEN.with(|h|h.set(false));
            event("drop_hold");
        }
    }
}
struct Directory{path:PathBuf,parent:File,ntfs:bool}
impl Directory{
    fn new(path:PathBuf,ntfs:bool)->Self{
        let parent=File{inner:fs::File::open(&path).unwrap(),path:path.clone(),delete_on_drop:false,is_hold:false};
        Self{path,parent,ntfs}
    }
    fn is_ntfs(&self)->io::Result<bool>{Ok(self.ntfs)}
    fn index_handle(&self)->io::Result<&File>{Ok(&self.parent)}
}
struct StagedFile{file:File,path:PathBuf,published:bool}
impl StagedFile{
    fn temporary(path:&Path)->io::Result<File>{File::new(path,true)}
    fn create(path:PathBuf)->io::Result<Self>{
        let file=File::new(&path,false)?;
        Ok(Self{file,path,published:false})
    }
    // A POSIX hardlink+unlink here is a stand-in for no-replace rename.
    fn publish(&mut self,output:&Path)->io::Result<()>{
        fs::hard_link(&self.path,output)?;
        fs::remove_file(&self.path)?;
        self.published=true;
        event("commit_no_replace");
        Ok(())
    }
}
impl Drop for StagedFile{
    fn drop(&mut self){
        if !self.published{
            fs::remove_file(&self.path).unwrap();
            event("drop_stage_only");
        }
    }
}
// Portable no-replace stand-in ONLY; real code calls NtSetInformationFile.
fn link_new(file:&File,parent:&File,leaf:&str)->io::Result<()>{
    fs::hard_link(&file.path,parent.path.join(leaf))?;
    event("commit_no_replace");
    Ok(())
}
fn open(path:&Path,_read:bool,share:u32)->io::Result<File>{
    if share==7{
        event("open_hold");
        if FAIL_HOLD.with(Cell::get){return Err(io::Error::other("injected hold failure"))}
    }else if share==1{
        event("open_final");
        assert!(HOLD_OPEN.with(Cell::get),"original hold dropped before final reopen");
        if FAIL_FINAL.with(Cell::get){return Err(io::Error::other("injected reopen failure"))}
        if REPLACE_FINAL_EQUAL.with(Cell::get){
            let contents=fs::read(path)?;
            fs::remove_file(path)?;
            fs::write(path,contents)?;
            event("equal_byte_replacement");
        }
    }else{
        panic!("unexpected share mode");
    }
    let inner=fs::File::open(path)?;
    if share==7{HOLD_OPEN.with(|h|h.set(true));}
    Ok(File{inner,path:path.to_owned(),delete_on_drop:false,is_hold:share==7})
}
fn ordinary(file:&File)->Checked<FileIdentity>{
    let m=file.metadata().map_err(|_|REFUSED)?;
    if !m.is_file() || m.nlink()!=1 {return Err(REFUSED)}
    Ok(FileIdentity(m.dev(),m.ino()))
}
// The identity check is the property under test; caller's real SHA-256
// comparison is not replaced as a claimed crypto test. Read exact bytes.
fn digest_reader(file:&mut File,length:u64)->Checked<String>{
    let mut bytes=Vec::new();
    file.read_to_end(&mut bytes).map_err(|_|MISMATCH)?;
    if bytes.len() as u64!=length {return Err(MISMATCH)}
    Ok(bytes.iter().map(|b|format!("{b:02x}")).collect())
}
