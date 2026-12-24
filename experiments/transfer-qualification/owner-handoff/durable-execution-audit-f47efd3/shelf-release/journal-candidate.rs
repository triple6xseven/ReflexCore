// The production struct declaration is inserted unchanged. Test fields are
// wrappers solely to control the exact interleaving during release. Windows
// uses the real production access/share modes; POSIX models their contention
// using real flock locks, never claiming NTFS semantics.
mod fixture {
use std::{cell::RefCell, fs::{self, File as FsFile, OpenOptions}, io, path::{Path, PathBuf}, rc::Rc};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind { Guard, Head }
impl Kind {
    fn name(self) -> &'static str { match self { Kind::Guard => "inventory.lock", Kind::Head => "inventory-1.bin" } }
}

#[cfg(windows)]
fn acquire(path: &Path, kind: Kind) -> io::Result<FsFile> {
    use std::os::windows::fs::OpenOptionsExt;
    match kind {
        Kind::Guard => OpenOptions::new().read(true).write(true).share_mode(0)
            .custom_flags(0x0020_0000).open(path),
        Kind::Head => OpenOptions::new().read(true).access_mode(0x8001_0000).share_mode(1)
            .custom_flags(0x0020_0000).open(path),
    }
}
#[cfg(unix)]
fn acquire(path: &Path, kind: Kind) -> io::Result<FsFile> {
    use std::os::fd::AsRawFd;
    unsafe extern "C" { fn flock(fd: i32, operation: i32) -> i32; }
    let file=OpenOptions::new().read(true).write(kind==Kind::Guard).open(path)?;
    // Both Win32 production opens have incompatible sharing with an
    // existing corresponding handle. LOCK_EX|LOCK_NB models that relation.
    if unsafe { flock(file.as_raw_fd(), 2|4) } != 0 { return Err(io::Error::last_os_error()); }
    Ok(file)
}

#[derive(Default, Debug)]
struct Witness { events: Vec<&'static str>, contender: Option<io::Result<()>> }
type Observed=Rc<RefCell<Witness>>;

mod local {
    use super::*;
    pub(super) struct Directory(pub(super) Observed);
    impl Drop for Directory { fn drop(&mut self) { self.0.borrow_mut().events.push("dir closed"); } }
}

struct File { held: Option<FsFile>, kind: Kind, root: PathBuf, witness: Observed, interleave: bool }
impl File {
    fn open(root: &Path, kind: Kind, witness: &Observed, interleave: bool) -> Self {
        Self { held: Some(acquire(&root.join(kind.name()),kind).unwrap()), kind,
            root: root.into(), witness: witness.clone(), interleave }
    }
}
impl Drop for File {
    fn drop(&mut self) {
        drop(self.held.take()); // actual handle has closed, not merely marked for release
        if self.kind==Kind::Head { self.witness.borrow_mut().events.push("head closed"); return; }
        self.witness.borrow_mut().events.push("guard closed");
        if self.interleave {
            let guard=acquire(&self.root.join(Kind::Guard.name()), Kind::Guard)
                .expect("new caller must obtain guard after current guard closed");
            self.witness.borrow_mut().events.push("contender guard acquired");
            let result=acquire(&self.root.join(Kind::Head.name()), Kind::Head).map(|_|());
            self.witness.borrow_mut().events.push(if result.is_ok() {"contender head acquired"} else {"contender head refused"});
            self.witness.borrow_mut().contender=Some(result);
            drop(guard);
        }
    }
}

pub(super) struct Journal {
    // Fields drop in declaration order. Close the generation before unlocking:
    // the next opener needs DELETE access, which the retained head denies.
    head: Option<File>,
    _lock: File,
    dir: local::Directory,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static UNIQUE:AtomicUsize=AtomicUsize::new(0);
    const BYTES:&[u8]=b"owned synthetic completed inventory generation; unchanged bytes";
    struct Scratch(PathBuf);
    impl Scratch {
        fn new() -> Self {
            let path=std::env::temp_dir().join(format!("rc-shelf-drop-owned-{}-{}",std::process::id(),UNIQUE.fetch_add(1,Ordering::Relaxed)));
            fs::create_dir(&path).unwrap();
            fs::write(path.join(Kind::Guard.name()), []).unwrap();
            fs::write(path.join(Kind::Head.name()), BYTES).unwrap();
            Self(path)
        }
        fn journal(&self, witness:&Observed, interleave:bool, with_head:bool) -> Journal {
            Journal { dir:local::Directory(witness.clone()),
                _lock:File::open(&self.0,Kind::Guard,witness,interleave),
                head:with_head.then(||File::open(&self.0,Kind::Head,witness,false)) }
        }
        fn unchanged(&self) {
            assert_eq!(fs::read(self.0.join(Kind::Head.name())).unwrap(),BYTES);
            assert_eq!(fs::read(self.0.join(Kind::Guard.name())).unwrap(),b"");
        }
    }
    impl Drop for Scratch { fn drop(&mut self) { let _=fs::remove_dir_all(&self.0); } }
    #[test]
    fn serialized_reader_can_open_completed_generation_immediately_after_guard_release() {
        let root=Scratch::new();
        let witness=Observed::default();
        let journal=root.journal(&witness,true,true);
        assert!(acquire(&root.0.join(Kind::Guard.name()),Kind::Guard).is_err());
        drop(journal);
        root.unchanged();
        let w=witness.borrow();
        println!("events={:?}; outcome={:?}",w.events,w.contender);
        assert!(w.contender.as_ref().unwrap().is_ok(),"guard released before old head closed");
        let guard=w.events.iter().position(|v|*v=="guard closed").unwrap();
        let head=w.events.iter().position(|v|*v=="head closed").unwrap();
        assert!(head<guard);
        assert!(guard<w.events.iter().position(|v|*v=="dir closed").unwrap());
    }
    #[test]
    fn control_incompatible_head_and_guard_are_detected_while_open() {
        let root=Scratch::new();
        for kind in [Kind::Guard,Kind::Head] {
            let pin=acquire(&root.0.join(kind.name()),kind).unwrap();
            let denied=acquire(&root.0.join(kind.name()),kind).unwrap_err();
            #[cfg(windows)] assert_eq!(denied.raw_os_error(),Some(32));
            #[cfg(unix)] assert_eq!(denied.kind(),io::ErrorKind::WouldBlock);
            drop(pin);
            assert!(acquire(&root.0.join(kind.name()),kind).is_ok());
        }
        root.unchanged();
    }
    #[test]
    fn control_no_previous_head_does_not_spuriously_refuse() {
        let root=Scratch::new(); let witness=Observed::default();
        drop(root.journal(&witness,true,false));
        assert!(witness.borrow().contender.as_ref().unwrap().is_ok());
        root.unchanged();
    }
    #[test]
    fn control_head_retired_during_commit_before_guard_release() {
        let root=Scratch::new(); let witness=Observed::default();
        let mut journal=root.journal(&witness,true,true);
        // Mirrors store.rs:367 self.head.take() and the retired handle drop.
        drop(journal.head.take());
        drop(journal);
        assert!(witness.borrow().contender.as_ref().unwrap().is_ok());
        root.unchanged();
    }
    #[test]
    fn control_noninterleaved_serial_calls_reopen_unchanged_bytes() {
        let root=Scratch::new(); let witness=Observed::default();
        drop(root.journal(&witness,false,true));
        drop(root.journal(&witness,false,true));
        root.unchanged();
    }
}
}
