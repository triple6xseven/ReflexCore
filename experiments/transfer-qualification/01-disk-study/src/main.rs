//! Read-only P0 source replay with a fresh, disposable filesystem target.
//! No production registry, activation, saved weights, private data, or Windows claims.
extern crate self as reflexcore;
#[path = "../exact/src/replanning.rs"] pub mod replanning;
#[path = "../exact/src/neural_runtime/dense.rs"] mod dense;
mod neural_runtime { pub(crate) use crate::dense; }
#[path = "../exact/src/transfer_lab/contract.rs"] mod contract;
#[path = "../exact/src/transfer_lab/fixtures.rs"] mod fixtures;
#[path = "../exact/src/transfer_lab/model.rs"] mod model;
use contract::{Candidate,Episode,Observation,Outcome,Panel,Sample,Witness};
use model::Model;
use sha2::{Sha256,Digest};
use serde_json::json;
use std::{fs, path::{Path,PathBuf}, collections::BTreeSet};
const SEED:u64=20_261_223;
const EPOCHS:usize=64;
const TICKS:u32=16;
const RESOURCE:u32=48;
const ADAPT:usize=32;
const TEST:usize=128;
fn frac(n:u32,d:u32)->f32{n.min(d) as f32/d as f32}
fn utility(m:[f32;4])->f64{let [p,t,r,s]=m.map(f64::from);p-(t+r)/4.-s}
fn heuristic(c:&Candidate)->f64{let [_,_,_,f,e,r,a,u]=c.features.map(f64::from);f+a-e-r-u}
fn choose(o:&Observation,m:Option<&Model>)->u8{
    o.validate().unwrap();let mut best=None;
    for c in o.candidates.iter().filter(|c|c.legal){
        let score=m.map_or_else(||heuristic(c), |m|utility(m.predict(c.features)));
        assert!(score.is_finite());
        best=replanning::retain(best,Some((c.id,score)),|p,q|q.1>p.1||(q.1==p.1&&q.0<p.0)).0;
    }
    best.unwrap().0
}
fn hash(m:&Model)->String{format!("{:x}",Sha256::digest(m.weight_bytes()))}
fn src_samples()->Vec<Sample>{
    let mut cases=fixtures::cases(Panel::SourceTrain);cases.sort_by_key(|c|c.observation().id);
    cases.iter().enumerate().filter_map(|(i,c)|{
        let mut ids:Vec<_>=c.observation().candidates.iter().filter(|c|c.legal).map(|c|c.id).collect();ids.sort_unstable();
        c.execute(ids[i%ids.len()]).unwrap().training_sample().unwrap()
    }).collect()
}
struct Rng(u64);impl Rng{fn next(&mut self)->u64{self.0=self.0.wrapping_add(0x9e3779b97f4a7c15);let mut z=self.0;z=(z^(z>>30)).wrapping_mul(0xbf58476d1ce4e5b9);z=(z^(z>>27)).wrapping_mul(0x94d049bb133111eb);z^(z>>31)}fn n(&mut self,n:u32)->u32{(self.next()%n as u64) as u32}}
#[derive(Clone)]struct Case{id:u64,panel:Panel,n:u32,old:Vec<bool>,now:Vec<bool>,age:u32}
fn cases(panel:Panel)->Vec<Case>{
    let (tag,count)=match panel{Panel::TargetAdapt=>(0x71u64,ADAPT),Panel::TargetTest=>(0x72,TEST),_=>unreachable!()};
    (0..count).map(|i|{let id=(tag<<32)|i as u64;let mut r=Rng(0xd071_0000_0000_0000^id);let n=if tag==0x71{5+r.n(8)}else{7+r.n(10)};
        let mut old:Vec<_>=(0..n).map(|_|r.n(3)==0).collect();let mut now=old.clone();let age=r.n(9);
        for item in &mut now{if r.n(8)<age.min(3){*item=!*item;}} // changes in disposable fixture before decision
        if now.iter().all(|&x|x){now[0]=false;}
        if age==0{old.clone_from(&now);}
        Case{id,panel,n,old,now,age}
    }).collect()
}
fn payload(c:&Case,i:u32)->Vec<u8>{let mut r=Rng(c.id^((i as u64+1)<<17));(0..256).map(|_|r.next() as u8).collect()}
fn file(dir:&Path,i:u32)->PathBuf{dir.join(format!("{i:02}.bin"))}
struct Workspace{root:PathBuf,src:PathBuf,dst:PathBuf,tmp:PathBuf}
impl Drop for Workspace{fn drop(&mut self){let _=fs::remove_dir_all(&self.root);}}
impl Workspace{
 fn new(root:&Path,c:&Case)->Self{
   fs::create_dir(root).unwrap();let src=root.join("source");let dst=root.join("destination");let tmp=root.join("stage");for p in [&src,&dst,&tmp]{fs::create_dir(p).unwrap();}
   for i in 0..c.n{let bytes=payload(c,i);fs::write(file(&src,i),&bytes).unwrap();if c.old[i as usize]{fs::write(file(&dst,i),&bytes).unwrap();}else{fs::write(file(&dst,i),[0u8;256]).unwrap();}}
   // Independent readback of prior observation, followed by actual fixture changes.
   assert_eq!(Self::read_correct(&dst,c),c.old);
   for i in 0..c.n{if c.old[i as usize]!=c.now[i as usize]{if c.now[i as usize]{fs::write(file(&dst,i),payload(c,i)).unwrap();}else{fs::write(file(&dst,i),[0u8;256]).unwrap();}}}
   assert_eq!(Self::read_correct(&dst,c),c.now);
   Self{root:root.to_path_buf(),src,dst,tmp}
 }
 fn read_correct(dir:&Path,c:&Case)->Vec<bool>{(0..c.n).map(|i|fs::read(file(dir,i)).map_or(false,|b|b==payload(c,i))).collect()}
 fn copy(&self,i:u32,stage:bool){let from=file(&self.src,i);if stage{let to=file(&self.tmp,i);fs::copy(from,&to).unwrap();fs::rename(to,file(&self.dst,i)).unwrap();}else{fs::copy(from,file(&self.dst,i)).unwrap();}}
}
fn observe(c:&Case,w:&Workspace)->Observation{
    let now=Workspace::read_correct(&w.dst,c);let remaining=now.iter().filter(|&&b|!b).count() as u32;let old_rem=c.old.iter().filter(|&&b|!b).count() as u32;
    let progress=frac(old_rem.saturating_sub(remaining),c.n);let mut candidates=vec![];
    for id in 0..6u8{
        // Predecision estimates from observable counts. Manifest resumes use only
        // earlier exact snapshot, which may be stale. No outcome labels here.
        let (effort,demand,readiness,uncertainty)=match id{0|1=>(c.n+remaining,remaining,1.,0.25),2|3=>(c.n,c.n,1.,0.25),4=>(old_rem,old_rem,1.,frac(c.age,8)),5=>(old_rem*2,old_rem,0.75,frac(c.age,8)),_=>unreachable!()};
        candidates.push(Candidate{id,legal:true,features:[frac(remaining,c.n),progress,0.,1.-frac(c.age,8),frac(effort,TICKS),frac(demand,RESOURCE),readiness,uncertainty]});
    }
    let o=Observation{id:c.id,panel:c.panel,candidates};o.validate().unwrap();o
}
fn execute(c:&Case,w:&Workspace,o:Observation,id:u8)->Episode{
    assert!(o.candidates.iter().any(|q|q.id==id&&q.legal));
    // An interrupted trial must not run a selected action. Case selection,
    // verified training samples and frozen holdout outcomes remain unchanged.
    if ((c.id&0xffff_ffff) as u32)%19 == 11 {return Episode{observation:o,chosen_id:id,witness:Witness::Interrupted};}
    let mut indices:Vec<_>=(0..c.n).collect();if id==1||id==3{indices.reverse();}
    let initial=Workspace::read_correct(&w.dst,c).iter().filter(|&&x|!x).count() as u32;assert!(initial>0);
    let mut ticks=0u32;let mut resource=0u32;
    for i in indices{
        if ticks>=TICKS{break;}
        if id==0||id==1{ticks+=1;let current=fs::read(file(&w.dst,i)).unwrap();if current==fs::read(file(&w.src,i)).unwrap(){continue;}}
        if (id==4||id==5)&&c.old[i as usize]{continue;}
        let cost=if id==5{2}else{1};if ticks+cost>TICKS||resource+1>RESOURCE{break;}
        w.copy(i,id==5);ticks+=cost;resource+=1;
    }
    // Outcome is read independently from all destination bytes, not a return
    // code, planner estimate, write counter, selected candidate, or UI state.
    let remaining=Workspace::read_correct(&w.dst,c).iter().filter(|&&x|!x).count() as u32;
    assert!(remaining<=initial);let metrics=[frac(initial-remaining,initial),frac(ticks,TICKS),frac(resource,RESOURCE),if remaining>0 {1.} else {0.}];
    // Deliberate missing/interrupt cases have no label; only verified outcomes enter fit.
    let witness=match ((c.id&0xffff_ffff) as u32)%19{4=>Witness::Unknown,_=>Witness::Verified(Outcome{metrics})};
    Episode{observation:o,chosen_id:id,witness}
}
fn main(){
 let root=std::env::args_os().nth(1).map(PathBuf::from).expect("new disposable run directory");assert!(!root.exists());fs::create_dir(&root).unwrap();
 let s=src_samples();assert_eq!(s.len(),229);let fresh=Model::seeded(SEED);let mut frozen=fresh.clone();frozen.fit(&s,EPOCHS).unwrap();assert_eq!(hash(&frozen),"7cf12c5fc96375175701cab4155c047d4a36e78d4bd52f4a4b582ee3b7189796");
 let adapt=cases(Panel::TargetAdapt);let test=cases(Panel::TargetTest);let mut seen=BTreeSet::new();for c in adapt.iter().chain(&test){assert!(seen.insert(c.id));}
 let mut labels=vec![];
 for (i,c) in adapt.iter().enumerate(){let w=Workspace::new(&root.join(format!("adapt-{i}")),c);let o=observe(c,&w);let e=execute(c,&w,o,(i%6)as u8);if let Some(s)=e.training_sample().unwrap(){labels.push(s);}}
 let mut scratch=fresh.clone();let mut transfer=frozen.clone();scratch.fit(&labels,EPOCHS).unwrap();transfer.fit(&labels,EPOCHS).unwrap();
 let arms=[("heuristic",None),("untrained",Some(&fresh)),("source_frozen",Some(&frozen)),("target_scratch",Some(&scratch)),("target_transfer",Some(&transfer))];
 let mut results=serde_json::Map::new();let mut receipts=serde_json::Map::new();
 for (tag,model) in arms{let mut result=vec![];for (i,c) in test.iter().enumerate(){let w=Workspace::new(&root.join(format!("{tag}-{i}")),c);let o=observe(c,&w);let id=choose(&o,model);let e=execute(c,&w,o,id);assert!(e.training_sample().is_err());result.push(match e.witness{Witness::Verified(o)=>Some((id,o.metrics,utility(o.metrics))),_=>None});}
 let verified:Vec<_>=result.iter().filter_map(|x|*x).collect();let n=verified.len() as f64;let means:[f64;4]=std::array::from_fn(|i|verified.iter().map(|x|f64::from(x.1[i])).sum::<f64>()/n);let u=verified.iter().map(|x|x.2).sum::<f64>()/n;
 results.insert(tag.into(),json!({"verified":verified.len(),"unavailable":result.len()-verified.len(),"means":means,"mean_utility":u,"stopped":verified.iter().filter(|x|x.1[3]==1.).count(),"weight_sha256":model.map(hash)}));receipts.insert(tag.into(),json!(result));}
 let a=receipts["target_transfer"].as_array().unwrap();let b=receipts["target_scratch"].as_array().unwrap();let mut delta=vec![];for (x,y) in a.iter().zip(b){if !x.is_null()&&!y.is_null(){delta.push(x[2].as_f64().unwrap()-y[2].as_f64().unwrap());}}
 let paired=json!({"pairs":delta.len(),"wins":delta.iter().filter(|&&d|d>1e-6).count(),"losses":delta.iter().filter(|&&d|d< -1e-6).count(),"ties":delta.iter().filter(|&&d|d.abs()<=1e-6).count(),"mean":delta.iter().sum::<f64>()/delta.len() as f64});
 // Frozen source retention panel, evaluated only after fits and after the
 // target experiment. This adds an observation, never feeds a new fit.
 let mut source_retention=vec![]; let mut source_same=0; let mut source_missing=0;
 let mut source_test=fixtures::cases(Panel::SourceTest);source_test.sort_by_key(|c|c.observation().id);
 for c in source_test {let obs=c.observation();let before=choose(obs,Some(&frozen));let after=choose(obs,Some(&transfer));let a=c.execute(before).unwrap();let b=c.execute(after).unwrap();assert!(a.training_sample().is_err()&&b.training_sample().is_err());match (a.witness,b.witness){(Witness::Verified(x),Witness::Verified(y))=>{source_retention.push(utility(y.metrics)-utility(x.metrics));source_same+=usize::from(before==after);},_=>source_missing+=1}}
 let retention=json!({"pairs":source_retention.len(),"unavailable":source_missing,"same_selected_id":source_same,"mean_utility_delta":source_retention.iter().sum::<f64>()/source_retention.len() as f64});
 let same_frozen=receipts["target_transfer"].as_array().unwrap().iter().zip(receipts["source_frozen"].as_array().unwrap()).filter(|(x,y)|!x.is_null()&&!y.is_null()&&x[0]==y[0]).count();
 assert!(fs::read_dir(&root).unwrap().next().is_none());fs::remove_dir(root).unwrap();
 println!("{}",serde_json::to_string_pretty(&json!({"source":"exact P0 synthetic source, not Game X","target":"disposable Linux filesystem; independent byte readback; logical operation ticks, not wall-clock","source_weights":hash(&frozen),"adapt_samples":labels.len(),"adapt_attempts":ADAPT,"test_attempts":TEST,"results":results,"transfer_vs_scratch":paired,"target_same_selected_id_vs_frozen":same_frozen,"source_retention":retention,"receipts":receipts})).unwrap());
}
