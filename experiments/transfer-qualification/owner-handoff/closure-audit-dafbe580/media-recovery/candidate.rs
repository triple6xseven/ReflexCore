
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
fn running(&self) -> bool {
        matches!(self.status.as_str(), "downloading" | "verifying")
    }
fn update(&mut self, status: &str, reason: &str) {
        self.transfer = None;
        self.status = status.into();
        self.reason = reason.into();
        if status != "queued" {
            self.priority = Priority::Normal;
            self.request.url.clear();
        }
    }
fn verified(&self) -> bool {
        self.status == "verified" && !self.cancelled
    }
fn visible_status(&self, stale: bool) -> (&str, &str) {
        if stale {
            return ("interrupted", "Use Check interrupted to verify the result.");
        }
        if self.background && self.cancelled && self.status == "downloading" {
            return ("cancelling", "Waiting for the worker to stop this download.");
        }
        // Older journals and interrupted workers may prove the file matches
        // without proving which won the race between Stop and publication.
        if self.status == "verified" && !self.verified() {
            return (
                "unconfirmed",
                "Image found after Stop. Check the destination before retrying.",
            );
        }
        (&self.status, &self.reason)
    }
fn reconcile(&mut self) {
        if self.stage.is_none() {
            self.update(
                "interrupted",
                "Stopped before publication. Review again to retry.",
            );
        } else if self.matches_publication().is_ok() {
            self.update(
                "verified",
                "Recovered by checking the published image. No new download.",
            );
        } else {
            self.update(
                "unconfirmed",
                "Check the destination before retrying. Nothing was replayed.",
            );
        }
    }
}
struct Queue{jobs:Vec<Job>}
impl Queue{
fn recover(&mut self) {
        for job in &mut self.jobs {
            // A recovered publication can retain a Stop marker. Its raw
            // verified status is shown as unconfirmed, so subsequent
            // explicit recovery must check the same receipt again.
            if job.running()
                || job.status == "unconfirmed"
                || (job.status == "verified" && job.cancelled)
            {
                job.reconcile();
            }
        }
    }
}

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
