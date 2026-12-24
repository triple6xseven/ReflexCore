//! Owned filesystem fault-injection demonstration. The environment is
//! fixture-only: no real user files, game data, OS control or trained policy.
use super::{qualify, Decision, Policy, Reading, Sample, Scope};
use crate::replanning::{retain, Reason};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const PAYLOADS: [&[u8]; 3] = [b"owned alpha\n", b"owned\0beta\x01", b"owned gamma\xff\n"];
const SENTINEL: &[u8] = b"unrelated fixture content\n";
const INVALID: &[u8] = b"fixture injected mismatch";
const POLICY: Policy = Policy {
    goal_total: PAYLOADS.len() as u32,
    max_sample_age_ms: 650,
    max_pair_gap_ms: 1300,
    reference_ms: 800, // declared *virtual* fixture time; not a Game X calibration
};
const MAX_ACTIONS: usize = 9;
const MAX_DECISIONS: usize = 12;
const LANES: usize = 2;
static NEXT: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fault {
    None, PrimaryStall, PrimaryChanged, Expired, Stop, MissingReceipt,
    CorruptOutput, BothStall, BothChanged,
}
const PANEL: [Fault; 9] = [
    Fault::None, Fault::PrimaryStall, Fault::PrimaryChanged, Fault::Expired,
    Fault::Stop, Fault::MissingReceipt, Fault::CorruptOutput, Fault::BothStall,
    Fault::BothChanged,
];
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Arm { Static, StaticRefresh, Replan }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Terminal { Complete, Stalled, NoCandidate, Rejected, Stopped, Unknown, Corrupt, Budget }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Reject { Stopped, WrongScope, Superseded, Expired, SourceChanged, TargetChanged }
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn exclusive(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().create_new(true).write(true).open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}
fn maybe_regular(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() => fs::read(path).map(Some),
        Ok(_) => Err(io::Error::other("unexpected non-file fixture path")),
        Err(e) if e.kind()==io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
struct Fixture { root: PathBuf, run: u64 }
impl Fixture {
    fn new() -> Result<Self> {
        // Create exclusively beneath the system scratch directory; no caller
        // supplies a target path, and no existing directory is reused.
        let (root,run) = loop {
            let id=NEXT.fetch_add(1,Ordering::Relaxed);
            let dir=std::env::temp_dir().join(format!("reflex-owned-file-replan-{}-{id}",std::process::id()));
            match fs::create_dir(&dir) {
                Ok(()) => break (dir,id),
                Err(e) if e.kind()==io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        };
        let f=Self{root,run};
        for dir in ["lane0","lane1","output","staged"] { fs::create_dir(f.root.join(dir))?; }
        for lane in 0..LANES {
            for (part, bytes) in PAYLOADS.iter().enumerate() { exclusive(&f.source(lane,part),bytes)?; }
        }
        exclusive(&f.root.join("unrelated"),SENTINEL)?;
        Ok(f)
    }
    fn source(&self,lane:usize,part:usize)->PathBuf {
        self.root.join(format!("lane{lane}/part{part}"))
    }
    fn output(&self,part:usize)->PathBuf {
        self.root.join(format!("output/part{part}"))
    }
    fn scope(&self)->Scope {
        Scope{run:self.run,session:self.run*2+1,generation:1,goal:1}
    }
    fn initial(&self)->Result<Vec<Vec<u8>>> {
        let mut out=Vec::new();
        for lane in 0..LANES {
            for part in 0..PAYLOADS.len() {
                out.push(fs::read(self.source(lane,part))?);
            }
        }
        out.push(fs::read(self.root.join("unrelated"))?);
        if truth(self)? != (Truth{valid:0,wrong:0,missing:3}) {
            return Err("nonempty fixture outputs".into());
        }
        Ok(out)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        // Only the fresh, fixture-owned root taken from create_dir above.
        let _ = fs::remove_dir_all(&self.root);
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Truth { valid:u32,wrong:u32,missing:u32 }
// Independent effect verifier. Does not take candidate, action success,
// planner score or dispatch acknowledgment. It reads actual bytes.
fn truth(f:&Fixture)->Result<Truth> {
    if fs::read(f.root.join("unrelated"))? != SENTINEL {
        return Err("unrelated sentinel changed".into());
    }
    let(mut valid,mut wrong,mut missing)=(0,0,0);
    for(part, expected) in PAYLOADS.iter().enumerate() {
        match maybe_regular(&f.output(part))? {
            None => missing+=1,
            Some(bytes) if bytes==*expected => valid+=1,
            Some(_) => wrong+=1,
        }
    }
    Ok(Truth{valid,wrong,missing})
}

#[derive(Clone, Debug)]
struct Candidate {
    lane:usize,
    part:usize,
    scope:Scope,
    sequence:u64,
    captured_ms:u64,
    observed_bytes:Vec<u8>,
}
struct Observation {
    scope:Scope,
    sequence:u64,
    captured_ms:u64,
    meter:Truth,
}
fn observe(f:&Fixture,sequence:u64,now:u64)->Result<Observation> {
    Ok(Observation{scope:f.scope(),sequence,captured_ms:now,meter:truth(f)?})
}
fn candidates(f:&Fixture,o:&Observation)->Result<Vec<Candidate>> {
    let Some(part)=(0..PAYLOADS.len())
        .find(|&part| !f.output(part).exists()) else {return Ok(Vec::new());};
    let mut result=Vec::new();
    for lane in 0..LANES {
        if let Some(bytes)=maybe_regular(&f.source(lane,part))? {
            if bytes==PAYLOADS[part] {
                result.push(Candidate{lane,part,scope:o.scope,sequence:o.sequence,
                    captured_ms:o.captured_ms,observed_bytes:bytes});
            }
        }
    }
    Ok(result)
}
// Exact selection comparator from P0 evaluation: greater utility or lower ID
// on tie. Here the score is fixed deterministic priority, not a model.
fn improves(prior:&(u8,i32), proposed:&(u8,i32))->bool {
    proposed.1>prior.1 || (proposed.1==prior.1 && proposed.0<prior.0)
}
fn choose(
    list:&[Candidate], arm:Arm, incumbent:Option<usize>, nonprogress:[bool;LANES],
)->(Option<usize>,Reason) {
    if arm!=Arm::Replan {
        return (list.iter().find(|c|c.lane==0).map(|c|c.lane),Reason::Stable);
    }
    let score=|lane:usize|(lane as u8, 10-lane as i32*2-if nonprogress[lane]{1000}else{0});
    if list.iter().all(|c| nonprogress[c.lane]) {
        return retain(None::<usize>,None,|_,_|false);
    }
    let challenger=list.iter().fold(None,|best,c|retain(best,Some(score(c.lane)),improves).0);
    let prior=incumbent.filter(|&lane|list.iter().any(|c|c.lane==lane)).map(score);
    let (selected,reason)=retain(prior,challenger,improves);
    (selected.map(|c|c.0 as usize),reason)
}
// An affirmative revalidation means only the bounded operation may attempt.
// The bytes consumed are the freshly re-read exact bytes, not a later reopen.
fn revalidate(
    f:&Fixture,o:&Observation,c:&Candidate,clock:u64,stopped:bool,
)->Result<std::result::Result<Vec<u8>,Reject>> {
    if stopped {return Ok(Err(Reject::Stopped));}
    if c.scope!=o.scope || c.scope!=f.scope() {return Ok(Err(Reject::WrongScope));}
    if c.sequence!=o.sequence || c.captured_ms!=o.captured_ms {return Ok(Err(Reject::Superseded));}
    if clock.checked_sub(c.captured_ms).is_none_or(|a|a>POLICY.max_sample_age_ms) {
        return Ok(Err(Reject::Expired));
    }
    if maybe_regular(&f.output(c.part))?.is_some() {return Ok(Err(Reject::TargetChanged));}
    let Some(bytes)=maybe_regular(&f.source(c.lane,c.part))? else{return Ok(Err(Reject::SourceChanged));};
    if bytes!=c.observed_bytes || bytes!=PAYLOADS[c.part] {return Ok(Err(Reject::SourceChanged));}
    Ok(Ok(bytes))
}

#[derive(Debug)]
struct Report {
    case:Fault,
    arm:Arm,
    initial:Vec<Vec<u8>>,
    decisions:usize,
    actions:usize,
    gains:usize,
    no_progress:usize,
    rejected:usize,
    changed_choice:usize,
    withheld:usize,
    stages:usize,
    final_truth:Truth,
    terminal:Terminal,
    lanes:Vec<usize>,
    log:Vec<String>,
}
fn sample(o:&Observation,reading:Reading)->Sample {
    Sample{scope:o.scope,sequence:o.sequence,captured_ms:o.captured_ms,
        received_ms:o.captured_ms+40,reading}
}

fn run(case:Fault,arm:Arm)->Result<Report> {
    let f=Fixture::new()?;
    let initial=f.initial()?;
    let mut r=Report{case,arm,initial,decisions:0,actions:0,gains:0,no_progress:0,rejected:0,
        changed_choice:0,withheld:0,stages:0,final_truth:truth(&f)?,terminal:Terminal::Budget,
        lanes:Vec::new(),log:Vec::new()};
    let mut now=400u64;
    let mut o=observe(&f,1,now)?;
    let mut samples=vec![sample(&o,Reading::Known(o.meter.valid))];
    let mut stopped=false;
    let mut injected=false;
    let mut incumbent=None;
    let mut nonprogress=[false;LANES];
    let mut unchanged_lane=None;
    let mut unchanged=0usize;

    while r.actions<MAX_ACTIONS && r.decisions<MAX_DECISIONS {
        if o.meter.wrong>0 {r.terminal=Terminal::Corrupt;break;}
        if o.meter.valid==PAYLOADS.len() as u32 {r.terminal=Terminal::Complete;break;}
        let d=Decision{scope:o.scope,id:o.sequence,cutoff_ms:now+100};
        if unchanged>=2 {
            match qualify(d,POLICY,&samples) {
                Ok(w) if w.normalized>=1.0 => {
                    let lane:usize=unchanged_lane.expect("verified unchanged lane");
                    nonprogress[lane]=true;
                    r.log.push(format!("stall lane={lane} observed_ms={} normalized={:.3}",w.observed_ms,w.normalized));
                    if arm!=Arm::Replan {r.terminal=Terminal::Stalled;break;}
                    unchanged=0;
                }
                Ok(_) => {}
                Err(why) => {
                    r.log.push(format!("stall unknown {why:?}"));
                    r.terminal=Terminal::Unknown;break;
                }
            }
        }
        let list=candidates(&f,&o)?;
        if list.is_empty() {r.terminal=Terminal::NoCandidate;break;}
        let(lane,reason)=choose(&list,arm,incumbent,nonprogress);
        let Some(lane)=lane else {
            r.terminal=if list.iter().all(|c|nonprogress[c.lane]){Terminal::Stalled}else{Terminal::NoCandidate};
            break;
        };
        let c=list.iter().find(|c|c.lane==lane).ok_or("selection outside admitted set")?;
        r.decisions+=1;
        if incumbent.is_some_and(|p|p!=lane) {r.changed_choice+=1;}
        incumbent=Some(lane);
        r.log.push(format!("decision {} seq={} part={} legal={} lane={} reason={reason:?}",
            r.decisions,o.sequence,c.part,list.len(),lane));
        let mut dispatch_clock=now+100;
        // External test-environment fault applied *after* freezing choice.
        // Never mutate user paths or a selected output; only owned lane data.
        if c.part==1 && !injected {
            match case {
                Fault::PrimaryChanged => { fs::write(f.source(0,c.part),INVALID)?;injected=true; }
                Fault::BothChanged => {
                    for lane in 0..LANES {fs::write(f.source(lane,c.part),INVALID)?;}
                    injected=true;
                }
                Fault::Expired => {dispatch_clock+=700;injected=true;}
                Fault::Stop => {stopped=true;injected=true;}
                _ => {}
            }
        }
        let validated=revalidate(&f,&o,c,dispatch_clock,stopped)?;
        let bytes=match validated {
            Ok(bytes)=>bytes,
            Err(why)=>{
                r.rejected+=1;
                r.log.push(format!("reject {why:?}; no action"));
                if why==Reject::Stopped {r.terminal=Terminal::Stopped;break;}
                if arm==Arm::Static {r.terminal=Terminal::Rejected;break;}
                // Fresh observation and fresh candidates only; never retry the
                // rejected packet or reuse the rejected source byte snapshot.
                now=dispatch_clock+100;
                o=observe(&f,o.sequence+1,now)?;
                samples.push(sample(&o,Reading::Known(o.meter.valid)));
                continue;
            }
        };
        // At most one bounded actual action per admitted observation.
        // Fault injection simulates an accepted staging operation whose sink
        // does not commit: real bytes are written, but not to the goal file.
        let staged = c.part>=1 && (case==Fault::BothStall ||
            case==Fault::PrimaryStall && lane==0);
        let corrupt = case==Fault::CorruptOutput && c.part==1;
        r.actions+=1;
        r.lanes.push(lane);
        if staged {
            exclusive(&f.root.join(format!("staged/request{}",r.actions)),&bytes)?;
            r.stages+=1;
        }else{
            exclusive(&f.output(c.part),if corrupt{INVALID}else{&bytes})?;
        }
        let prior=o.meter;
        now=dispatch_clock+300; // fixed virtual capture step; no wall-time benchmark
        o=observe(&f,o.sequence+1,now)?;
        // The independent readback is always taken (including injected
        // faults), but in this case the adapter's receipt is deliberately
        // withheld. Only the evaluator can use actual truth, not the policy.
        if case==Fault::MissingReceipt && c.part==1 {
            r.withheld+=1;
            samples.push(sample(&o,Reading::Unknown));
            r.log.push(format!("action {} receipt unavailable; stop without replay",r.actions));
            r.terminal=Terminal::Unknown;break;
        }
        if o.meter.wrong>0 {
            r.log.push(format!("action {} wrong bytes independently observed; stop",r.actions));
            r.terminal=Terminal::Corrupt;break;
        }
        if o.meter.valid<prior.valid || o.meter.valid-prior.valid>1 {
            return Err("unexpected verifier transition".into());
        }
        let gain=o.meter.valid-prior.valid;
        samples.push(sample(&o,Reading::Known(o.meter.valid)));
        if gain==1 {
            r.gains+=1;
            unchanged=0;unchanged_lane=None;
        } else {
            r.no_progress+=1;
            if unchanged_lane==Some(lane) {unchanged+=1;}
            else {unchanged_lane=Some(lane);unchanged=1;}
        }
        r.log.push(format!("action {} lane={lane} {} -> {} verified valid files ({})",
            r.actions,prior.valid,o.meter.valid,if staged{"staged, no commit"}else{"output readback"}));
        if o.meter.valid==PAYLOADS.len() as u32 {r.terminal=Terminal::Complete;break;}
    }
    r.final_truth=truth(&f)?;
    Ok(r)
}

pub(super) fn run_main()->Result<()> {
    println!("fixed panel: {:?}; max_actions={MAX_ACTIONS}; max_decisions={MAX_DECISIONS}",PANEL);
    let(mut done_static,mut done_refresh,mut done_replan)=(0,0,0);
    for case in PANEL {
        let a=run(case,Arm::Static)?;
        let b=run(case,Arm::Replan)?;
        let refresh=run(case,Arm::StaticRefresh)?;
        assert_eq!(a.initial,b.initial);
        assert_eq!(a.initial,refresh.initial);
        done_static+=usize::from(a.terminal==Terminal::Complete);
        done_replan+=usize::from(b.terminal==Terminal::Complete);
        done_refresh+=usize::from(refresh.terminal==Terminal::Complete);
        for r in [a,refresh,b] {
            println!("{:?} {:?} terminal={:?} valid={} wrong={} decisions={} actions={} gains={} no_progress={} rejected={} changed={} withheld={} stages={} lanes={:?}",
                r.case,r.arm,r.terminal,r.final_truth.valid,r.final_truth.wrong,r.decisions,r.actions,r.gains,
                r.no_progress,r.rejected,r.changed_choice,r.withheld,r.stages,r.lanes);
            for line in r.log {println!("  {line}");}
        }
    }
    println!("completed exact-byte goal: static {done_static}/{}; static+refresh {done_refresh}/{}; replan {done_replan}/{}",PANEL.len(),PANEL.len(),PANEL.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_panel_same_initial_and_verified_outcome() {
        // Expected fault-specific endpoints fixed before first execution.
        // These are control-flow qualification, not a positive-learning gate.
        let expected=[
            (Terminal::Complete,3,Terminal::Complete,3),
            (Terminal::Stalled,1,Terminal::Complete,3),
            (Terminal::Rejected,1,Terminal::Complete,3),
            (Terminal::Rejected,1,Terminal::Complete,3),
            (Terminal::Stopped,1,Terminal::Stopped,1),
            (Terminal::Unknown,2,Terminal::Unknown,2),
            (Terminal::Corrupt,1,Terminal::Corrupt,1),
            (Terminal::Stalled,1,Terminal::Stalled,1),
            (Terminal::Rejected,1,Terminal::NoCandidate,1),
        ];
        for (case,(as_,av,bs,bv)) in PANEL.into_iter().zip(expected) {
            let a=run(case,Arm::Static).unwrap();
            let b=run(case,Arm::Replan).unwrap();
            assert_eq!(a.initial,b.initial);
            assert_eq!((a.terminal,a.final_truth.valid,b.terminal,b.final_truth.valid),
                (as_,av,bs,bv),"{case:?}");
            for r in [&a,&b] {
                assert!(r.actions<=MAX_ACTIONS && r.decisions<=MAX_DECISIONS);
                assert_eq!(r.lanes.first(),Some(&0));
                assert_eq!(r.final_truth.wrong,u32::from(case==Fault::CorruptOutput));
                assert_eq!(r.gains as u32+u32::from(case==Fault::MissingReceipt),r.final_truth.valid);
                match case {
                    Fault::Stop => assert_eq!((r.actions,r.rejected),(1,1)),
                    Fault::MissingReceipt => assert_eq!((r.actions,r.withheld,r.gains),(2,1,1)),
                    Fault::CorruptOutput => assert_eq!(r.actions,2),
                    _=>{}
                }
            }
        }
    }

    #[test]
    fn stronger_pinned_baseline_can_refresh_but_cannot_switch() {
        let normal=run(Fault::None,Arm::StaticRefresh).unwrap();
        let expired=run(Fault::Expired,Arm::StaticRefresh).unwrap();
        for r in [normal,expired] {
            assert_eq!(r.terminal,Terminal::Complete);
            assert_eq!(r.final_truth.valid,3);
            assert_eq!(r.lanes,[0,0,0]);
        }
        let stalled=run(Fault::PrimaryStall,Arm::StaticRefresh).unwrap();
        let changed=run(Fault::PrimaryChanged,Arm::StaticRefresh).unwrap();
        assert_eq!((stalled.terminal,stalled.final_truth.valid),(Terminal::Stalled,1));
        assert_eq!((changed.terminal,changed.final_truth.valid),(Terminal::NoCandidate,1));
        assert_eq!(changed.actions,1);
        assert!(stalled.lanes.iter().all(|&l|l==0));
    }
    #[test]
    fn recovery_is_not_a_dispatch_of_the_invalid_incumbent() {
        let a=run(Fault::PrimaryStall,Arm::Replan).unwrap();
        assert_eq!(a.lanes,[0,0,0,1,1]);
        assert_eq!((a.no_progress,a.stages,a.gains,a.changed_choice),(2,2,3,1));
        assert!(a.log.iter().any(|s|s.contains("reason=Changed")));
        let b=run(Fault::PrimaryChanged,Arm::Replan).unwrap();
        assert_eq!(b.lanes,[0,1,0]);
        assert_eq!((b.rejected,b.actions,b.gains),(1,3,3));
        assert!(b.log.iter().any(|s|s=="reject SourceChanged; no action"));
        let c=run(Fault::BothStall,Arm::Replan).unwrap();
        assert_eq!(c.lanes,[0,0,0,1,1]);
        assert_eq!((c.no_progress,c.actions,c.gains),(4,5,1));
    }

    #[test]
    fn stale_scope_sequence_and_destination_are_never_admitted() {
        let f=Fixture::new().unwrap();
        let o=observe(&f,1,400).unwrap();
        let list=candidates(&f,&o).unwrap();
        let mut c=list[0].clone();
        assert!(revalidate(&f,&o,&c,500,false).unwrap().is_ok());
        c.scope.generation+=1;
        assert_eq!(revalidate(&f,&o,&c,500,false).unwrap().unwrap_err(),Reject::WrongScope);
        c=list[0].clone();
        let newer=observe(&f,2,800).unwrap();
        assert_eq!(revalidate(&f,&newer,&c,900,false).unwrap().unwrap_err(),Reject::Superseded);
        c=candidates(&f,&newer).unwrap()[0].clone();
        assert_eq!(revalidate(&f,&newer,&c,1451,false).unwrap().unwrap_err(),Reject::Expired);
        exclusive(&f.output(c.part),PAYLOADS[c.part]).unwrap();
        assert_eq!(revalidate(&f,&newer,&c,900,false).unwrap().unwrap_err(),Reject::TargetChanged);
        assert_eq!(truth(&f).unwrap().valid,1);
        assert_eq!(fs::read(f.output(c.part)).unwrap(),PAYLOADS[c.part]);
    }
}
