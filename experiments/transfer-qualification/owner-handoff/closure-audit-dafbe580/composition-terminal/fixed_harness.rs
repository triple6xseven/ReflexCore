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

#[derive(Clone, Copy, PartialEq, Debug)]
enum Boundary {
    Launch,
    EditorAction,
    SourceVerified,
    StageCreate,
    StageWrite,
    Sync,
    Readback,
    Publish,
    Published,
    Terminal,
}


#[derive(Default, Debug)]
pub(crate) struct OwnedCopyReceipt {
    published_outputs: u8,
    verified: bool,
    completed_steps: u8,
    fixture_run: Option<String>,
    elapsed_us: u64,
}


const OWNED_COPY_NAME: &str = "focused-copy.txt";
const OWNED_COPY_SUFFIX: &str = "\nIndependent copy";


fn check_stop_since(path: &Path, started: std::time::SystemTime) -> Result<()> {
    match std::fs::metadata(path) {
        Ok(meta) if meta.modified()? >= started => Err(task_integrity::Fault::Cancelled.into()),
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err("Stop state unavailable".into()),
        _ => Ok(()),
    }
}
impl Plan {
    fn boundary(&self, _at: Boundary, index: usize) -> Result<()> {
        #[cfg(test)]
        if let Some(probe) = &self.probe {
            probe(_at);
        }
        self.check(index)
    }
    fn check(&self, index: usize) -> Result<()> {
        task_integrity::check_cancel()?;
        check_stop_since(&self.stop_path, self.started)?;
        if Instant::now() >= self.deadline || !self.intent.permits(&self.graph()[index]) {
            return Err("Composition deadline or permission rejected".into());
        }
        Ok(())
    }
}
pub(crate) fn execute_owned_copy(
    run: &str,
    expected: &str,
    source_identity: local_files::FileIdentity,
    started: std::time::SystemTime,
    deadline: Instant,
    receipt: &mut OwnedCopyReceipt,
    before_publish: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let at = Instant::now();
    if std::env::var_os("REFLEXCORE_QUEUE_MANIFEST").is_some() {
        return Err("Direct owned fixture required".into());
    }
    let source = saved_text::winforms_folder(run)?.join("saved.txt");
    let intent = Intent {
        editor: Editor::BackgroundWinforms,
        targets: Targets::Copy(Target {
            path: source.with_file_name(OWNED_COPY_NAME),
            suffix: OWNED_COPY_SUFFIX.into(),
        }),
        grants: CopyCapabilities::OWNED_WINFORMS_PREVIEW,
    }
    .validate()?;
    let (scope, output) = local_files::target(&intent.targets().first().path)?;
    scope.require_ntfs()?;
    // Deny replacement or writes until the composed effect and final source
    // readback are complete. The model never supplies a path or text.
    let source_pin = local_files::open(&source, true, 1)?;
    if local_files::file_identity(&source_pin)? != source_identity {
        return Err(task_integrity::Fault::PreconditionFailed.into());
    }
    if output.try_exists()? {
        return Err("Owned copy already exists".into());
    }
    let intent = intent.try_map_paths(|_, _| Ok(output.clone()))?;
    let binding = intent.editor().bind(intent.goal())?;
    let plan = Plan {
        queue: None,
        intent,
        stop_path: "data/bridge/global-stop.signal".into(),
        published: 0.into(),
        #[cfg(test)]
        probe: None,
        binding,
        deadline,
        started,
        _scope: scope,
    };
    receipt.fixture_run = Some(run.into());
    let mut before_publish = Some(before_publish);
    let result = plan.finish_guarded(run, expected, || {
        before_publish
            .take()
            .ok_or("Owned effect already attempted")?()
    });
    receipt.published_outputs = plan.published.get();
    receipt.elapsed_us = at.elapsed().as_micros().min(u128::from(u64::MAX)) as u64;
    result?;
    binding.verify_winforms(run, expected)?;
    plan.boundary(Boundary::Terminal, plan.graph().len() - 1)?;
    receipt.verified = true;
    receipt.completed_steps = plan.graph().len() as u8;
    Ok(())
}


// Same witness runs against baseline and candidate. Only the exact production
// function's terminal check differs between builds.
#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture{root:PathBuf,previous:PathBuf}
    impl Fixture{
        fn new()->Self{
            let id=NEXT.fetch_add(1,Ordering::Relaxed);
            let root=std::env::temp_dir().join(format!("reflex-owned-terminal-{}-{id}",std::process::id()));
            fs::create_dir(&root).unwrap();
            fs::create_dir(root.join("source")).unwrap();
            fs::create_dir_all(root.join("data/bridge")).unwrap();
            fs::write(root.join("source/saved.txt"),b"Owned source").unwrap();
            let previous=std::env::current_dir().unwrap();
            std::env::set_current_dir(&root).unwrap();
            ROOT.with(|r|*r.borrow_mut()=Some(root.clone()));
            Self{root,previous}
        }
        fn invoke(&self,injection:Injection,timeout:Duration)->(Result<()>,OwnedCopyReceipt){
            INJECTION.with(|i|i.set(injection));
            let deadline=Instant::now()+timeout;
            DEADLINE.with(|d|d.set(Some(deadline)));
            let run="a".repeat(56);
            let identity=local_files::file_identity(&fs::File::open(self.root.join("source/saved.txt")).unwrap()).unwrap();
            let mut receipt=OwnedCopyReceipt::default();
            let result=execute_owned_copy(&run,"Owned source",identity,SystemTime::UNIX_EPOCH,deadline,&mut receipt,||Ok(()));
            assert_eq!(fs::read(self.root.join("source/saved.txt")).unwrap(),b"Owned source");
            assert_eq!(fs::read(self.root.join("source/focused-copy.txt")).unwrap(),b"Owned source\nIndependent copy");
            assert_eq!(receipt.published_outputs,1);
            (result,receipt)
        }
    }
    impl Drop for Fixture{
        fn drop(&mut self){
            std::env::set_current_dir(&self.previous).unwrap();
            ROOT.with(|r|*r.borrow_mut()=None);
            fs::remove_dir_all(&self.root).unwrap();
        }
    }

    #[test]
    fn successful_terminal_receipt_unchanged(){
        let f=Fixture::new();
        let (result,receipt)=f.invoke(Injection::None,Duration::from_secs(5));
        assert!(result.is_ok());
        assert!(receipt.verified);
        assert_eq!(receipt.completed_steps,4);
    }
    #[test]
    fn global_stop_during_final_source_readback_must_not_verify(){
        let f=Fixture::new();
        let (result,receipt)=f.invoke(Injection::Stop,Duration::from_secs(5));
        assert!(f.root.join("data/bridge/global-stop.signal").exists());
        assert!(matches!(result.as_ref().err().and_then(|e|e.downcast_ref::<task_integrity::Fault>()),
            Some(task_integrity::Fault::Cancelled)),
            "false terminal success: result={result:?}, receipt={receipt:?}");
        assert!(!receipt.verified);
        assert_eq!(receipt.completed_steps,0);
    }
    #[test]
    fn deadline_crossed_during_final_source_readback_must_not_verify(){
        let f=Fixture::new();
        let (result,receipt)=f.invoke(Injection::Deadline,Duration::from_millis(500));
        assert!(DEADLINE.with(Cell::get).unwrap()<=Instant::now());
        assert!(result.is_err(),"false terminal success: result={result:?}, receipt={receipt:?}");
        assert!(!receipt.verified);
        assert_eq!(receipt.completed_steps,0);
    }
    #[test]
    fn source_readback_failure_preserves_effect_count_without_verification(){
        let f=Fixture::new();
        let (result,receipt)=f.invoke(Injection::SourceVerifierFailure,Duration::from_secs(5));
        assert!(result.is_err());
        assert!(!receipt.verified);
        assert_eq!(receipt.completed_steps,0);
    }
}
