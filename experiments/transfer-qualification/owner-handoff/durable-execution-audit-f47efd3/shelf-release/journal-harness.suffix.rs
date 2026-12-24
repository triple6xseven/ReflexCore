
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
