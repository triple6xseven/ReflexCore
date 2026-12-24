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
