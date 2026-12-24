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
