//! P3: a separately fitted relative-outcome and new-stop predictor. Numeric
//! evidence is produced only by independently reset owned synthetic pairs.
//! No gameplay, action authority, registry admission or persistence.
use super::contract::{Episode, Observation, Panel, Sample, Witness};
use super::model::Model;
use super::progression::{descriptive_delta, feature_key, fit, observation_bytes, pairs, utility, weight_hash, witnessed};
use super::progression_gate;
use super::progression_receipts::{collect as collect_raw, interleave_replay};
use super::risk_calibration::{calibrate, RiskCalibrationCase, RiskRule};
use super::risk_evidence::{collect, features, verify_pair, PairReceipt, RiskBatch};
use super::risk_fixtures::{cases, Domain, RiskCase, Split};
use super::risk_model::{RiskModel, RiskSample, PARAMETER_COUNT, BATCH_SIZE};
use super::selective_policy::{baseline, learned, propose};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const WAVES: u8 = 3;
const RAW_SEED: u64 = 20_261_224_02; // Exact P2 raw fit; only P2 Train is reconstructed.
const RISK_SEED: u64 = 20_261_224_03;
const RISK_EPOCHS: usize = 32;
const DOMAINS: [Domain; 3] = [Domain::StockBench, Domain::DispatchBench, Domain::ProofBench];

fn hash(bytes: impl AsRef<[u8]>) -> String { format!("{:x}", Sha256::digest(bytes.as_ref())) }
fn risk_hash(model: &RiskModel) -> String { hash(model.weight_bytes()) }

struct FrozenPanel { split: Split, cases: Vec<RiskCase>, digest: String }
struct Panels { domain: Domain, train: Vec<FrozenPanel>, calibration: FrozenPanel, validation: FrozenPanel, final_panel: FrozenPanel }
fn freeze(
    domain: Domain, split: Split, wave: u8,
    seen: &mut BTreeSet<u64>, fingerprints: &mut BTreeMap<Vec<[u32;8]>,String>,
) -> Result<FrozenPanel,String> {
    let mut cases=cases(domain,split,wave)?;
    cases.sort_by_key(|case|case.observation().id);
    if cases.len()!=if split==Split::PairTrain {64}else{128} {return Err("Wrong frozen pair panel size".into());}
    let label=format!("{domain:?}/{split:?}/{wave}");
    let expected=match(domain==Domain::StockBench,split==Split::PairTrain){
        (true,true)=>Panel::SourceTrain,(true,false)=>Panel::SourceTest,
        (false,true)=>Panel::TargetAdapt,(false,false)=>Panel::TargetTest,
    };
    let mut digest=Sha256::new();
    digest.update(b"reflexcore.paired-risk.panel.v1");
    digest.update(label.as_bytes());
    digest.update(Sha256::digest(include_bytes!("risk_fixtures.rs")));
    for case in &cases {
        let o=case.observation();o.validate()?;
        if o.panel!=expected || !seen.insert(o.id) {return Err("Wrong or repeated risk case identity".into());}
        if let Some(previous)=fingerprints.insert(feature_key(o),label.clone()) {
            if previous!=label {return Err("Overlapping paired-risk observation panel".into());}
        }
        let bytes=observation_bytes(o)?;
        digest.update((bytes.len() as u64).to_le_bytes());digest.update(bytes);
    }
    Ok(FrozenPanel{split,cases,digest:format!("{:x}",digest.finalize())})
}
fn prior_key(o:&Observation,ids:&mut BTreeSet<u64>,keys:&mut BTreeMap<Vec<[u32;8]>,String>) {
    ids.insert(o.id); keys.insert(feature_key(o),"prior study".into());
}
fn frozen_panels()->Result<Vec<Panels>,String>{
    let mut ids=BTreeSet::new();let mut keys=BTreeMap::new();
    // Only initial observations from prior studies: no execution, outcomes or
    // training on their calibration/validation/final cases.
    for panel in [Panel::SourceTrain,Panel::SourceTest,Panel::TargetAdapt,Panel::TargetTest] {
        for c in super::fixtures::cases(panel){prior_key(c.observation(),&mut ids,&mut keys);}
    }
    use super::progression_fixtures as p1;
    for domain in [p1::Domain::ResourceBoard,p1::Domain::QueueLab,p1::Domain::AgentWorkflow] {
        for split in [p1::Split::Train,p1::Split::Validation,p1::Split::Final] {
            for wave in 0..if split==p1::Split::Train{3}else{1}{
                for c in p1::cases(domain,split,wave)?{prior_key(c.observation(),&mut ids,&mut keys);}
            }
        }
    }
    use super::selective_fixtures as p2;
    for domain in [p2::Domain::ResourceWorkshop,p2::Domain::DispatchQueue,p2::Domain::VerifiedWorkflow] {
        for split in [p2::Split::Train,p2::Split::Calibration,p2::Split::Validation,p2::Split::Final] {
            for wave in 0..if split==p2::Split::Train{3}else{1}{
                for c in p2::cases(domain,split,wave)?{prior_key(c.observation(),&mut ids,&mut keys);}
            }
        }
    }
    DOMAINS.iter().map(|&domain|{
        let train=(0..WAVES).map(|w|freeze(domain,Split::PairTrain,w,&mut ids,&mut keys)).collect::<Result<Vec<_>,_>>()?;
        Ok(Panels{domain,train,calibration:freeze(domain,Split::Calibration,0,&mut ids,&mut keys)?,
            validation:freeze(domain,Split::Validation,0,&mut ids,&mut keys)?,
            final_panel:freeze(domain,Split::Final,0,&mut ids,&mut keys)?})
    }).collect()
}

// Rebuild the exact immutable P2 raw source and replay target models using
// ONLY its Train panels. P3 paired labels are independent and never change
// the raw predictor.
fn raw_batch(domain:super::selective_fixtures::Domain,wave:u8,seen:&mut BTreeSet<u64>)->Result<(Vec<Sample>,Value),String>{
    use super::selective_fixtures::{cases,Split};
    let mut cases=cases(domain,Split::Train,wave)?;
    cases.sort_by_key(|case|case.observation().id);
    let mut episodes=Vec::new();
    for (index,case) in cases.iter().enumerate(){
        let o=case.observation();o.validate()?;
        if !o.panel.is_training(){return Err("Raw model may fit only P2 Train".into());}
        let mut legal:Vec<_>=o.candidates.iter().filter(|c|c.legal).map(|c|c.id).collect();
        legal.sort_unstable();
        let chosen=legal[index%legal.len()];
        let e=case.execute(chosen)?;
        if e.chosen_id!=chosen||observation_bytes(o)?!=observation_bytes(&e.observation)?{return Err("Changed raw training receipt".into());}
        episodes.push(e);
    }
    let b=collect_raw(&episodes,seen)?;
    let report=json!({"receipt_sha256":b.receipt_sha256,"verified":b.verified,"unknown":b.unknown,"interrupted":b.interrupted});
    Ok((b.samples,report))
}
pub(super) fn raw_models()->Result<(Model,Vec<Model>,Value),String>{
    use super::selective_fixtures::Domain as RawDomain;
    let mut seen=BTreeSet::new();
    let mut source=Model::seeded(RAW_SEED);let mut source_samples=Vec::new();let mut records=Vec::new();
    for wave in 0..WAVES{
        let (samples,receipt)=raw_batch(RawDomain::ResourceWorkshop,wave,&mut seen)?;
        source_samples.extend_from_slice(&samples);
        let (next,report)=fit(&source,&samples)?;
        source=next;records.push(json!({"domain":"ResourceWorkshop","wave":wave,"receipt":receipt,"fit":report}));
    }
    let mut targets=Vec::new();
    for domain in [RawDomain::DispatchQueue,RawDomain::VerifiedWorkflow]{
        let mut cumulative=Vec::new();
        for wave in 0..WAVES{
            let (samples,receipt)=raw_batch(domain,wave,&mut seen)?;
            cumulative.extend_from_slice(&samples);
            records.push(json!({"domain":domain,"wave":wave,"receipt":receipt}));
        }
        let replay=interleave_replay(&cumulative,&source_samples,34)?;
        let (target,report)=fit(&source,&replay)?;
        records.push(json!({"domain":domain,"final_replay_fit":report}));
        targets.push(target);
    }
    Ok((source,targets,json!({"P2_train_only_cases":seen.len(),"receipts":records})))
}
fn execute(case:&RiskCase,chosen:u8)->Result<Episode,String>{
    let o=case.observation();
    if !o.candidates.iter().any(|c|c.id==chosen&&c.legal){return Err("Illegal risk choice".into());}
    let e=case.execute(chosen)?;
    if e.chosen_id!=chosen||observation_bytes(o)?!=observation_bytes(&e.observation)?{return Err("Changed observed identity".into());}
    if let Witness::Verified(outcome)=e.witness{outcome.validate()?;}
    Ok(e)
}
fn pair_log(panel:&FrozenPanel,raw:&Model,split:Split)->Result<Vec<PairReceipt>,String>{
    if panel.split!=split{return Err("Wrong pair evidence split".into());}
    let mut log=Vec::with_capacity(panel.cases.len());
    for c in &panel.cases{
        let observation=c.observation().clone();
        let proposal=propose(raw,&observation)?;
        // Both actual selected actions execute from independent owned resets.
        let baseline=execute(c,proposal.baseline_id)?;
        let challenger=execute(c,proposal.learned_id)?;
        let pair=PairReceipt{observation,proposal,baseline,challenger};
        verify_pair(&pair)?;
        log.push(pair);
    }
    Ok(log)
}
fn train_batch(panel:&FrozenPanel,raw:&Model,seen:&mut BTreeSet<u64>)->Result<RiskBatch,String>{
    collect(&pair_log(panel,raw,Split::PairTrain)?,seen)
}
fn fit_risk(base:&RiskModel,samples:&[RiskSample])->Result<(RiskModel,Value),String>{
    let mut fitted=base.clone();let before=risk_hash(base);
    let epochs=if samples.is_empty(){0}else{RISK_EPOCHS};
    if epochs>0{fitted.fit(samples,epochs)?;}
    let after=risk_hash(&fitted);
    Ok((fitted,json!({"before":before,"after":after,"changed":before!=after,"samples":samples.len(),
        "epochs":epochs,"sample_presentations":epochs*samples.len(),"optimizer_steps":epochs*samples.len().div_ceil(BATCH_SIZE)})))
}
fn receipt_report(panel:&FrozenPanel,b:&RiskBatch)->Value{
    json!({"panel_sha256":panel.digest,"receipt_sha256":b.receipt_sha256,"total":b.total,"changed":b.changed,
        "verified_changed":b.verified_changed,"unchanged":b.unchanged,
        "changed_unknown":b.unknown,"changed_interrupted":b.interrupted,"independent_resets":b.total*2})
}
fn prevalence(samples:&[RiskSample])->Option<f64>{
    (!samples.is_empty()).then(||samples.iter().filter(|s|s.new_stop).count() as f64/samples.len() as f64)
}
fn replay(target:&[RiskSample],source:&[RiskSample],wave:usize)->Result<Vec<RiskSample>,String>{
    if target.is_empty(){return Ok(Vec::new());}
    if source.is_empty()||target.len()>2048{return Err("Risk replay budget or source missing".into());}
    Ok(target.iter().enumerate().flat_map(|(i,x)|[*x,source[(wave*17+i)%source.len()]]).collect())
}

// Exact numeric exchange between recipients; no callable skill or admission.
#[derive(Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope{
    schema:String,origin:String,features:String,outcomes:String,receipt_sha256:String,weights:Vec<u8>,weights_sha256:String,
}
const RISK_SCHEMA:&str="reflexcore.synthetic-pair-risk.v1";
const ORIGIN:&str="owned-synthetic-stock-bench";
const FEATURES:&str="baseline8/learned8/predicted-lift-unit/predicted-stop-delta-unit";
const OUTCOMES:&str="actual-paired-lift/new-candidate-only-stop";
fn export_risk(model:&RiskModel,receipts:&str)->Result<(Vec<u8>,String),String>{
    let weights=model.weight_bytes();
    let envelope=Envelope{schema:RISK_SCHEMA.into(),origin:ORIGIN.into(),features:FEATURES.into(),outcomes:OUTCOMES.into(),
        receipt_sha256:receipts.into(),weights_sha256:hash(&weights),weights};
    let bytes=serde_json::to_vec(&envelope).map_err(|e|e.to_string())?;
    if bytes.len()>16384{return Err("Risk envelope too large".into());}
    let digest=hash(&bytes);Ok((bytes,digest))
}
fn import_risk(bytes:&[u8],digest:&str,receipt:&str)->Result<RiskModel,String>{
    if bytes.len()>16384||hash(bytes)!=digest{return Err("Risk envelope integrity".into());}
    let e:Envelope=serde_json::from_slice(bytes).map_err(|_|"Invalid risk envelope")?;
    if e.schema!=RISK_SCHEMA||e.origin!=ORIGIN||e.features!=FEATURES||e.outcomes!=OUTCOMES||
        e.receipt_sha256!=receipt||e.weights_sha256!=hash(&e.weights)||e.weights.len()!=PARAMETER_COUNT*4{
        return Err("Risk envelope contract mismatch".into());
    }
    RiskModel::from_weight_bytes(&e.weights)
}

// Metrics on VERIFIED CHANGED pairs only, with all attempts counted separately.
// Avoid trivially favorable all-case Brier from identical choices.
struct RiskMetrics { n:usize,positive:usize,negative:usize,brier:Option<f64>,mae:Option<f64>,report:Value }
fn risk_metrics(log:&[PairReceipt],model:&RiskModel,train_prevalence:Option<f64>)->Result<RiskMetrics,String>{
    let mut n=0usize;let mut positive=0usize;let mut negative=0usize;let mut unchanged=0usize;
    let mut unknown=0usize;let mut interrupted=0usize;let mut brier=0.0;let mut mae=0.0;
    let mut proxy_brier=0.0;let mut raw_lift_mae=0.0;let mut prior_brier=0.0;let mut false_neg=0usize;let mut tp=0usize;let mut fp=0usize;
    let mut opportunity=0usize;
    for row in log{
        let pair=verify_pair(row)?;
        if row.proposal.baseline_id==row.proposal.learned_id{unchanged+=1;}
        match row.baseline.witness{Witness::Unknown=>unknown+=1,Witness::Interrupted=>interrupted+=1,_=>{}}
        if let Some((sample,before,_))=pair{
            n+=1;let label=if sample.new_stop{1.0}else{0.0};
            positive+=usize::from(sample.new_stop);negative+=usize::from(!sample.new_stop);
            opportunity+=usize::from(before.metrics[3]==0.0);
            let p=model.predict(sample.features)?;
            brier+=(p.new_stop_probability-label).powi(2);
            mae+=(p.lift-f64::from(sample.actual_lift)).abs();
            let proxy=row.proposal.predicted_stop_delta.max(0.0).min(1.0);
            proxy_brier+=(proxy-label).powi(2);
            raw_lift_mae+=(row.proposal.predicted_lift-f64::from(sample.actual_lift)).abs();
            if let Some(prior)=train_prevalence{prior_brier+=(prior-label).powi(2);}
            let flag=p.new_stop_probability>0.10;
            false_neg+=usize::from(sample.new_stop&&!flag);tp+=usize::from(sample.new_stop&&flag);
            fp+=usize::from(!sample.new_stop&&flag);
        }
    }
    let mean=|sum:f64|(n>0).then(||sum/n as f64);
    let brier=mean(brier);let mae=mean(mae);
    Ok(RiskMetrics{n,positive,negative,brier,mae,report:json!({"total_pairs":log.len(),"unchanged_attempted":unchanged,
        "unknown":unknown,"interrupted":interrupted,"verified_changed":n,"candidate_only_stops":positive,
        "non_new_stops":negative,"baseline_completed_opportunities":opportunity,
        "brier_changed":brier,"lift_mae_changed":mae,"raw_stop_delta_proxy_brier":mean(proxy_brier),"raw_lift_mae":mean(raw_lift_mae),
        "train_only_prevalence":train_prevalence,
        "train_prior_brier":if train_prevalence.is_some(){mean(prior_brier)}else{None},
        "risk_threshold_for_diagnostic":0.10,"false_negative_new_stops":false_neg,
        "recall":(positive>0).then(||tp as f64/positive as f64),
        "precision":(tp+fp>0).then(||tp as f64/(tp+fp) as f64)})})
}

#[derive(Clone)]
enum Policy{
    Heuristic,
    Raw(Model),
    Guarded{raw:Model,risk:RiskModel,rule:Option<RiskRule>},
}
impl Policy{
    fn select(&self,o:&Observation)->Result<u8,String>{
        match self{
            Self::Heuristic=>baseline(o),Self::Raw(model)=>learned(model,o),
            Self::Guarded{raw,risk,rule}=>{
                let p=propose(raw,o)?;
                if let Some(rule)=rule{
                    let forecast=risk.predict(features(o,&p)?)?;
                    if rule.permits(p.baseline_id!=p.learned_id,forecast.lift,forecast.new_stop_probability){
                        return Ok(p.learned_id);
                    }
                }
                Ok(p.baseline_id)
            }
        }
    }
    fn identity(&self)->Result<String,String>{
        match self{
            Self::Heuristic|Self::Guarded{rule:None,..}=>Ok("fixed-heuristic-v1".into()),
            Self::Raw(raw)=>Ok(weight_hash(raw)),
            Self::Guarded{raw,risk,rule:Some(rule)}=>Ok(hash(serde_json::to_vec(&json!({
                "schema":"reflexcore.synthetic-pair-risk-policy.v1","raw":weight_hash(raw),"risk":risk_hash(risk),
                "rule":rule,"fallback":"fixed-heuristic-v1","generator_sha256":hash(include_bytes!("risk_fixtures.rs"))
            })).map_err(|e|e.to_string())?))
        }
    }
}
fn evaluate(panel:&FrozenPanel,policy:&Policy,split:Split)->Result<Vec<Episode>,String>{
    if panel.split!=split||!matches!(split,Split::Validation|Split::Final){return Err("Wrong policy evaluation split".into());}
    panel.cases.iter().map(|c|execute(c,policy.select(c.observation())?)).collect()
}
fn calibration(log:&[PairReceipt],risk:&RiskModel)->Result<super::risk_calibration::RiskCalibrationReport,String>{
    let mut cases=Vec::new();
    for row in log{
        verify_pair(row)?;
        let changed=row.proposal.baseline_id!=row.proposal.learned_id;
        let p=risk.predict(features(&row.observation,&row.proposal)?)?;
        cases.push(RiskCalibrationCase{case_id:row.observation.id,changed,
            predicted_lift:if changed{p.lift}else{0.0},
            predicted_new_stop:if changed{p.new_stop_probability}else{0.0},
            baseline:witnessed(row.baseline.witness),challenger:witnessed(row.challenger.witness)});
    }
    calibrate(&cases)
}
fn summary(panel:&FrozenPanel,episodes:&[Episode])->Result<Value,String>{
    let mut verified=0;let mut unknown=0;let mut interrupted=0;let mut stopped=0;
    let mut sum=0.0;let mut metrics=[0.0;4];let mut digest=Sha256::new();
    for e in episodes{
        let bytes=serde_json::to_vec(e).map_err(|e|e.to_string())?;
        digest.update((bytes.len() as u64).to_le_bytes());digest.update(bytes);
        match e.witness{Witness::Unknown=>unknown+=1,Witness::Interrupted=>interrupted+=1,Witness::Verified(outcome)=>{
            outcome.validate()?;verified+=1;stopped+=usize::from(outcome.metrics[3]==1.0);sum+=utility(outcome.metrics);
            for (s,m) in metrics.iter_mut().zip(outcome.metrics){*s+=f64::from(m);}
        }}
    }
    Ok(json!({"panel_sha256":panel.digest,"decisions_sha256":format!("{:x}",digest.finalize()),
        "total":episodes.len(),"verified":verified,"unknown":unknown,"interrupted":interrupted,"verified_stopped":stopped,
        "mean_utility_verified":(verified>0).then(||sum/verified as f64),
        "mean_metrics_verified":(verified>0).then(||metrics.map(|x|x/verified as f64))}))
}

pub(super) fn run()->Result<Value,String>{
    let panels=frozen_panels()?;
    let (source_raw,targets_raw,raw_receipts)=raw_models()?;
    let source=&panels[0];let seed=RiskModel::seeded(RISK_SEED);let mut source_risk=seed.clone();let mut seen=BTreeSet::new();
    let mut source_samples=Vec::new();let mut source_fits=Vec::new();let mut receipts=Sha256::new();
    receipts.update(b"reflexcore.synthetic-risk-source-pairs.v1");
    for panel in &source.train{
        let batch=train_batch(panel,&source_raw,&mut seen)?;
        receipts.update(batch.receipt_sha256.as_bytes());
        source_samples.extend_from_slice(&batch.samples);
        let (next,report)=fit_risk(&source_risk,&batch.samples)?;
        source_risk=next;source_fits.push(json!({"training":receipt_report(panel,&batch),"fit":report}));
    }
    if source_samples.is_empty(){return Err("No verified changed source pair labels".into());}
    let source_prior=prevalence(&source_samples);
    let receipt_hash=format!("{:x}",receipts.finalize());
    let (exported,export_hash)=export_risk(&source_risk,&receipt_hash)?;
    let source_validation_pairs=pair_log(&source.validation,&source_raw,Split::Validation)?;
    let raw_source_validation=evaluate(&source.validation,&Policy::Raw(source_raw.clone()),Split::Validation)?;
    let source_risk_validation=risk_metrics(&source_validation_pairs,&source_risk,source_prior)?;
    let mut studies=Vec::new();let mut final_state=Vec::new();
    for (target,raw) in panels[1..].iter().zip(&targets_raw){
        let imported=import_risk(&exported,&export_hash,&receipt_hash)?;
        if imported.weight_bytes()!=source_risk.weight_bytes(){return Err("Risk recipient mismatch".into());}
        // One independent calibration pair log and one validation pair log
        // per target, reused only because its raw proposal model is immutable.
        let cal=pair_log(&target.calibration,raw,Split::Calibration)?;
        let val_pairs=pair_log(&target.validation,raw,Split::Validation)?;
        let mut cumulative=Vec::new();let mut selected=Policy::Heuristic;let mut waves=Vec::new();let mut last=None;
        for (wave,panel) in target.train.iter().enumerate(){
            let batch=train_batch(panel,raw,&mut seen)?;
            cumulative.extend_from_slice(&batch.samples);
            let target_prior=prevalence(&cumulative);
            let (scratch,scratch_fit)=fit_risk(&seed,&cumulative)?;
            let (adapted,adapted_fit)=fit_risk(&imported,&cumulative)?;
            let mixed=replay(&cumulative,&source_samples,wave)?;
            let (candidate,replay_fit)=fit_risk(&imported,&mixed)?;
            let repeated:Vec<_>=cumulative.iter().flat_map(|s|[*s,*s]).collect();
            let (repeat,repeat_fit)=fit_risk(&imported,&repeated)?;
            if repeated.len()!=mixed.len(){return Err("Unmatched risk fit control budget".into());}
            let calibration_report=calibration(&cal,&candidate)?;
            let challenger=Policy::Guarded{raw:raw.clone(),risk:candidate.clone(),rule:calibration_report.chosen};
            let before=evaluate(&target.validation,&selected,Split::Validation)?;
            let after=evaluate(&target.validation,&challenger,Split::Validation)?;
            let raw_retention=evaluate(&source.validation,&Policy::Raw(raw.clone()),Split::Validation)?;
            let gate=progression_gate::evaluate(&pairs(&before,&after)?,&pairs(&raw_source_validation,&raw_retention)?)?;
            let risk_retention=risk_metrics(&source_validation_pairs,&candidate,source_prior)?;
            let target_risk_validation=risk_metrics(&val_pairs,&candidate,target_prior)?;
            // A risk head cannot establish discrimination with an absent
            // class. This fixed support gate is separate from predictive error.
            let class_support=source_samples.iter().any(|s|s.new_stop)
                &&source_samples.iter().any(|s|!s.new_stop)
                &&cumulative.iter().any(|s|s.new_stop)&&cumulative.iter().any(|s|!s.new_stop)
                &&risk_retention.positive>0&&risk_retention.negative>0
                &&target_risk_validation.positive>0&&target_risk_validation.negative>0;
            let enough=risk_retention.n>=16&&source_risk_validation.n>=16;
            let noninferior=enough&&match(risk_retention.brier,source_risk_validation.brier,risk_retention.mae,source_risk_validation.mae){
                (Some(a),Some(b),Some(c),Some(d))=>a<=b+0.02&&c<=d+0.05,_=>false
            };
            let prior_identity=selected.identity()?;
            let promoted=!cumulative.is_empty()&&calibration_report.chosen.is_some()&&gate.accepted&&noninferior&&class_support;
            if promoted{selected=challenger.clone();}
            waves.push(json!({"wave":wave,"training":receipt_report(panel,&batch),"cumulative_verified_changed":cumulative.len(),
                "scratch_fit":scratch_fit,"adapted_fit":adapted_fit,"replay_fit":replay_fit,"compute_repeat_fit":repeat_fit,
                "calibration":calibration_report,"target_risk_metrics":{
                    "scratch":risk_metrics(&val_pairs,&scratch,target_prior)?.report,
                    "adapted":risk_metrics(&val_pairs,&adapted,target_prior)?.report,
                    "replay":target_risk_validation.report,
                    "compute_repeat":risk_metrics(&val_pairs,&repeat,target_prior)?.report
                },
                "source_risk_noninferior":noninferior,"risk_class_support":class_support,"source_risk_validation":risk_retention.report,
                "raw_source_and_target_gate":gate,"promoted":promoted,"prior_identity":prior_identity,
                "challenger_identity":challenger.identity()?,"selected_identity":selected.identity()?,
                "target_before":summary(&target.validation,&before)?,"target_after":summary(&target.validation,&after)?
            }));
            last=Some((scratch,adapted,candidate,repeat,challenger,target_prior));
        }
        studies.push(json!({"domain":target.domain,"raw_weights_sha256":weight_hash(raw),
            "source_risk_import_sha256":risk_hash(&imported),"calibration_pairs":cal.len(),"validation_pairs":val_pairs.len(),
            "waves":waves,"validation_selected_identity":selected.identity()?}));
        final_state.push((selected,last.ok_or("No target wave")?));
    }
    // Final is opened only after all selection/threshold decisions are frozen.
    let source_final_pairs=pair_log(&source.final_panel,&source_raw,Split::Final)?;
    let source_final=evaluate(&source.final_panel,&Policy::Raw(source_raw.clone()),Split::Final)?;
    let mut final_reports=Vec::new();
    for ((target,raw),(selected,(scratch,adapted,risk,repeat,challenger,prior))) in panels[1..].iter().zip(&targets_raw).zip(final_state){
        let pairs_final=pair_log(&target.final_panel,raw,Split::Final)?;
        let baseline=evaluate(&target.final_panel,&Policy::Heuristic,Split::Final)?;
        let raw_final=evaluate(&target.final_panel,&Policy::Raw(raw.clone()),Split::Final)?;
        let selective_final=evaluate(&target.final_panel,&challenger,Split::Final)?;
        let selected_final=evaluate(&target.final_panel,&selected,Split::Final)?;
        let raw_source=evaluate(&source.final_panel,&Policy::Raw(raw.clone()),Split::Final)?;
        final_reports.push(json!({"domain":target.domain,"selected_identity":selected.identity()?,
            "baseline":summary(&target.final_panel,&baseline)?,
            "raw":summary(&target.final_panel,&raw_final)?,"raw_vs_baseline":descriptive_delta(&baseline,&raw_final)?,
            "selective_candidate":summary(&target.final_panel,&selective_final)?,
            "selective_vs_baseline":descriptive_delta(&baseline,&selective_final)?,
            "validation_selected":summary(&target.final_panel,&selected_final)?,
            "selected_vs_baseline":descriptive_delta(&baseline,&selected_final)?,
            "raw_source_vs_frozen_parent":descriptive_delta(&source_final,&raw_source)?,
            "target_risk_final":{"scratch":risk_metrics(&pairs_final,&scratch,prior)?.report,
                "adapted":risk_metrics(&pairs_final,&adapted,prior)?.report,"replay":risk_metrics(&pairs_final,&risk,prior)?.report,
                "compute_repeat":risk_metrics(&pairs_final,&repeat,prior)?.report},
            "source_risk_final_replay":risk_metrics(&source_final_pairs,&risk,source_prior)?.report
        }));
    }
    Ok(json!({"schema":"reflexcore.transfer-risk.v1","scope":"owned_synthetic_only","activation":false,"persistence":false,
        "risk_parameters":PARAMETER_COUNT,"risk_epochs_per_fit":RISK_EPOCHS,"risk_waves":WAVES,
        "raw_training":raw_receipts,"source_raw_checkpoint":weight_hash(&source_raw),
        "source_risk_fits":source_fits,"source_risk_checkpoint":risk_hash(&source_risk),
        "source_risk_envelope":{"schema":RISK_SCHEMA,"bytes":exported.len(),"sha256":export_hash,"receipt_sha256":receipt_hash},
        "source_risk_validation":source_risk_validation.report,
        "source_risk_final":risk_metrics(&source_final_pairs,&source_risk,source_prior)?.report,
        "source_final":summary(&source.final_panel,&source_final)?,
        "target_studies":studies,"final_reports":final_reports,
        "allocated_cases":1728,"training_pair_cases_observed":seen.len(),
        "pair_resets":{"train":seen.len()*2,"calibration":512,"validation":768,"final":768},
        "interpretation":"Risk predictors are synthetic forecasts; no probability guarantee, promotion or permission from a weight hash. Final evidence is descriptive."
    }))
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn exact_risk_numeric_exchange_and_tamper_refusal(){
        let model=RiskModel::seeded(10);
        let receipt="a".repeat(64);
        let (bytes,digest)=export_risk(&model,&receipt).unwrap();
        assert_eq!(import_risk(&bytes,&digest,&receipt).unwrap().weight_bytes(),model.weight_bytes());
        assert!(import_risk(&bytes,&digest,&"b".repeat(64)).is_err());
        let mut corrupt=bytes.clone();corrupt[0]^=1;
        assert!(import_risk(&corrupt,&digest,&receipt).is_err());
    }
    #[test]
    fn unchanged_pairs_cannot_dilute_risk_brier_denominator(){
        use super::super::contract::{Candidate,Outcome};
        use super::super::selective_policy::Proposal;
        let model=RiskModel::seeded(3);
        let mut receipts=Vec::new();
        for id in 0..100u64 {
            let changed=id>=95;
            let o=Observation{id,panel:Panel::TargetTest,candidates:vec![
                Candidate{id:1,legal:true,features:[0.2;8]},
                Candidate{id:2,legal:true,features:[0.4;8]},
            ]};
            let proposal=Proposal{baseline_id:1,learned_id:if changed{2}else{1},
                predicted_lift:if changed{0.1}else{0.0},predicted_stop_delta:0.0};
            let baseline=Episode{observation:o.clone(),chosen_id:1,witness:Witness::Verified(Outcome{metrics:[0.8,0.2,0.2,0.0]})};
            let challenger=Episode{observation:o.clone(),chosen_id:proposal.learned_id,
                witness:Witness::Verified(Outcome{metrics:[0.8,0.2,0.2,if id==99{1.0}else{0.0}]})};
            receipts.push(PairReceipt{observation:o,proposal,baseline,challenger});
        }
        let metrics=risk_metrics(&receipts,&model,Some(0.0)).unwrap();
        assert_eq!(metrics.n,5);assert_eq!(metrics.positive,1);
        assert_eq!(metrics.report["unchanged_attempted"],95);
        assert_eq!(metrics.report["train_prior_brier"],0.2);
    }
    #[test]
    fn forbidden_nontraining_fit_and_repeatable_reporting(){
        let panels=frozen_panels().unwrap();let (source,_,_)=raw_models().unwrap();
        let mut seen=BTreeSet::new();
        assert!(train_batch(&panels[0].final_panel,&source,&mut seen).is_err());
        assert!(seen.is_empty());
        let a=run().unwrap();let b=run().unwrap();assert_eq!(a,b);
        assert_eq!(a["activation"],false);
        for study in a["target_studies"].as_array().unwrap(){
            let mut selected="fixed-heuristic-v1".to_string();
            for w in study["waves"].as_array().unwrap(){
                assert_eq!(w["prior_identity"],selected);
                if w["promoted"].as_bool().unwrap(){
                    assert!(w["source_risk_noninferior"].as_bool().unwrap());
                    assert!(w["risk_class_support"].as_bool().unwrap());
                    assert!(w["raw_source_and_target_gate"]["accepted"].as_bool().unwrap());
                    selected=w["challenger_identity"].as_str().unwrap().to_string();
                }
                assert_eq!(w["selected_identity"],selected);
            }
            assert_eq!(study["validation_selected_identity"],selected);
        }
    }
}
