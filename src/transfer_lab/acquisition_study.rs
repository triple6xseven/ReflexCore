//! P4: label-blind evidence acquisition with matched reset and fitting budgets.
//! All arms operate on owned synthetic fixtures. No action authorization,
//! persistence, admission or deployment; holdout never feeds selection.
use super::acquisition_budget::fit_wave;
use super::acquisition_fixtures::{cases, AcquisitionCase, Domain, Split};
use super::acquisition_metrics::{compare, evaluate, Evaluated};
use super::acquisition_select::{select, Candidate};
use super::contract::{Observation, Panel, Witness};
use super::model::Model;
use super::progression::{feature_key, observation_bytes, weight_hash};
use super::risk_evidence::{collect, features, verify_pair, PairReceipt, RiskBatch};
use super::risk_model::{RiskModel, RiskSample};
use super::selective_policy::{propose, Proposal};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const WAVES: u8 = 3;
const POOL: usize = 256;
const HOLDOUT: usize = 512;
const BUDGET: usize = 48;
const EPOCHS: usize = 32;
const SEED: u64 = 20_261_224_04;
fn hash(bytes: impl AsRef<[u8]>) -> String { format!("{:x}", Sha256::digest(bytes.as_ref())) }
fn prior(samples: &[RiskSample]) -> Result<f64, String> {
    if samples.is_empty() { return Err("No verified changed samples for prior".into()); }
    Ok(samples.iter().filter(|s| s.new_stop).count() as f64 / samples.len() as f64)
}
fn frozen_source() -> Result<(RiskModel, Vec<Model>, Value), String> {
    let (source_raw, targets, raw_receipts) = super::risk_study::raw_models()?;
    use super::risk_fixtures::{cases, Domain, Split};
    let mut model = RiskModel::seeded(20_261_224_03);
    let mut seen = BTreeSet::new();
    let mut source_samples = Vec::new();
    let mut receipts = Vec::new();
    for wave in 0..WAVES {
        let mut cases = cases(Domain::StockBench, Split::PairTrain, wave)?;
        cases.sort_by_key(|case| case.observation().id);
        let pairs = cases.iter().map(|case| {
            let observation = case.observation().clone();
            let proposal = propose(&source_raw, &observation)?;
            Ok(PairReceipt { observation, proposal, baseline: case.execute(proposal.baseline_id)?, challenger: case.execute(proposal.learned_id)? })
        }).collect::<Result<Vec<_>,String>>()?;
        let batch = collect(&pairs, &mut seen)?;
        if !batch.samples.is_empty() { model.fit(&batch.samples, EPOCHS)?; }
        source_samples.extend_from_slice(&batch.samples);
        receipts.push(json!({"wave":wave,"receipt_sha256":batch.receipt_sha256,"verified_changed":batch.samples.len(),"positive":batch.samples.iter().filter(|s|s.new_stop).count()}));
    }
    let p = prior(&source_samples)?;
    Ok((model.clone(), targets, json!({"checkpoint":hash(model.weight_bytes()),"raw":weight_hash(&source_raw),"raw_train":raw_receipts,"pair_train":receipts,"prior":p,"source_pairs":seen.len(),"source_resets":2*seen.len()})))
}

// Freeze all the new initial observations before any P4 execution. Prior
// panels contribute ONLY IDs and observable matrices, never outcomes.
type Key = Vec<[u32; 8]>;
fn remember(o:&Observation, ids:&mut BTreeSet<u64>, keys:&mut BTreeSet<Key>) { ids.insert(o.id); keys.insert(feature_key(o)); }
fn previous() -> Result<(BTreeSet<u64>,BTreeSet<Key>),String> {
    let mut ids=BTreeSet::new(); let mut keys=BTreeSet::new();
    for panel in [Panel::SourceTrain,Panel::SourceTest,Panel::TargetAdapt,Panel::TargetTest] {
        for c in super::fixtures::cases(panel){remember(c.observation(),&mut ids,&mut keys);}
    }
    use super::progression_fixtures as p1;
    for d in [p1::Domain::ResourceBoard,p1::Domain::QueueLab,p1::Domain::AgentWorkflow] {
        for s in [p1::Split::Train,p1::Split::Validation,p1::Split::Final] {
            for wave in 0..if s==p1::Split::Train{3}else{1} {
                for c in p1::cases(d,s,wave)?{remember(c.observation(),&mut ids,&mut keys);}
            }
        }
    }
    use super::selective_fixtures as p2;
    for d in [p2::Domain::ResourceWorkshop,p2::Domain::DispatchQueue,p2::Domain::VerifiedWorkflow] {
        for s in [p2::Split::Train,p2::Split::Calibration,p2::Split::Validation,p2::Split::Final] {
            for wave in 0..if s==p2::Split::Train{3}else{1} {
                for c in p2::cases(d,s,wave)?{remember(c.observation(),&mut ids,&mut keys);}
            }
        }
    }
    use super::risk_fixtures as p3;
    for d in [p3::Domain::StockBench,p3::Domain::DispatchBench,p3::Domain::ProofBench] {
        for s in [p3::Split::PairTrain,p3::Split::Calibration,p3::Split::Validation,p3::Split::Final] {
            for wave in 0..if s==p3::Split::PairTrain{3}else{1} {
                for c in p3::cases(d,s,wave)?{remember(c.observation(),&mut ids,&mut keys);}
            }
        }
    }
    Ok((ids,keys))
}
struct Frozen { cases: Vec<AcquisitionCase>, digest: String }
fn freeze(domain:Domain,split:Split,wave:u8,ids:&mut BTreeSet<u64>,keys:&mut BTreeSet<Key>) -> Result<Frozen,String>{
    let mut cases=cases(domain,split,wave)?;
    cases.sort_by_key(|c|c.observation().id);
    if cases.len()!=if split==Split::Pool {POOL}else{HOLDOUT}{return Err("Wrong acquisition panel count".into());}
    let mut digest=Sha256::new();
    digest.update(b"reflexcore.p4.acquisition.frozen.v1");
    digest.update(Sha256::digest(include_bytes!("acquisition_fixtures.rs")));
    digest.update(format!("{domain:?}/{split:?}/{wave}").as_bytes());
    for c in &cases{
        let o=c.observation();o.validate()?;
        if o.panel!=if split==Split::Pool{Panel::TargetAdapt}else{Panel::TargetTest}{return Err("Wrong acquisition panel".into());}
        if !ids.insert(o.id)||!keys.insert(feature_key(o)){return Err("Acquisition observable or identity overlap".into());}
        let bytes=observation_bytes(o)?;
        digest.update((bytes.len() as u64).to_le_bytes());digest.update(bytes);
    }
    Ok(Frozen{cases,digest:format!("{:x}",digest.finalize())})
}
struct Panels { domain:Domain,pools:Vec<Frozen>,holdout:Frozen }
fn freeze_all()->Result<Vec<Panels>,String>{
    let (mut ids,mut keys)=previous()?;
    [Domain::AssemblyQueue,Domain::ReceiptDesk].into_iter().map(|domain|{
        let pools=(0..WAVES).map(|w|freeze(domain,Split::Pool,w,&mut ids,&mut keys)).collect::<Result<Vec<_>,_>>()?;
        let holdout=freeze(domain,Split::Holdout,0,&mut ids,&mut keys)?;
        Ok(Panels{domain,pools,holdout})
    }).collect()
}
fn execute(c:&AcquisitionCase,proposal:Proposal)->Result<PairReceipt,String>{
    let pair=PairReceipt{observation:c.observation().clone(),proposal,
        baseline:c.execute(proposal.baseline_id)?,challenger:c.execute(proposal.learned_id)?};
    verify_pair(&pair)?;
    Ok(pair)
}
struct Proposed<'a>{case:&'a AcquisitionCase,proposal:Proposal,features:[f32;18]}
fn eligible<'a>(pool:&'a Frozen,raw:&Model)->Result<BTreeMap<u64,Proposed<'a>>,String>{
    let mut items=BTreeMap::new();
    for case in &pool.cases {
        let o=case.observation(); let p=propose(raw,o)?;
        if p.baseline_id!=p.learned_id { items.insert(o.id,Proposed{case,proposal:p,features:features(o,&p)?}); }
    }
    Ok(items)
}
fn choose(items:&BTreeMap<u64,Proposed<'_>>,model:&RiskModel,seed:u64,active:bool)->Result<Vec<u64>,String>{
    let input=items.iter().map(|(&id,p)|Ok(Candidate{id,features:p.features,probability:model.predict(p.features)?.new_stop_probability})).collect::<Result<Vec<_>,String>>()?;
    let ids=select(&input,BUDGET,seed,active)?;
    if ids.len()!=BUDGET||ids.iter().copied().collect::<BTreeSet<_>>().len()!=BUDGET||ids.iter().any(|id|!items.contains_key(id)){return Err("Malformed acquisition selection".into());}
    Ok(ids)
}
fn selected_pairs(items:&BTreeMap<u64,Proposed<'_>>,ids:&[u64],seen:&mut BTreeSet<u64>)->Result<RiskBatch,String>{
    let pairs=ids.iter().map(|id|{let p=items.get(id).ok_or("Selected ID outside pool")?;execute(p.case,p.proposal)}).collect::<Result<Vec<_>,String>>()?;
    collect(&pairs,seen)
}
fn counts(batch:&RiskBatch,ids:&[u64])->Value{
    json!({"ids":ids,"pairs":batch.total,"resets":2*batch.total,"verified_changed":batch.verified_changed,"positive":batch.samples.iter().filter(|s|s.new_stop).count(),"negative":batch.samples.iter().filter(|s|!s.new_stop).count(),"unchanged":batch.unchanged,"unknown":batch.unknown,"interrupted":batch.interrupted,"receipt_sha256":batch.receipt_sha256})
}
struct Arm { model:RiskModel, seen:BTreeSet<u64>, samples:Vec<RiskSample>, stages:Vec<(RiskModel,f64)> }
impl Arm {
    fn new(model:&RiskModel)->Self{Self{model:model.clone(),seen:BTreeSet::new(),samples:Vec::new(),stages:Vec::new()}}
    fn update(&mut self,batch:&RiskBatch,seed:u64)->Result<Value,String>{
        if batch.total!=BUDGET||batch.changed!=BUDGET{return Err("Acquisition arms require equal changed-pair budget".into());}
        let (next,report)=fit_wave(&self.model,&batch.samples,BUDGET,EPOCHS,seed)?;
        self.model=next;self.samples.extend_from_slice(&batch.samples);
        self.stages.push((self.model.clone(),prior(&self.samples)?));
        Ok(report)
    }
}
struct Trained { domain:Domain, active:Arm,uniform:Arm,holdout:Frozen,raw:Model,report:Value }
fn train_panels(panels:Panels,raw:&Model,source:&RiskModel,domain_seed:u64)->Result<Trained,String>{
    let mut active=Arm::new(source);let mut uniform=Arm::new(source);let mut waves=Vec::new();
    for (wave,pool) in panels.pools.iter().enumerate(){
        let items=eligible(pool,raw)?;
        let seed=domain_seed+wave as u64;
        // Both independently chosen sets fixed before either arm executes.
        let a_ids=choose(&items,&active.model,seed,true)?;
        let u_ids=choose(&items,&uniform.model,seed,false)?;
        let a=selected_pairs(&items,&a_ids,&mut active.seen)?;
        let u=selected_pairs(&items,&u_ids,&mut uniform.seen)?;
        let a_fit=active.update(&a,seed)?;let u_fit=uniform.update(&u,seed)?;
        waves.push(json!({"wave":wave,"pool_sha256":pool.digest,"pool":pool.cases.len(),"eligible_changed":items.len(),"selected_overlap":a_ids.iter().filter(|id|u_ids.contains(id)).count(),"active":counts(&a,&a_ids),"uniform":counts(&u,&u_ids),"active_fit":a_fit,"uniform_fit":u_fit}));
    }
    Ok(Trained{domain:panels.domain,active,uniform,holdout:panels.holdout,raw:raw.clone(),report:json!(waves)})
}
fn predictions(samples:&[(u64,RiskSample)],model:&RiskModel)->Result<Vec<Evaluated>,String>{
    samples.iter().map(|&(id,sample)|Ok(Evaluated{id,sample,prediction:model.predict(sample.features)?})).collect()
}
fn holdout(t:Trained,source:&RiskModel,source_prior:f64)->Result<Value,String>{
    // One independently executed pair log shared by all already frozen
    // checkpoints. No holdout receipt used in selection or fitting.
    let mut samples=Vec::new();let mut unchanged=0;let mut unknown=0;let mut interrupted=0;
    let mut digest=Sha256::new();digest.update(b"reflexcore.p4.holdout.v1");
    for c in &t.holdout.cases {
        let p=propose(&t.raw,c.observation())?;let pair=execute(c,p)?;
        digest.update(observation_bytes(&pair.observation)?);
        digest.update([p.baseline_id,p.learned_id]);
        digest.update(p.predicted_lift.to_le_bytes());
        digest.update(p.predicted_stop_delta.to_le_bytes());
        digest.update(serde_json::to_vec(&pair.baseline).map_err(|e|e.to_string())?);
        digest.update(serde_json::to_vec(&pair.challenger).map_err(|e|e.to_string())?);
        match verify_pair(&pair)? {
            Some((sample,_,_))=>samples.push((pair.observation.id,sample)),
            None if p.baseline_id==p.learned_id=>unchanged+=1,
            None=>match pair.baseline.witness { Witness::Unknown=>unknown+=1, Witness::Interrupted=>interrupted+=1, Witness::Verified(_)=>return Err("Changed verified pair missing label".into()) },
        }
    }
    if samples.is_empty(){return Err("No verified changed independent acquisition holdout pairs".into());}
    let frozen=predictions(&samples,source)?;
    let mut stages=Vec::new();
    for ((a,ap),(u,up)) in t.active.stages.iter().zip(&t.uniform.stages){
        let ar=predictions(&samples,a)?;let ur=predictions(&samples,u)?;
        stages.push(json!({"active_checkpoint":hash(a.weight_bytes()),"uniform_checkpoint":hash(u.weight_bytes()),"active_training_prevalence":ap,"uniform_training_prevalence":up,"active":evaluate(&ar,*up)?,"uniform":evaluate(&ur,*up)?,"comparison":compare(&ar,&ur)?,"active_vs_frozen":compare(&ar,&frozen)?,"uniform_vs_frozen":compare(&ur,&frozen)?}));
    }
    Ok(json!({"domain":t.domain,"raw_checkpoint":weight_hash(&t.raw),"training_waves":t.report,
        "holdout":{"panel_sha256":t.holdout.digest,"receipt_sha256":format!("{:x}",digest.finalize()),"pairs":t.holdout.cases.len(),"resets":2*t.holdout.cases.len(),"verified_changed":samples.len(),"positive":samples.iter().filter(|(_,s)|s.new_stop).count(),"negative":samples.iter().filter(|(_,s)|!s.new_stop).count(),"unchanged":unchanged,"changed_unavailable":unknown+interrupted,"changed_unknown":unknown,"changed_interrupted":interrupted,"frozen_source":evaluate(&frozen,source_prior)?,"stages":stages}}))
}
pub(super) fn run()->Result<Value,String>{
    let panels=freeze_all()?;
    let (source,raws,source_report)=frozen_source()?;
    let source_hash=hash(source.weight_bytes());
    let source_prior=source_report["prior"].as_f64().ok_or("Missing source prior")?;
    let mut trained=Vec::new();
    for (i,(panel,raw)) in panels.into_iter().zip(&raws).enumerate(){trained.push(train_panels(panel,raw,&source,SEED+100*i as u64)?);}
    let results=trained.into_iter().map(|t|holdout(t,&source,source_prior)).collect::<Result<Vec<_>,_>>()?;
    if source_hash!=hash(source.weight_bytes()){return Err("Frozen source changed".into());}
    Ok(json!({"schema":"reflexcore.transfer-acquisition.v1","scope":"owned_synthetic_only","activation":false,"persistence":false,"promotion":false,
        "budget":{"waves":WAVES,"pool_per_wave":POOL,"holdout_per_domain":HOLDOUT,"selected_pairs_per_arm_wave":BUDGET,"epochs_per_wave":EPOCHS,"presentations_per_epoch":BUDGET,"target_training_pair_resets":2*2*WAVES as usize*BUDGET*2,"target_holdout_pair_resets":2*HOLDOUT*2},
        "source":source_report,"domains":results,"primary":"final-wave paired held-out Brier active minus uniform; negative favors active; descriptive only"}))
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn frozen_acquisition_panels_are_distinct(){let p=freeze_all().unwrap();assert_eq!(p.len(),2);assert_eq!(p[0].pools.len(),3);assert_ne!(p[0].holdout.digest,p[1].holdout.digest);}
    #[test] fn acquisition_report_is_isolated_and_matched(){let r=run().unwrap();assert_eq!(r["promotion"],false);for d in r["domains"].as_array().unwrap(){for w in d["training_waves"].as_array().unwrap(){assert_eq!(w["active"]["resets"],96);assert_eq!(w["uniform"]["resets"],96);assert_eq!(w["active"]["unchanged"],0);assert_eq!(w["uniform"]["unchanged"],0);}assert_eq!(d["holdout"]["pairs"],512);assert_eq!(d["holdout"]["stages"].as_array().unwrap().len(),3);}}
}
