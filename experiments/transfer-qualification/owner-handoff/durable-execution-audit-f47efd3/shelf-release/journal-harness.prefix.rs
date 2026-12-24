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
