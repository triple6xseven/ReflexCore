// Portable boundary witness, not a Windows or OS pinning test.
// The real execute_owned_copy and terminal checking routines are extracted.
#![allow(dead_code)]
use std::{cell::{Cell, RefCell}, fs, io::Write, path::{Path,PathBuf},
          time::{Duration,Instant,SystemTime}, sync::atomic::{AtomicU64,Ordering}};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const STEPS:[u8;4]=[0,1,2,3];
static NEXT:AtomicU64=AtomicU64::new(1);

#[derive(Clone,Copy,Debug)]enum Injection{None,Stop,Deadline,SourceVerifierFailure}
thread_local!{
    static ROOT:RefCell<Option<PathBuf>>=const{RefCell::new(None)};
    static INJECTION:Cell<Injection>=const{Cell::new(Injection::None)};
    static DEADLINE:Cell<Option<Instant>>=const{Cell::new(None)};
}
fn fixture_folder()->PathBuf { ROOT.with(|r| r.borrow().as_ref().unwrap().join("source")) }

mod task_integrity {
    use super::Result;
    #[derive(Debug,PartialEq,Eq)]pub enum Fault{Cancelled,PreconditionFailed}
    impl std::fmt::Display for Fault{
        fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{write!(f,"{self:?}")}
    }
    impl std::error::Error for Fault{}
    // Direct owned-copy explicitly rejects queue manifest. The real scoped
    // cancellation checker returns false when no queue manifest exists.
    pub fn check_cancel()->Result<()> { assert!(std::env::var_os("REFLEXCORE_QUEUE_MANIFEST").is_none());Ok(()) }
}
mod local_files {
    use super::{Path,PathBuf,fs};
    use std::os::unix::fs::MetadataExt;
    #[derive(Clone,Copy,PartialEq,Eq,Debug)]pub struct FileIdentity(u64,u64);
    pub struct Directory;
    impl Directory{pub fn require_ntfs(&self)->super::Result<()> {Ok(())}}
    // No Windows sharing/NTFS claims. The stub uses a fresh owned fixture.
    pub fn target(path:&Path)->super::Result<(Directory,PathBuf)>{Ok((Directory,path.to_owned()))}
    pub fn open(path:&Path,_read:bool,_share:u32)->std::io::Result<fs::File>{fs::File::open(path)}
    pub fn file_identity(file:&fs::File)->std::io::Result<FileIdentity>{
        let m=file.metadata()?;Ok(FileIdentity(m.dev(),m.ino()))
    }
}
mod saved_text {
    use super::*;
    pub struct Binding;
    pub static BINDING:Binding=Binding;
    pub fn winforms_folder(run:&str)->Result<PathBuf>{
        if run.len()!=56 || !run.bytes().all(|c|c.is_ascii_hexdigit()) {
            return Err(task_integrity::Fault::PreconditionFailed.into());
        }
        Ok(fixture_folder())
    }
    impl Binding{
        // Actual synthetic file read with deterministic final-readback fault.
        // This replaces the Windows-specific readback, not the terminal logic.
        pub fn verify_winforms(&self,run:&str,expected:&str)->Result<()> {
            let actual=fs::read(winforms_folder(run)?.join("saved.txt"))?;
            if actual!=expected.as_bytes(){return Err("unexpected synthetic source".into());}
            match INJECTION.with(Cell::get) {
                Injection::None=>{},
                Injection::Stop=>fs::write("data/bridge/global-stop.signal",b"fixture stop")?,
                Injection::Deadline=>{
                    let at=DEADLINE.with(Cell::get).unwrap();
                    while Instant::now()<at {std::thread::sleep(Duration::from_millis(1));}
                }
                Injection::SourceVerifierFailure=>return Err("unavailable synthetic final readback".into()),
            }
            Ok(())
        }
    }
}
use saved_text::Binding;
#[derive(Clone,Copy)]enum Editor{BackgroundWinforms}
#[derive(Clone,Copy)]enum Goal{Copy}
struct CopyCapabilities;
impl CopyCapabilities{const OWNED_WINFORMS_PREVIEW:Self=Self;}
impl Editor{fn bind(self,_goal:Goal)->Result<&'static Binding>{Ok(&saved_text::BINDING)}}
struct Target{path:PathBuf,suffix:String}
enum Targets{Copy(Target)}
impl Targets{fn first(&self)->&Target{let Self::Copy(t)=self;t}}
struct Intent{editor:Editor,targets:Targets,grants:CopyCapabilities}
struct ValidatedIntent(Intent);
impl Intent{fn validate(self)->Result<ValidatedIntent>{Ok(ValidatedIntent(self))}}
impl ValidatedIntent{
    fn targets(&self)->&Targets{&self.0.targets}
    fn try_map_paths(mut self,prepare:impl FnOnce(&Target,Option<&Target>)->Result<PathBuf>)->Result<Self>{
        let Targets::Copy(t)=&mut self.0.targets;
        t.path=prepare(t,None)?;
        Ok(self)
    }
    fn editor(&self)->Editor{self.0.editor}
    fn goal(&self)->Goal{Goal::Copy}
    fn permits(&self,_step:&u8)->bool{true}
}
struct Plan{
    queue:Option<()>,intent:ValidatedIntent,stop_path:PathBuf,published:Cell<u8>,
    #[cfg(test)]probe:Option<Box<dyn Fn(Boundary)>>,
    binding:&'static Binding,deadline:Instant,started:SystemTime,_scope:local_files::Directory,
}
impl Plan{
    fn graph(&self)->&'static[u8]{&STEPS}
    // Stub only the native pinned staging/publication operation. Keep its
    // observable order: exclusive output write, actual byte readback, then
    // the same real Plan::check before returning to execute_owned_copy.
    fn finish_guarded(&self,run:&str,text:&str,mut before_publish:impl FnMut()->Result<()>)->Result<()>{
        self.check(2)?;
        let source=fs::read(saved_text::winforms_folder(run)?.join("saved.txt"))?;
        if source!=text.as_bytes(){return Err("fixture source changed".into())}
        let target=self.intent.targets().first();
        let expected=format!("{text}{}",target.suffix);
        before_publish()?;
        self.boundary(Boundary::Publish,3)?;
        let mut writer=fs::OpenOptions::new().create_new(true).write(true).open(&target.path)?;
        writer.write_all(expected.as_bytes())?;
        writer.sync_all()?;
        self.published.set(1);
        self.boundary(Boundary::Published,3)?;
        self.boundary(Boundary::Readback,3)?;
        assert_eq!(fs::read(&target.path)?,expected.as_bytes());
        self.check(3)?;
        Ok(())
    }
}
