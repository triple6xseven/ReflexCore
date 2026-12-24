// Study-only orchestration. Derived fixture source differs only in the two
// descriptor fields, frozen new seed/ID namespace, and schema ownership.
use super::{contract::{Candidate,Episode,Panel,Sample,Witness},model::Model,
            control_fixture::{self as fixtures,FixtureCase},versioned::Schema};
use crate::replanning::retain;
use serde_json::{json,Value};
use sha2::{Sha256,Digest};
use std::collections::{BTreeMap,BTreeSet};

const EPS:f64=1e-6;
const EPOCHS:usize=64;
const PANELS:[Panel;4]=[Panel::SourceTrain,Panel::SourceTest,Panel::TargetAdapt,Panel::TargetTest];
const SCHEMAS:[Schema;2]=[Schema::V1Clipped,Schema::V2Overflow];
const ARMS:[&str;7]=["heuristic","untrained","source_frozen","target_scratch","target_only","target_replay","target_repeat"];
const NAMES:[&str;4]=["source_train","source_test","target_adapt","target_test"];

fn utility(m:[f32;4])->f64{
    let [p,t,r,s]=m.map(f64::from);
    p-(t+r)/4.-s
}
fn heuristic(c:&Candidate)->f64{
    let [_,_,_,fresh,effort,resource,ready,uncertain]=c.features.map(f64::from);
    fresh+ready-effort-resource-uncertain
}
fn select(case:&FixtureCase,score:impl Fn(&Candidate)->Result<f64,String>)->Result<u8,String>{
    case.observation().validate()?;
    let mut best:Option<(u8,f64)>=None;
    for c in case.observation().candidates.iter().filter(|c|c.legal){
        let s=score(c)?;
        if !s.is_finite(){return Err("nonfinite score".into())}
        best=retain(best,Some((c.id,s)),|p,n|n.1>p.1||(n.1==p.1&&n.0<p.0)).0;
    }
    best.map(|p|p.0).ok_or("no legal choice".into())
}
fn fresh_cases(panel:Panel,family:usize,schema:Schema)->Vec<FixtureCase>{
    let mut cases=fixtures::cases(panel,family,schema);
    cases.sort_by_key(|c|c.observation().id);cases
}
fn witness_eq(a:Witness,b:Witness)->bool{
    match(a,b){
        (Witness::Verified(x),Witness::Verified(y))=>x.metrics==y.metrics,
        (Witness::Unknown,Witness::Unknown)|(Witness::Interrupted,Witness::Interrupted)=>true,
        _=>false
    }
}
fn checked_episode(case:&FixtureCase,id:u8)->Result<Episode,String>{
    let episode=case.execute(id)?;
    let expect=case.observation();
    episode.observation.validate()?;
    if episode.chosen_id!=id || expect.id!=episode.observation.id ||
       expect.panel!=episode.observation.panel ||
       serde_json::to_value(expect).map_err(|e|e.to_string())?!=serde_json::to_value(&episode.observation).map_err(|e|e.to_string())? {
        return Err("changed observation in receipt".into())
    }
    if let Witness::Verified(m)=episode.witness {m.validate()?;}
    Ok(episode)
}
fn key(x:[f32;8])->[u32;8]{x.map(|v|if v==0.{0}else{v.to_bits()})}
fn preaction_match(a:&FixtureCase,b:&FixtureCase)->Result<(),String>{
    let (a,b)=(a.observation(),b.observation());
    a.validate()?; b.validate()?;
    if a.id!=b.id||a.panel!=b.panel||a.candidates.len()!=b.candidates.len() {return Err("pair identity".into())}
    for (x,y) in a.candidates.iter().zip(&b.candidates){
        if x.id!=y.id||x.legal!=y.legal||[0,1,2,3,6,7].iter().any(|&i|x.features[i]!=y.features[i]){
            return Err("representation changed nonbudget observation".into())
        }
    }
    Ok(())
}
fn digest_json(value:impl serde::Serialize)->Result<String,String>{
    let bytes=serde_json::to_vec(&value).map_err(|e|e.to_string())?;
    Ok(format!("{:x}",Sha256::digest(bytes)))
}
struct Batch{schema:Schema,panel:Panel,episodes:Vec<Episode>,samples:Vec<Sample>}
impl Batch{
    fn collect(schema:Schema,panel:Panel,cases:&[FixtureCase])->Result<Self,String>{
        if !panel.is_training(){return Err("holdout cannot fit".into())}
        let mut batch=Self{schema,panel,episodes:vec![],samples:vec![]};
        for(i,c)in cases.iter().enumerate(){
            if c.schema()!=schema || c.observation().panel!=panel{return Err("training schema/panel mismatch".into())}
            let mut legal:Vec<u8>=c.observation().candidates.iter().filter(|c|c.legal).map(|c|c.id).collect();
            legal.sort_unstable();
            let ep=checked_episode(c,legal[i%legal.len()])?;
            if let Some(sample)=ep.training_sample()?{batch.samples.push(sample)}
            batch.episodes.push(ep);
        }
        Ok(batch)
    }
}
#[derive(Clone)]
struct Policy{schema:Schema,model:Model}
impl Policy{
    fn seeded(schema:Schema,seed:u64)->Self{Self{schema,model:Model::seeded(seed)}}
    fn weights(&self)->String{format!("{:x}",Sha256::digest(self.model.weight_bytes()))}
    fn fit(&mut self,batch:&Batch)->Result<Value,String>{
        if self.schema!=batch.schema{return Err("feature-schema mismatch before fit".into())}
        let initial=self.weights();
        let counts=summary(&batch.episodes)?;
        let epochs=if batch.samples.is_empty(){0}else{EPOCHS};
        if counts["verified"].as_u64()!=Some(batch.samples.len() as u64){return Err("sample count".into())}
        if epochs!=0{self.model.fit(&batch.samples,epochs)?;}
        Ok(json!({"schema":batch.schema,"panel":batch.panel,"total":batch.episodes.len(),
                 "verified":counts["verified"],"unknown":counts["unknown"],"interrupted":counts["interrupted"],
                 "samples":batch.samples.len(),"epochs":epochs,"sample_presentations":epochs*batch.samples.len(),
                 "episodes_sha256":digest_json(&batch.episodes)?,
                 "initial_weights_sha256":initial,"final_weights_sha256":self.weights()}))
    }
    fn choose(&self,c:&FixtureCase)->Result<u8,String>{
        if self.schema!=c.schema(){return Err("feature-schema mismatch before score".into())}
        select(c,|candidate|{
            let p=self.model.predict(candidate.features);
            if !p.iter().all(|v|(0.0..=1.0).contains(v)){return Err("invalid forecast".into())}
            Ok(utility(p))
        })
    }
}
fn training_match(a:&Batch,b:&Batch)->Result<(),String>{
    if a.schema==b.schema||a.panel!=b.panel||a.samples.len()!=b.samples.len()||a.episodes.len()!=b.episodes.len(){return Err("unmatched training".into())}
    for(x,y)in a.episodes.iter().zip(&b.episodes){
        if x.observation.id!=y.observation.id||x.chosen_id!=y.chosen_id||!witness_eq(x.witness,y.witness){
            return Err("different logged training choice/label".into())
        }
    }
    Ok(())
}
fn summary(episodes:&[Episode])->Result<Value,String>{
    let (mut verified,mut unknown,mut interrupted,mut stopped)=(0,0,0,0);
    let mut sum=[0.;4];let mut sum_utility=0.;
    let mut decisions=vec![];
    for e in episodes{
        decisions.push((e.observation.id,e.chosen_id,e.witness));
        match e.witness{
            Witness::Verified(x)=>{
                verified+=1;stopped+=usize::from(x.metrics[3]==1.);
                for(i,v)in x.metrics.iter().enumerate(){sum[i]+=f64::from(*v)}
                sum_utility+=utility(x.metrics)
            },
            Witness::Unknown=>unknown+=1,
            Witness::Interrupted=>interrupted+=1
        }
    }
    let mean=|s:f64|(verified>0).then(||s/verified as f64);
    Ok(json!({"total":episodes.len(),"verified":verified,"unknown":unknown,"interrupted":interrupted,
              "verified_stopped":stopped,"mean_progress":mean(sum[0]),"mean_time":mean(sum[1]),
              "mean_resource":mean(sum[2]),"mean_stopped":mean(sum[3]),"mean_utility":mean(sum_utility),
              "receipt_sha256":digest_json(&episodes)?,
              "decision_sha256":digest_json(&decisions)?}))
}
fn compare(a:&[Episode],b:&[Episode])->Result<Value,String>{
    if a.len()!=b.len(){return Err("unmatched evaluation".into())}
    let(mut wins,mut losses,mut ties,mut aonly,mut bonly,mut neither,mut same_action,mut total_same_action)=(0,0,0,0,0,0,0,0);
    let mut delta=0.;
    for(x,y)in a.iter().zip(b){
        if x.observation.id!=y.observation.id||x.observation.panel!=y.observation.panel{return Err("paired identity".into())}
        total_same_action+=usize::from(x.chosen_id==y.chosen_id);
        match(x.witness,y.witness){
            (Witness::Verified(u),Witness::Verified(v))=>{
                same_action+=usize::from(x.chosen_id==y.chosen_id);
                let d=utility(u.metrics)-utility(v.metrics);
                delta+=d;
                if d>EPS{wins+=1}else if d< -EPS{losses+=1}else{ties+=1}
            },
            (Witness::Verified(_),_)=>aonly+=1,
            (_,Witness::Verified(_))=>bonly+=1,
            _=>neither+=1
        }
    }
    let both=wins+losses+ties;
    Ok(json!({"total":a.len(),"both_verified":both,"wins":wins,"losses":losses,"ties":ties,
              "a_only_verified":aonly,"b_only_verified":bonly,"neither_verified":neither,
              "same_action_both_verified":same_action,"same_action_all":total_same_action,
              "mean_paired_utility_delta":(both>0).then(||delta/both as f64)}))
}
struct Arm{weights:Option<String>, evals:[Vec<Episode>;2]}
fn evaluate(model:Option<&Policy>,cases:&[FixtureCase],heuristic_cases:&[FixtureCase])->Result<Vec<Episode>,String>{
    if cases.len()!=heuristic_cases.len(){return Err("heuristic input count".into())}
    cases.iter().zip(heuristic_cases).map(|(c,h)|{
        if c.observation().panel.is_training(){return Err("training case scored as test".into())}
        preaction_match(c,h)?;
        let id=match model{
            Some(m)=>m.choose(c)?,
            None=>{
                if h.schema()!=Schema::V1Clipped{return Err("heuristic must stay v1".into())}
                select(h,|k|Ok(heuristic(k)))?
            }
        };
        checked_episode(c,id)
    }).collect()
}
fn alias_audit(cases:&[FixtureCase])->Result<Value,String>{
    let(mut verified,mut legal,mut dup,mut dup_verified,mut conflict,mut stopped_conflict,mut lost,mut sat_t,mut sat_r,mut sat_both)=(0,0,0,0,0,0,0,0,0,0);
    let mut lost_total=0.;
    let mut examples=vec![];
    for c in cases{
        let mut keys=BTreeSet::new();
        let mut duplicate=false;
        let mut groups:BTreeMap<[u32;8],Vec<(u8,[f32;4])>>=BTreeMap::new();
        for p in c.observation().candidates.iter().filter(|p|p.legal){
            legal+=1;
            duplicate|=!keys.insert(key(p.features));
            sat_t+=usize::from(p.features[4]==1.);
            sat_r+=usize::from(p.features[5]==1.);
            sat_both+=usize::from(p.features[4]==1.&&p.features[5]==1.);
            if let Witness::Verified(o)=checked_episode(c,p.id)?.witness{
                groups.entry(key(p.features)).or_default().push((p.id,o.metrics));
            }
        }
        dup+=usize::from(duplicate);
        if groups.is_empty(){continue}
        verified+=1;dup_verified+=usize::from(duplicate);
        let(mut different,mut stopped_diff)=(false,false);
        let(mut unrestricted,mut allowed)=(f64::NEG_INFINITY,f64::NEG_INFINITY);
        for(k,mut group)in groups{
            group.sort_by_key(|x|x.0);
            let low=group[0];
            allowed=allowed.max(utility(low.1));
            for other in group{
                unrestricted=unrestricted.max(utility(other.1));
                if other.1!=low.1 {
                    different=true;stopped_diff|=other.1[3]!=low.1[3];
                    examples.push(json!({"case_id":c.observation().id,"features":k.map(f32::from_bits),"low_id":low.0,"low_metrics":low.1,"other_id":other.0,"other_metrics":other.1}))
                }
            }
        }
        conflict+=usize::from(different);stopped_conflict+=usize::from(stopped_diff);
        let regret=unrestricted-allowed;
        if regret>EPS{
            lost+=1;lost_total+=regret;
            examples.push(json!({"case_id":c.observation().id,"oracle_tie_regret":regret,
                                "best":unrestricted,"best_low_id_representative":allowed}));
        }
    }
    Ok(json!({"cases":cases.len(),"verified_cases":verified,"legal_candidates":legal,
             "duplicate_feature_cases":dup,"duplicate_feature_verified_cases":dup_verified,
             "conflicting_verified_cases":conflict,"stopped_conflict_cases":stopped_conflict,
             "oracle_tie_penalty_cases":lost,"regret_floor_total":lost_total,
             "effort_saturated":sat_t,"resource_saturated":sat_r,"both_saturated":sat_both,
             "examples":examples}))
}
fn paired_panel_audit(a:&[FixtureCase],b:&[FixtureCase])->Result<Value,String>{
    let mut parity=0;
    for(x,y)in a.iter().zip(b){
        preaction_match(x,y)?;
        for p in x.observation().candidates.iter().filter(|p|p.legal){
            if !witness_eq(checked_episode(x,p.id)?.witness,checked_episode(y,p.id)?.witness){
                return Err("schema changed simulation outcomes".into())
            }
            parity+=1;
        }
    }
    Ok(json!({"case_ids_sha256":digest_json(a.iter().map(|c|c.observation().id).collect::<Vec<_>>())?,
             "counterfactual_legal_receipts_parity":parity,"v1":alias_audit(a)?,"v2":alias_audit(b)?}))
}
const MEANS:[&str;5]=["mean_utility","mean_progress","mean_time","mean_resource","mean_stopped"];
const COUNTS:[&str;5]=["total","verified","unknown","interrupted","verified_stopped"];
const COMP_FIELDS:[&str;9]=["total","both_verified","wins","losses","ties","a_only_verified","b_only_verified","neither_verified","same_action_both_verified"];
fn mean_sum(families:&[Value],path:&str,mean_fields:&[&str],count_fields:&[&str])->Value{
    let mut row=serde_json::Map::new();
    for &m in mean_fields{
        let vals:Vec<f64>=families.iter().filter_map(|f|f.pointer(path).and_then(|v|v.get(m)).and_then(|v|v.as_f64())).collect();
        if vals.len()==families.len(){row.insert(m.into(),json!(vals.iter().sum::<f64>()/vals.len() as f64));}
        else {row.insert(m.into(),Value::Null);}
    }
    for &m in count_fields{
        let sum=families.iter().map(|f|f.pointer(path).and_then(|v|v.get(m)).and_then(|v|v.as_u64()).expect("count field")).sum::<u64>();
        row.insert(m.into(),json!(sum));
    }
    Value::Object(row)
}
const REPLAY_BATCH:usize=16;
impl Policy {
    // All four original Policy methods are unchanged. Replay is a new,
    // separately qualified same-schema path. No serialized artifact loading.
    fn fit_replay(&mut self,source:&Batch,target:&Batch)->Result<Value,String>{
        if self.schema!=Schema::V2Overflow||self.schema!=source.schema||self.schema!=target.schema||
           source.panel!=Panel::SourceTrain||target.panel!=Panel::TargetAdapt||
           source.samples.is_empty()||target.samples.is_empty(){
            return Err("replay requires matching v2 verified training panels".into())
        }
        let source_summary=summary(&source.episodes)?;
        let target_summary=summary(&target.episodes)?;
        if source_summary["verified"].as_u64()!=Some(source.samples.len() as u64)||
           target_summary["verified"].as_u64()!=Some(target.samples.len() as u64){
            return Err("replay provenance count".into())
        }
        let source_ids:Vec<_>=source.episodes.iter().filter(|e|matches!(e.witness,Witness::Verified(_))).map(|e|e.observation.id).collect();
        let initial=self.weights();
        let mut candidate=self.clone();
        let mut exposures=vec![0usize;source.samples.len()];
        let mut schedule=vec![];
        for epoch in 0..EPOCHS{
            // The target sequence is exact. Source updates happen only after
            // this target pass, at unchanged Model::fit learning rate.
            candidate.model.fit(&target.samples,1)?;
            let indices:Vec<_>=(0..REPLAY_BATCH).map(|j|(epoch*REPLAY_BATCH+j)%source.samples.len()).collect();
            let samples:Vec<_>=indices.iter().map(|&i|{exposures[i]+=1;source.samples[i]}).collect();
            schedule.push(indices.iter().map(|&i|source_ids[i]).collect::<Vec<_>>());
            candidate.model.fit(&samples,1)?;
        }
        *self=candidate;
        Ok(json!({"schema":self.schema,"panel":target.panel,"source_panel":source.panel,
                 "total":target.episodes.len(),"verified":target_summary["verified"],"unknown":target_summary["unknown"],
                 "interrupted":target_summary["interrupted"],"target_samples":target.samples.len(),"target_epochs":EPOCHS,
                 "target_presentations":EPOCHS*target.samples.len(),"target_minibatches":EPOCHS*target.samples.len().div_ceil(16),
                 "target_episodes_sha256":digest_json(&target.episodes)?,
                 "source_episodes_sha256":digest_json(&source.episodes)?,
                 "initial_weights_sha256":initial,"final_weights_sha256":self.weights(),
                 "source_replay":{"batch_size":REPLAY_BATCH,"minibatches":EPOCHS,"presentations":EPOCHS*REPLAY_BATCH,
                                  "source_unique_samples":exposures.iter().filter(|&&n|n>0).count(),
                                  "min_presentations_per_source_sample":exposures.iter().min(),
                                  "max_presentations_per_source_sample":exposures.iter().max(),
                                  "schedule_case_ids_sha256":digest_json(&schedule)?,"schedule_case_ids":schedule,
                                  "mode":"cyclic ordered verified source indices after each target pass"}}))
    }
}
impl Policy{
    // Same exact model, target passes and +16 update placement as prior
    // source replay. The additional rows come from TargetAdapt instead.
    fn fit_target_repeat(&mut self,target:&Batch)->Result<Value,String>{
        if self.schema!=Schema::V2Overflow||self.schema!=target.schema||
           target.panel!=Panel::TargetAdapt||target.samples.is_empty(){
            return Err("target repeat requires matching v2 verified TargetAdapt".into())
        }
        let target_summary=summary(&target.episodes)?;
        if target_summary["verified"].as_u64()!=Some(target.samples.len() as u64){
            return Err("target repeat provenance count".into())
        }
        let target_ids:Vec<_>=target.episodes.iter().filter(|e|matches!(e.witness,Witness::Verified(_))).map(|e|e.observation.id).collect();
        let initial=self.weights();
        let mut candidate=self.clone();
        let mut exposures=vec![0usize;target.samples.len()];
        let mut schedule=vec![];
        for epoch in 0..EPOCHS{
            candidate.model.fit(&target.samples,1)?;
            let indices:Vec<_>=(0..REPLAY_BATCH).map(|j|(epoch*REPLAY_BATCH+j)%target.samples.len()).collect();
            let samples:Vec<_>=indices.iter().map(|&i|{exposures[i]+=1;target.samples[i]}).collect();
            schedule.push(indices.iter().map(|&i|target_ids[i]).collect::<Vec<_>>());
            candidate.model.fit(&samples,1)?;
        }
        *self=candidate;
        Ok(json!({"schema":self.schema,"panel":target.panel,
                 "total":target.episodes.len(),"verified":target_summary["verified"],"unknown":target_summary["unknown"],
                 "interrupted":target_summary["interrupted"],"target_samples":target.samples.len(),"target_epochs":EPOCHS,
                 "target_base_presentations":EPOCHS*target.samples.len(),
                 "target_base_minibatches":EPOCHS*target.samples.len().div_ceil(16),
                 "target_total_presentations":EPOCHS*(target.samples.len()+REPLAY_BATCH),
                 "target_total_minibatches":EPOCHS*(target.samples.len().div_ceil(16)+1),
                 "target_episodes_sha256":digest_json(&target.episodes)?,
                 "initial_weights_sha256":initial,"final_weights_sha256":self.weights(),
                 "extra_target_repeat":{"batch_size":REPLAY_BATCH,"minibatches":EPOCHS,"presentations":EPOCHS*REPLAY_BATCH,
                                  "target_unique_samples":exposures.iter().filter(|&&n|n>0).count(),
                                  "min_presentations_per_target_sample":exposures.iter().min(),
                                  "max_presentations_per_target_sample":exposures.iter().max(),
                                  "schedule_case_ids_sha256":digest_json(&schedule)?,"schedule_case_ids":schedule,
                                  "mode":"cyclic ordered verified target indices after each target pass"}}))
    }
}
struct Family{index:usize,heuristic_panels:[Vec<FixtureCase>;4],panels:[Vec<FixtureCase>;4],models:[Policy;6],training:Value}
fn train_family(index:usize,seen:[&mut BTreeSet<u64>;2])->Result<Family,String>{
    let [seen1,seen2]=seen;
    let [p1,p2]=SCHEMAS.map(|schema|PANELS.map(|p|fresh_cases(p,index,schema)));
    for(i,(a,b))in p1.iter().zip(&p2).enumerate(){
        if a.len()!=b.len()||a.len()!=[256,128,32,128][i]{return Err("panel size".into())}
        for(x,y)in a.iter().zip(b){
            preaction_match(x,y)?;
            if !seen1.insert(x.observation().id)||!seen2.insert(y.observation().id){return Err("duplicate case id".into())}
        }
    }
    let source=Batch::collect(Schema::V2Overflow,Panel::SourceTrain,&p2[0])?;
    let target=Batch::collect(Schema::V2Overflow,Panel::TargetAdapt,&p2[2])?;
    let fresh=Policy::seeded(Schema::V2Overflow,20261226+index as u64);
    let mut frozen=fresh.clone();
    let source_report=frozen.fit(&source)?;
    let mut scratch=fresh.clone();let scratch_report=scratch.fit(&target)?;
    let mut only=frozen.clone();let only_report=only.fit(&target)?;
    // Verify that one target epoch at a time (the replay path structure)
    // is bit-equivalent to the prior 64-epoch target-only recipe.
    let mut check=frozen.clone();
    for _ in 0..EPOCHS{check.model.fit(&target.samples,1)?;}
    if check.weights()!=only.weights(){return Err("target pass sequence mismatch".into())}
    let mut replay=frozen.clone();let replay_report=replay.fit_replay(&source,&target)?;
    if replay_report["target_episodes_sha256"]!=only_report["episodes_sha256"]||
       replay_report["target_presentations"]!=only_report["sample_presentations"]||
       replay_report["initial_weights_sha256"]!=only_report["initial_weights_sha256"]{
        return Err("unmatched replay target receipt/exposure/start weights".into())
    }
    let mut repeat=frozen.clone();let repeat_report=repeat.fit_target_repeat(&target)?;
    let number=|v:&Value|v.as_u64().expect("compute count");
    if repeat_report["target_episodes_sha256"]!=replay_report["target_episodes_sha256"]||
       repeat_report["initial_weights_sha256"]!=replay_report["initial_weights_sha256"]||
       repeat_report["target_base_presentations"]!=replay_report["target_presentations"]||
       repeat_report["target_base_minibatches"]!=replay_report["target_minibatches"]||
       repeat_report["extra_target_repeat"]["batch_size"]!=replay_report["source_replay"]["batch_size"]||
       repeat_report["extra_target_repeat"]["presentations"]!=replay_report["source_replay"]["presentations"]||
       repeat_report["extra_target_repeat"]["minibatches"]!=replay_report["source_replay"]["minibatches"]||
       number(&repeat_report["target_total_presentations"])!=number(&replay_report["target_presentations"])+number(&replay_report["source_replay"]["presentations"])||
       number(&repeat_report["target_total_minibatches"])!=number(&replay_report["target_minibatches"])+number(&replay_report["source_replay"]["minibatches"]){
        return Err("unmatched equal-compute control".into())
    }
    Ok(Family{index,heuristic_panels:p1,panels:p2,models:[fresh,frozen,scratch,only,replay,repeat],
        training:json!({"source":source_report,"target_scratch":scratch_report,
                        "target_only":only_report,"target_replay":replay_report,"target_repeat":repeat_report,
                        "extra_compute_control":{"matched_sample_presentations_and_batch_shape":true,"target_exposure_match_only_with_base":true},
                        "target_sequence_invariant":{"matched_one_epoch_fit_weights":true,"qualification_extra_target_presentations":EPOCHS*target.samples.len(),
                                                     "note":"qualification re-fit only, not a scored arm or hidden replay compute"}})})
}
fn run_arms(family:&Family)->Result<Vec<Arm>,String>{
    let mut arms=vec![];
    for model in std::iter::once(None).chain(family.models.iter().map(Some)){
        arms.push(Arm{weights:model.map(Policy::weights),evals:[
            evaluate(model,&family.panels[1],&family.heuristic_panels[1])?,
            evaluate(model,&family.panels[3],&family.heuristic_panels[3])?]});
    }
    Ok(arms)
}
fn report_arms(arms:&[Arm])->Result<Value,String>{
    let mut map=serde_json::Map::new();
    for(name,arm)in ARMS.into_iter().zip(arms){
        map.insert(name.into(),json!({"weights_sha256":arm.weights,"schema":if name=="heuristic"{Schema::V1Clipped}else{Schema::V2Overflow},
             "source_test":summary(&arm.evals[0])?,
             "target_test":summary(&arm.evals[1])?}));
    }
    Ok(Value::Object(map))
}
const COMPARISONS:[(&str,usize,usize,usize);22]=[
    ("replay_vs_target_repeat_target",5,6,1),("replay_vs_target_repeat_source",5,6,0),
    ("target_repeat_vs_target_only_target",6,4,1),("target_repeat_vs_target_only_source",6,4,0),
    ("target_repeat_vs_frozen_target",6,2,1),("target_repeat_vs_frozen_source",6,2,0),
    ("target_repeat_vs_heuristic_target",6,0,1),("target_repeat_vs_scratch_target",6,3,1),
    ("replay_vs_target_only_target",5,4,1),("replay_vs_target_only_source",5,4,0),
    ("replay_vs_frozen_target",5,2,1),("replay_vs_frozen_source",5,2,0),
    ("replay_vs_heuristic_target",5,0,1),("replay_vs_scratch_target",5,3,1),
    ("target_only_vs_scratch",4,3,1),("target_only_vs_frozen_target",4,2,1),
    ("target_only_retention",4,2,0),("target_only_vs_heuristic_target",4,0,1),
    ("source_learning",2,1,0),("zero_shot_transfer",2,1,1),
    ("source_frozen_vs_heuristic_source",2,0,0),("source_frozen_vs_heuristic_target",2,0,1)];
fn comparisons(arms:&[Arm])->Result<Value,String>{
    let mut map=serde_json::Map::new();
    for(name,a,b,test)in COMPARISONS{
        map.insert(name.into(),compare(&arms[a].evals[test],&arms[b].evals[test])?);
    }
    Ok(Value::Object(map))
}
fn evaluate_family(family:&Family)->Result<Value,String>{
    let arms=run_arms(family)?;
    let mut panels=serde_json::Map::new();
    for((p,q),name)in family.heuristic_panels.iter().zip(&family.panels).zip(NAMES){
        // Only after every family's fit. Alternative legal actions are audited
        // for independent simulator representation parity; never fit them.
        panels.insert(name.into(),paired_panel_audit(p,q)?);
    }
    Ok(json!({"family":family.index,"seed":format!("{:#018x}",fixtures::FAMILY_SEEDS[family.index]),
             "model_seed":20261226+family.index,"panels":panels,"training":family.training,
             "arms":report_arms(&arms)?,"comparisons":comparisons(&arms)?}))
}
fn aggregate(families:&[Value])->Value{
    let mut arms=serde_json::Map::new();
    for a in ARMS{
        arms.insert(a.into(),json!({"source_test":mean_sum(families,&format!("/arms/{a}/source_test"),&MEANS,&COUNTS),
                                   "target_test":mean_sum(families,&format!("/arms/{a}/target_test"),&MEANS,&COUNTS)}));
    }
    let mut compare=serde_json::Map::new();
    for (c,..)in COMPARISONS{
        compare.insert(c.into(),mean_sum(families,&format!("/comparisons/{c}"),&["mean_paired_utility_delta"],&COMP_FIELDS));
    }
    json!({"method":"equal-family mean of each reported mean; summed counts","arms":arms,"comparisons":compare})
}
fn interpretation(aggregate:&Value,families:&[Value])->Value{
    let delta=|name:&str| aggregate["comparisons"][name]["mean_paired_utility_delta"].as_f64().expect("paired mean");
    let target=delta("replay_vs_target_repeat_target");
    let source=delta("replay_vs_target_repeat_source");
    let signs:Vec<Value>=families.iter().map(|f|json!({
        "family":f["family"],
        "target_delta":f["comparisons"]["replay_vs_target_repeat_target"]["mean_paired_utility_delta"],
        "source_delta":f["comparisons"]["replay_vs_target_repeat_source"]["mean_paired_utility_delta"]})).collect();
    json!({"aggregate_target_directional_advantage":target>EPS,
           "advantage_without_additional_source_deterioration":target>EPS&&source>= -EPS,
           "aggregate_target_delta":target,"aggregate_source_delta":source,
           "per_family_deltas":signs,"admission_or_activation":false,
           "criteria":"fixed before evaluation; directional advantage requires replay minus target-repeat target delta > EPS; source delta >= -EPS additionally required to avoid additional source deterioration"})
}
pub(crate) fn run()->Result<Value,String>{
    let(mut seen1,mut seen2)=(BTreeSet::new(),BTreeSet::new());
    let mut families=vec![];
    for index in 0..fixtures::FAMILY_SEEDS.len(){families.push(train_family(index,[&mut seen1,&mut seen2])?);}
    if seen1!=seen2||seen1.len()!=1632{return Err("missing paired cases".into())}
    let reports:Vec<_>=families.iter().map(evaluate_family).collect::<Result<_,_>>()?;
    let summary=aggregate(&reports);
    Ok(json!({"schema":"reflexcore.transfer-replay-compute-control.audit.v1","source":"fbf0894e501446ef4a9635080a7ce56482caf190",
              "preregistered_sha256":"cedba1bfc18446ceb781a8da683434d81dfba6ecb358da46755922bf18b51639",
              "scope":"frozen_synthetic_only_no_activation","unique_cases":seen1.len(),
              "model_parameters":160,"epochs":EPOCHS,"matched_target_budget":true,"replay_extra_source_presentations_per_family":EPOCHS*REPLAY_BATCH,
              "replay_extra_source_batches_per_family":EPOCHS,"target_repeat_extra_target_presentations_per_family":EPOCHS*REPLAY_BATCH,"target_repeat_extra_target_batches_per_family":EPOCHS,
              "same_v1_heuristic":true,"fit_scope":"verified selected legal training outcomes only",
              "all_fits_before_holdouts":true,"holdout_tuned":false,
              "interpretation":interpretation(&summary,&reports),"aggregation":summary,"families":reports}))
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn extra_compute_arms_have_matched_budget_and_provenance(){
        let f=train_family(0,[&mut BTreeSet::new(),&mut BTreeSet::new()]).unwrap();
        let replay=&f.training["target_replay"];
        let repeat=&f.training["target_repeat"];
        let base=&f.training["target_only"];
        assert_eq!(repeat["target_episodes_sha256"],base["episodes_sha256"]);
        assert_eq!(repeat["initial_weights_sha256"],replay["initial_weights_sha256"]);
        assert_eq!(repeat["target_base_presentations"],1792);
        assert_eq!(repeat["target_total_presentations"],2816);
        assert_eq!(repeat["target_total_minibatches"],192);
        assert_eq!(replay["target_minibatches"],128);
        assert_eq!(repeat["extra_target_repeat"]["presentations"],1024);
        assert_eq!(repeat["extra_target_repeat"]["minibatches"],64);
        assert_eq!(repeat["extra_target_repeat"]["target_unique_samples"],28);
        assert_eq!(repeat["extra_target_repeat"]["min_presentations_per_target_sample"],36);
        assert_eq!(repeat["extra_target_repeat"]["max_presentations_per_target_sample"],37);
        assert_eq!(replay["source_replay"]["presentations"],1024);
        assert_eq!(replay["source_replay"]["minibatches"],64);
        let source=fresh_cases(Panel::SourceTrain,0,Schema::V2Overflow);
        let target=fresh_cases(Panel::TargetAdapt,0,Schema::V2Overflow);
        let source=Batch::collect(Schema::V2Overflow,Panel::SourceTrain,&source).unwrap();
        let target=Batch::collect(Schema::V2Overflow,Panel::TargetAdapt,&target).unwrap();
        let ids=|b:&Batch| b.episodes.iter().filter(|e|matches!(e.witness,Witness::Verified(_))).map(|e|e.observation.id).collect::<Vec<_>>();
        let source_ids=ids(&source);let target_ids=ids(&target);
        for (r,own) in [(&replay["source_replay"], &source_ids),(&repeat["extra_target_repeat"], &target_ids)]{
            for (epoch,seq) in r["schedule_case_ids"].as_array().unwrap().iter().enumerate(){
                assert_eq!(seq,&json!((0..REPLAY_BATCH).map(|j|own[(epoch*REPLAY_BATCH+j)%own.len()]).collect::<Vec<_>>()));
            }
        }
        assert!(source_ids.iter().all(|i|!target_ids.contains(i)));
    }
    #[test]
    fn wrong_version_or_panel_target_repeat_refuses_before_fit(){
        let source=Batch::collect(Schema::V2Overflow,Panel::SourceTrain,&fresh_cases(Panel::SourceTrain,0,Schema::V2Overflow)).unwrap();
        let old=Batch::collect(Schema::V1Clipped,Panel::TargetAdapt,&fresh_cases(Panel::TargetAdapt,0,Schema::V1Clipped)).unwrap();
        let mut model=Policy::seeded(Schema::V2Overflow,20261226);let before=model.weights();
        assert!(model.fit_target_repeat(&source).is_err());
        assert!(model.fit_target_repeat(&old).is_err());
        assert_eq!(model.weights(),before);
    }
    #[test]
    fn frozen_repeat_and_parity_match(){
        let a=run().unwrap();let b=run().unwrap();
        assert_eq!(a,b);
        assert_eq!(a["unique_cases"],1632);
        assert_eq!(a["interpretation"]["admission_or_activation"],false);
        for f in a["families"].as_array().unwrap(){
            for name in NAMES {
                let p=&f["panels"][name];
                assert_eq!(p["counterfactual_legal_receipts_parity"],p["v1"]["legal_candidates"]);
                assert_eq!(p["counterfactual_legal_receipts_parity"],p["v2"]["legal_candidates"]);
            }
            assert_eq!(f["training"]["extra_compute_control"]["matched_sample_presentations_and_batch_shape"],true);
        }
    }
}
