#![allow(dead_code)]
// The actual managed.rs is unmodified for baseline. It receives a synthetic
// provider witness and isolated durable SQLite accounting so no model or
// subprocess is invoked. The transaction mode and busy timeout match the
// existing production close path, without opening any real ledger.
mod neural_runtime {
    pub(crate) mod campaign {
        use rusqlite::{Connection,TransactionBehavior};
        use std::{error::Error,path::Path,sync::{Arc,atomic::{AtomicBool,Ordering}},time::Duration};
        #[derive(Debug)]
        pub(crate) struct HostPressure;
        impl std::fmt::Display for HostPressure {
            fn fmt(&self, out:&mut std::fmt::Formatter<'_>)->std::fmt::Result{out.write_str("synthetic host pressure")}
        }
        impl Error for HostPressure {}
        type Result<T>=std::result::Result<T,Box<dyn Error>>;
        pub(crate) struct SharedRequest {
            conn:Connection,
            closed:Arc<AtomicBool>,
        }
        impl SharedRequest {
            pub(crate) fn begin(_: &str,_:&str)->Result<Self>{Err("fixture exchange only".into())}
            pub(crate) fn fixture(path:&Path,closed:Arc<AtomicBool>)->Self{
                let conn=Connection::open(path).unwrap();
                conn.busy_timeout(Duration::from_millis(250)).unwrap();
                conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;
                    CREATE TABLE attempt(id INTEGER PRIMARY KEY,status TEXT NOT NULL);
                    INSERT INTO attempt VALUES(1,'reserved');").unwrap();
                Self{conn,closed}
            }
            pub(crate) fn close(mut self,terminal:bool)->Result<()> {
                if terminal {
                    let tx=self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
                    if tx.execute("UPDATE attempt SET status='ended' WHERE id=1 AND status='reserved'",[])? != 1 {
                        return Err("invalid terminal accounting".into());
                    }
                    tx.commit()?;
                } else {
                    if self.conn.execute("UPDATE attempt SET status='unknown' WHERE id=1 AND status='reserved'",[])? != 1 {
                        return Err("invalid unknown accounting".into());
                    }
                }
                self.closed.store(true,Ordering::Release);
                Ok(())
            }
        }
    }
    pub(crate) mod ollama {
        use std::{cell::{Cell,RefCell},sync::mpsc::Sender,time::Instant,fs::File};
        #[derive(Debug)]
        pub(crate) struct Wire;
        pub(crate) enum Interrupted { Cancelled,Timeout }
        #[derive(Copy,Clone,Debug,Default,PartialEq,Eq)]
        pub(crate) enum Submission {
            #[default] NotAttempted,
            AttemptUnconfirmed,CompletionReported
        }
        impl Submission {
            pub(crate) fn release_proven(self)->bool{matches!(self,Self::NotAttempted|Self::CompletionReported)}
        }
        #[derive(Copy,Clone)]
        pub(crate) enum MockTransport {Complete,Unknown,BeforeSendTimeout}
        thread_local! {
            pub(crate) static MODE:Cell<MockTransport>=Cell::new(MockTransport::Complete);
            pub(crate) static COMPLETE:RefCell<Option<Sender<()>>>=RefCell::new(None);
            pub(crate) static TRANSPORT_RETURN:Cell<Option<Instant>>=Cell::new(None);
            pub(crate) static LEASE_FILE:RefCell<Option<std::path::PathBuf>>=RefCell::new(None);
        }
        pub(crate) fn lease(_:u16)->std::io::Result<File>{
            LEASE_FILE.with(|p|File::create(p.borrow().as_ref().unwrap()))
        }
        pub(crate) fn generate(_: &str,_:u16,deadline:Instant,cancelled:impl Fn(Submission)->bool,submission:&mut Submission)->Result<Wire,Interrupted>{
            if cancelled(*submission) {return Err(Interrupted::Cancelled);}
            if Instant::now()>=deadline{return Err(Interrupted::Timeout);}
            let result=MODE.with(|mode|match mode.get(){
                MockTransport::Complete=>{*submission=Submission::CompletionReported;Ok(Wire)}
                MockTransport::Unknown=>{*submission=Submission::AttemptUnconfirmed;Err(Interrupted::Timeout)}
                MockTransport::BeforeSendTimeout=>Err(Interrupted::Timeout)
            });
            TRANSPORT_RETURN.with(|t|t.set(Some(Instant::now())));
            COMPLETE.with(|c|{if let Some(tx)=c.borrow_mut().take(){tx.send(()).unwrap();}});
            result
        }
        pub(crate) mod managed;
    }
}
#[cfg(test)]
mod tests {
    use super::neural_runtime::{
        campaign::SharedRequest,
        ollama::{MockTransport,Submission,MODE,COMPLETE,TRANSPORT_RETURN,LEASE_FILE,
        managed::{Session,RequestError}}
    };
    use rusqlite::{Connection,TransactionBehavior};
    use std::{sync::{Arc,atomic::{AtomicBool,Ordering,AtomicU64},mpsc},time::{Duration,Instant},path::PathBuf};
    static NEXT:AtomicU64=AtomicU64::new(1);
    struct Fixture {
        root:PathBuf, db:PathBuf, closed:Arc<AtomicBool>, slot:Option<SharedRequest>, session:Session
    }
    impl Fixture {
        fn new(mode:MockTransport)->Self{
           let root=std::env::temp_dir().join(format!("managed-deadline-audit-{}-{}",std::process::id(),NEXT.fetch_add(1,Ordering::Relaxed)));
           std::fs::create_dir(&root).unwrap();
           let db=root.join("synthetic.sqlite");
           let closed=Arc::new(AtomicBool::new(false));
           let slot=SharedRequest::fixture(&db,Arc::clone(&closed));
           MODE.with(|m|m.set(mode));
           TRANSPORT_RETURN.with(|t|t.set(None));
           COMPLETE.with(|c|c.borrow_mut().take());
           LEASE_FILE.with(|f|*f.borrow_mut()=Some(root.join("lease")));
           let session=Session::acquire(1234).unwrap();
           Self{root,db,closed,slot:Some(slot),session}
        }
        fn status(&self)->String{
           Connection::open(&self.db).unwrap().query_row("SELECT status FROM attempt WHERE id=1",[],|row|row.get(0)).unwrap()
        }
        fn request(&mut self,deadline:Instant,withdrawn:impl Fn()->bool,eligible:impl Fn()->bool)->(Result<(),RequestError>,Submission){
            let mut submission=Submission::NotAttempted;
            let response=self.session.fixture_exchange(self.slot.take().unwrap(),r#"{"model":"synthetic"}"#,deadline,withdrawn,eligible,&mut submission).map(|_|());
            (response,submission)
        }
    }
    impl Drop for Fixture{
      fn drop(&mut self){let _=std::fs::remove_dir_all(&self.root);}
    }
    #[test]
    fn late_after_real_durable_settlement_discards_reply_but_releases_slot(){
        let mut f=Fixture::new(MockTransport::Complete);
        let db=f.db.clone();
        let (ready_tx,ready_rx)=mpsc::channel();
        let (complete_tx,complete_rx)=mpsc::channel();
        COMPLETE.with(|c|*c.borrow_mut()=Some(complete_tx));
        let locker=std::thread::spawn(move||{
            let mut conn=Connection::open(db).unwrap();
            let tx=conn.transaction_with_behavior(TransactionBehavior::Immediate).unwrap();
            ready_tx.send(()).unwrap();
            // The provider witness has completed before the main thread begins close.
            complete_rx.recv().unwrap();
            std::thread::sleep(Duration::from_millis(125));
            tx.commit().unwrap();
        });
        ready_rx.recv().unwrap();
        let start=Instant::now();
        let deadline=start+Duration::from_millis(65);
        let (result,submission)=f.request(deadline,||false,||true);
        locker.join().unwrap();
        let elapsed=start.elapsed();
        assert!(TRANSPORT_RETURN.with(|t|t.get().unwrap())<deadline,"synthetic transport itself was late");
        assert!(Instant::now()>=deadline,"fixture did not cross the intended deadline");
        assert_eq!(submission,Submission::CompletionReported);
        assert!(f.closed.load(Ordering::Acquire));
        assert_eq!(f.status(),"ended");
        eprintln!("provider before deadline; deadline_ms=65 elapsed_ms={} settled={} result={result:?}",elapsed.as_millis(),f.status());
        assert_eq!(result,Err(RequestError::Timeout),"semantic wire accepted after durable accounting crossed deadline");
    }
    #[test]
    fn prompt_completion_still_accepted(){
        let mut f=Fixture::new(MockTransport::Complete);
        let (result,submission)=f.request(Instant::now()+Duration::from_secs(2),||false,||true);
        assert_eq!(result,Ok(()));
        assert_eq!(submission,Submission::CompletionReported);
        assert_eq!(f.status(),"ended");
    }
    #[test]
    fn withdrawn_after_completed_settlement_withholds_reply(){
        let mut f=Fixture::new(MockTransport::Complete);
        let closed=Arc::clone(&f.closed);
        let (result,submission)=f.request(Instant::now()+Duration::from_secs(2),||closed.load(Ordering::Acquire),||true);
        assert_eq!(result,Err(RequestError::Cancelled));
        assert_eq!(submission,Submission::CompletionReported);
        assert_eq!(f.status(),"ended");
    }
    #[test]
    fn unproven_submission_remains_unknown(){
        let mut f=Fixture::new(MockTransport::Unknown);
        let (result,submission)=f.request(Instant::now()+Duration::from_secs(2),||false,||true);
        assert_eq!(result,Err(RequestError::SettlementUnknown));
        assert_eq!(submission,Submission::AttemptUnconfirmed);
        assert_eq!(f.status(),"unknown");
    }
    #[test]
    fn eligibility_before_first_send_releases_unspent_slot(){
        let mut f=Fixture::new(MockTransport::Complete);
        let (result,submission)=f.request(Instant::now()+Duration::from_secs(2),||false,||false);
        assert_eq!(result,Err(RequestError::Cancelled));
        assert_eq!(submission,Submission::NotAttempted);
        assert_eq!(f.status(),"ended");
    }
    #[test]
    fn transport_timeout_before_send_preserves_timeout(){
        let mut f=Fixture::new(MockTransport::BeforeSendTimeout);
        let (result,submission)=f.request(Instant::now()+Duration::from_secs(2),||false,||true);
        assert_eq!(result,Err(RequestError::Timeout));
        assert_eq!(submission,Submission::NotAttempted);
        assert_eq!(f.status(),"ended");
    }
    #[test]
    fn failed_terminal_accounting_precedes_result(){
        let mut f=Fixture::new(MockTransport::Complete);
        Connection::open(&f.db).unwrap().execute("UPDATE attempt SET status='unknown' WHERE id=1",[]).unwrap();
        let (result,submission)=f.request(Instant::now()+Duration::from_secs(2),||false,||true);
        assert_eq!(result,Err(RequestError::SettlementUnknown));
        assert_eq!(submission,Submission::CompletionReported);
        assert_eq!(f.status(),"unknown");
        assert!(!f.closed.load(Ordering::Acquire));
    }
}
