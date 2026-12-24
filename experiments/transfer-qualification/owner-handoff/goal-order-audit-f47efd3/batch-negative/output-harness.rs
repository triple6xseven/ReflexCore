mod audit {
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

fn safe_name(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    let device = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$"
    ) || ["COM", "LPT"].iter().any(|p| {
        stem.strip_prefix(p).is_some_and(|n| {
            n.len() == 1 && n.as_bytes()[0].is_ascii_digit() || matches!(n, "¹" | "²" | "³")
        })
    });
    !device
        && !name.is_empty()
        && !name.ends_with([' ', '.'])
        && !name
            .chars()
            .any(|c| c.is_control() || "<>:\"|?*".contains(c))
}
pub(crate) fn index_name(name: &str) -> bool {
    safe_name(name) && !name.contains(['\\', '/'])
}

fn invalid() -> io::Error {
    io::Error::from(io::ErrorKind::InvalidInput)
}

// Renaming a delete-on-close file would delete the finished output.
// Keep that handle out of the ordinary rename path entirely.
enum Pending {
    Link { file: File, path: PathBuf },
    Rename(StagedFile),
}

pub(super) struct OutputStage<'a> {
    directory: &'a Directory,
    pending: Pending,
}

impl<'a> OutputStage<'a> {
    pub(super) fn create(directory: &'a Directory, name: &str) -> io::Result<Self> {
        if !index_name(name) {
            return Err(invalid());
        }
        let path = directory.path.join(name);
        let pending = if directory.is_ntfs()? {
            Pending::Link {
                file: StagedFile::temporary(&path)?,
                path,
            }
        } else {
            Pending::Rename(StagedFile::create(path)?)
        };
        Ok(Self { directory, pending })
    }

    pub(super) fn writer(&self) -> &File {
        match &self.pending {
            Pending::Link { file, .. } => file,
            Pending::Rename(stage) => &stage.file,
        }
    }

    pub(super) fn path(&self) -> &Path {
        match &self.pending {
            Pending::Link { path, .. } => path,
            Pending::Rename(stage) => &stage.path,
        }
    }

    fn commit(&mut self, output: &Path) -> io::Result<()> {
        let leaf = output
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| index_name(s))
            .ok_or_else(invalid)?;
        if self.directory.path.join(leaf) != output {
            return Err(invalid());
        }
        match &mut self.pending {
            Pending::Link { file, .. } => link_new(file, self.directory.index_handle()?, leaf),
            Pending::Rename(stage) => stage.publish(output),
        }
    }

    /// Only a pre-commit failure returns Err. Once a name exists the caller
    /// must treat any missing or mismatched readback as an uncertain result.
    pub(super) fn publish(mut self, output: &Path) -> io::Result<Option<File>> {
        self.commit(output)?;
        // Keep the object alive across writer close to prevent ID reuse.
        // The temporary link must be gone before the single-link check.
        let hold = open(output, true, 7).ok();
        drop(self);
        Ok(hold.and_then(|_pin| open(output, true, 1).ok()))
    }
}


fn check_reader(mut reader: File, id: FileIdentity, length: u64) -> Checked<(File, String)> {
    if ordinary(&reader)? != id || reader.metadata().map_err(|_| MISMATCH)?.len() != length {
        return Err(MISMATCH);
    }
    let hash = digest_reader(&mut reader, length)?;
    reader.rewind().map_err(|_| MISMATCH)?;
    Ok((reader, hash))
}


#[cfg(test)]
mod tests{
    use super::*;
    use std::sync::atomic::{AtomicU64,Ordering};
    static NEXT:AtomicU64=AtomicU64::new(0);
    const DATA:&[u8]=b"fixture owned complete image bytes";
    struct Fixture{root:PathBuf,dir:Directory}
    impl Fixture{
        fn new(ntfs:bool)->Self{
            FAIL_HOLD.with(|v|v.set(false));FAIL_FINAL.with(|v|v.set(false));
            REPLACE_FINAL_EQUAL.with(|v|v.set(false));HOLD_OPEN.with(|v|v.set(false));
            EVENTS.with(|e|e.borrow_mut().clear());
            let id=NEXT.fetch_add(1,Ordering::Relaxed);
            let root=std::env::temp_dir().join(format!("reflex-batch-output-audit-{}-{id}",std::process::id()));
            fs::create_dir(&root).unwrap();
            fs::write(root.join("unrelated.partial"),b"neighbor").unwrap();
            let dir=Directory::new(root.clone(),ntfs);
            Self{root,dir}
        }
        fn stage(&self)->OutputStage<'_>{
            let stage=OutputStage::create(&self.dir,"stage.partial").unwrap();
            stage.writer().write_all(DATA).unwrap();
            stage
        }
        fn verify_neighbor(&self){
            assert_eq!(fs::read(self.root.join("unrelated.partial")).unwrap(),b"neighbor");
            assert!(!self.root.join("stage.partial").exists());
        }
    }
    impl Drop for Fixture{
        fn drop(&mut self){fs::remove_dir_all(&self.root).unwrap();}
    }
    #[test]
    fn exact_publish_rejects_late_collision_without_replacing_winner(){
        for ntfs in [false,true]{
            let f=Fixture::new(ntfs);
            let stage=f.stage();
            let dest=f.root.join("result.png");
            fs::write(&dest,b"winner").unwrap();
            assert!(stage.publish(&dest).is_err());
            assert_eq!(fs::read(dest).unwrap(),b"winner");
            f.verify_neighbor();
        }
    }
    #[test]
    fn commit_rejects_wrong_parent_and_reserved_leaf_before_any_commit(){
        for ntfs in [false,true]{
            for leaf in ["sub/result.png","CON.txt","../result.png","result.png."]{
                let f=Fixture::new(ntfs);
                fs::create_dir(f.root.join("sub")).unwrap();
                // Parent traversal fixture never writes outside its owned root.
                let at=if leaf.starts_with("../"){f.root.join("sub").join(leaf)}else{f.root.join(leaf)};
                if leaf.starts_with("../"){
                    // Path component alias: the output's parent is lexically
                    // sub/.., not the exact directory path.
                    assert_ne!(at,f.root.join("result.png"));
                }
                let stage=f.stage();
                assert!(stage.publish(&at).is_err(),"{leaf}");
                assert!(!at.exists());
                assert!(!EVENTS.with(|e|e.borrow().contains(&"commit_no_replace")));
                f.verify_neighbor();
            }
        }
    }
    #[test]
    fn hold_or_final_reopen_failure_after_commit_is_unknown_not_err(){
        for ntfs in [false,true]{
            for hold in [false,true]{
                let f=Fixture::new(ntfs);
                if hold{FAIL_HOLD.with(|v|v.set(true));}
                else{FAIL_FINAL.with(|v|v.set(true));}
                let stage=f.stage();
                let dest=f.root.join("result.png");
                assert!(stage.publish(&dest).unwrap().is_none());
                assert_eq!(fs::read(dest).unwrap(),DATA);
                f.verify_neighbor();
            }
        }
    }
    #[test]
    fn equal_byte_replacement_during_reopen_never_qualifies_as_original(){
        for ntfs in [false,true]{
            let f=Fixture::new(ntfs);
            let stage=f.stage();
            let id=ordinary(stage.writer()).unwrap();
            REPLACE_FINAL_EQUAL.with(|v|v.set(true));
            let dest=f.root.join("result.png");
            let reader=stage.publish(&dest).unwrap().unwrap();
            let replacement=ordinary(&reader).unwrap();
            assert_ne!(replacement,id);
            // Exact caller check_reader (identity and length gate) rejects.
            assert!(check_reader(reader,id,DATA.len() as u64).is_err());
            assert_eq!(fs::read(dest).unwrap(),DATA);
            assert!(EVENTS.with(|e|{
                let e=e.borrow();
                let final_at=e.iter().position(|v|*v=="open_final").unwrap();
                let drop_at=e.iter().position(|v|*v=="drop_hold").unwrap();
                final_at<drop_at
            }));
            f.verify_neighbor();
        }
    }
    #[test]
    fn genuine_published_bytes_pass_identity_length_readback_in_both_standins(){
        for ntfs in [false,true]{
            let f=Fixture::new(ntfs);
            let stage=f.stage();
            let id=ordinary(stage.writer()).unwrap();
            let dest=f.root.join("result.png");
            let reader=stage.publish(&dest).unwrap().unwrap();
            let (mut verified,_)=check_reader(reader,id,DATA.len() as u64).unwrap();
            let mut actual=Vec::new();
            verified.read_to_end(&mut actual).unwrap();
            assert_eq!(actual,DATA);
            f.verify_neighbor();
        }
    }
}

}
