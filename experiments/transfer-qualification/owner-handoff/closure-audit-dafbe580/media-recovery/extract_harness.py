from pathlib import Path
import sys
kind=sys.argv[1]
src=Path(kind+"/src/browser_media/queue.rs").read_text()
def extract(sig):
    start=src.index(sig)
    body=src.index("{",start)
    depth=1
    end=body+1
    while depth:
        depth+=int(src[end]=="{")-int(src[end]=="}")
        end+=1
    return src[start:end]
stub=r'''
use std::cell::Cell;
#[derive(Clone,Copy)] enum Priority { Normal }
struct Request { url: String }
struct Job {
    stage: Option<u8>,
    transfer: Option<u8>,
    status: String,
    reason: String,
    cancelled: bool, background: bool,
    priority: Priority,
    request: Request,
    proof_matches: bool,
    checks: Cell<usize>,
}
impl Job {
    fn new(status: &str, cancelled: bool, matches: bool) -> Self {
        Self { stage:Some(1), transfer:None, status:status.into(),
            reason:"initial".into(), cancelled, background:true, priority:Priority::Normal,
            request:Request{url:"unused".into()}, proof_matches:matches,checks:Cell::new(0) }
    }
    fn matches_publication(&self) -> Result<(), ()> {
        self.checks.set(self.checks.get()+1);
        if self.proof_matches { Ok(()) } else { Err(()) }
    }
'''
tests=r'''
#[test]
fn repeat_recovery_rechecks_cancelled_publication() {
    let mut q = Queue { jobs: vec![Job::new("verifying",true,true)] };
    q.recover();
    assert_eq!(q.jobs[0].status, "verified");
    assert_eq!(q.jobs[0].visible_status(false),
        ("unconfirmed","Image found after Stop. Check the destination before retrying."));
    assert!(!q.jobs[0].verified());
    q.jobs[0].proof_matches=false;
    q.recover();
    assert_eq!(q.jobs[0].checks.get(),2,"visible unconfirmed job was not checked again");
    assert_eq!(q.jobs[0].status,"unconfirmed");
    assert_eq!(q.jobs[0].visible_status(false),
        ("unconfirmed","Check the destination before retrying. Nothing was replayed."));
    assert!(!q.jobs[0].verified());
}
#[test]
fn normal_verified_receipt_remains_historical() {
    let mut q = Queue { jobs: vec![Job::new("verified",false,false)] };
    q.recover();
    assert_eq!(q.jobs[0].checks.get(),0);
    assert!(q.jobs[0].verified());
}
#[test]
fn unresolved_raw_unconfirmed_keeps_existing_behavior() {
    let mut q=Queue{jobs:vec![Job::new("unconfirmed",false,true)]};
    q.recover();
    assert_eq!(q.jobs[0].checks.get(),1);
    assert!(q.jobs[0].verified());
}
#[test]
fn cancelled_matching_bytes_never_grant_verified_authority() {
    let mut q=Queue{jobs:vec![Job::new("verifying",true,true)]};
    q.recover(); q.recover();
    assert!(!q.jobs[0].verified());
    assert_eq!(q.jobs[0].visible_status(false).0,"unconfirmed");
}
'''
funcs=("fn running(&self)", "fn update(&mut self, status:", "fn verified(&self)",
       "fn visible_status(&self,", "fn reconcile(&mut self)")
Path(kind+"/portable.rs").write_text(stub+"\n".join(map(extract,funcs))+
    "\n}\nstruct Queue{jobs:Vec<Job>}\nimpl Queue{\n"+extract("fn recover(&mut self)")+"\n}\n"+tests)
