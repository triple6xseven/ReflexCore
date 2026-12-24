// Study-only orchestration. Derived fixture source differs only in the two
// descriptor fields, frozen new seed/ID namespace, and schema ownership.
use super::{contract::{Candidate,Episode,Panel,Sample,Witness},model::Model,
            study_fixture::{self as fixtures,FixtureCase},versioned::Schema};
use crate::replanning::retain;
use serde_json::{json,Value};
use sha2::{Sha256,Digest};
use std::collections::{BTreeMap,BTreeSet};

const EPS:f64=1e-6;
const EPOCHS:usize=64;
const PANELS:[Panel;4]=[Panel::SourceTrain,Panel::SourceTest,Panel::TargetAdapt,Panel::TargetTest];
const SCHEMAS:[Schema;2]=[Schema::V1Clipped,Schema::V2Overflow];
const ARMS:[&str;5]=["heuristic","untrained","source_frozen","target_scratch","target_transfer"];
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
struct Trained{
    schema:Schema, panels:[Vec<FixtureCase>;4],models:[Policy;4],training:Value
}
impl Trained {
    fn new(schema:Schema,panels:[Vec<FixtureCase>;4],source:&Batch,target:&Batch,seed:u64)->Result<Self,String>{
        let fresh=Policy::seeded(schema,seed);
        let mut frozen=fresh.clone();
        let source_report=frozen.fit(source)?;
        let mut scratch=fresh.clone();
        let mut transfer=frozen.clone();
        let scratch_report=scratch.fit(target)?;
        let transfer_report=transfer.fit(target)?;
        Ok(Self{schema,panels,models:[fresh,frozen,scratch,transfer],
            training:json!({"source":source_report,"target_scratch":scratch_report,"target_transfer":transfer_report})})
    }
}
struct Family{index:usize,versions:[Trained;2]}
fn train_family(index:usize,seen:[&mut BTreeSet<u64>;2])->Result<Family,String>{
    let [seen1,seen2]=seen;
    let [p1,p2]=SCHEMAS.map(|schema|PANELS.map(|p|fresh_cases(p,index,schema)));
    for (i,(a,b)) in p1.iter().zip(&p2).enumerate(){
        if a.len()!=b.len()||a.len()!=[256,128,32,128][i]{return Err("panel size".into())}
        let mut keys1=BTreeSet::new();
        let mut keys2=BTreeSet::new();
        for(x,y)in a.iter().zip(b){
            preaction_match(x,y)?;
            if !seen1.insert(x.observation().id)||!seen2.insert(y.observation().id){return Err("duplicate case id".into())}
            // Order-independent entire-observation equality cannot disguise a duplicate.
            for(c,keys)in [(x,&mut keys1),(y,&mut keys2)]{
                let mut features:Vec<_>=c.observation().candidates.iter().map(|p|key(p.features)).collect();
                features.sort_unstable(); keys.insert(features);
            }
        }
        // Single feature equivalence is measured, not prohibited. This just
        // witnesses current dimensions and identity, not all possible distributions.
    }
    let source1=Batch::collect(Schema::V1Clipped,Panel::SourceTrain,&p1[0])?;
    let target1=Batch::collect(Schema::V1Clipped,Panel::TargetAdapt,&p1[2])?;
    let source2=Batch::collect(Schema::V2Overflow,Panel::SourceTrain,&p2[0])?;
    let target2=Batch::collect(Schema::V2Overflow,Panel::TargetAdapt,&p2[2])?;
    training_match(&source1,&source2)?;
    training_match(&target1,&target2)?;
    let seed=20261224+index as u64;
    let v1=Trained::new(Schema::V1Clipped,p1,&source1,&target1,seed)?;
    let v2=Trained::new(Schema::V2Overflow,p2,&source2,&target2,seed)?;
    Ok(Family{index,versions:[v1,v2]})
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
fn run_arms(version:&Trained,heuristic_owner:&Trained)->Result<Vec<Arm>,String>{
    let mut arms=vec![];
    for model in std::iter::once(None).chain(version.models.iter().map(Some)){
        arms.push(Arm{weights:model.map(Policy::weights),evals:[
            evaluate(model,&version.panels[1],&heuristic_owner.panels[1])?,
            evaluate(model,&version.panels[3],&heuristic_owner.panels[3])?]});
    }
    Ok(arms)
}
fn report_arms(arms:&[Arm])->Result<Value,String>{
    let mut map=serde_json::Map::new();
    for(name,arm)in ARMS.into_iter().zip(arms){
        map.insert(name.into(),json!({"weights_sha256":arm.weights,
            "source_test":summary(&arm.evals[0])?,
            "target_test":summary(&arm.evals[1])?}));
    }
    Ok(Value::Object(map))
}
const COMPARISONS:[(&str,usize,usize,usize);9]=[
    ("target_transfer_vs_scratch",4,3,1),("target_transfer_vs_frozen",4,2,1),
    ("source_retention",4,2,0),("source_learning",2,1,0),
    ("zero_shot_transfer",2,1,1),("heuristic_vs_untrained_source",0,1,0),
    ("heuristic_vs_untrained_target",0,1,1),("transfer_vs_heuristic_target",4,0,1),
    ("source_frozen_vs_heuristic_source",2,0,0)];
fn within_comparisons(arms:&[Arm])->Result<Value,String>{
    let mut map=serde_json::Map::new();
    for(name,a,b,test)in COMPARISONS{
        map.insert(name.into(),compare(&arms[a].evals[test],&arms[b].evals[test])?);
    }
    Ok(Value::Object(map))
}
fn cross_comparisons(v1:&[Arm],v2:&[Arm])->Result<Value,String>{
    let mut map=serde_json::Map::new();
    for(i,name)in ARMS.iter().enumerate(){
        map.insert((*name).into(),json!({"source_test":compare(&v2[i].evals[0],&v1[i].evals[0])?,
            "target_test":compare(&v2[i].evals[1],&v1[i].evals[1])?}));
    }
    Ok(Value::Object(map))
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
fn evaluate_family(family:&Family)->Result<Value,String>{
    let [v1,v2]=&family.versions;
    let a=run_arms(v1,v1)?;let b=run_arms(v2,v1)?;
    let mut panels=serde_json::Map::new();
    for((p,q),name)in v1.panels.iter().zip(&v2.panels).zip(NAMES){
        panels.insert(name.into(),paired_panel_audit(p,q)?);
    }
    for i in [0,1]{
        let check=compare(&b[0].evals[i],&a[0].evals[i])?;
        if check["same_action_all"]!=check["total"]||check["mean_paired_utility_delta"]!=json!(0.0){
            return Err("heuristic confound".into())
        }
    }
    Ok(json!({"family":family.index,"seed":format!("{:#018x}",fixtures::FAMILY_SEEDS[family.index]),
             "model_seed":20261224+family.index,"panels":panels,
             "v1":{"schema":v1.schema,"training":v1.training,"arms":report_arms(&a)?,"comparisons":within_comparisons(&a)?},
             "v2":{"schema":v2.schema,"training":v2.training,"arms":report_arms(&b)?,"comparisons":within_comparisons(&b)?},
             "v2_vs_v1":cross_comparisons(&a,&b)?}))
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
fn aggregate(families:&[Value])->Value{
    let mut versions=serde_json::Map::new();
    for name in ["v1","v2"]{
        let mut arm=serde_json::Map::new();
        for a in ARMS{
            arm.insert(a.into(),json!({"source_test":mean_sum(families,&format!("/{name}/arms/{a}/source_test"),&MEANS,&COUNTS),
                                       "target_test":mean_sum(families,&format!("/{name}/arms/{a}/target_test"),&MEANS,&COUNTS)}));
        }
        let mut compare=serde_json::Map::new();
        for (c,..)in COMPARISONS{
            compare.insert(c.into(),mean_sum(families,&format!("/{name}/comparisons/{c}"),&["mean_paired_utility_delta"],&COMP_FIELDS));
        }
        versions.insert(name.into(),json!({"arms":arm,"comparisons":compare}));
    }
    let mut cross=serde_json::Map::new();
    for a in ARMS{
        cross.insert(a.into(),json!({"source_test":mean_sum(families,&format!("/v2_vs_v1/{a}/source_test"),&["mean_paired_utility_delta"],&COMP_FIELDS),
                                    "target_test":mean_sum(families,&format!("/v2_vs_v1/{a}/target_test"),&["mean_paired_utility_delta"],&COMP_FIELDS)}));
    }
    json!({"method":"equal-family mean of each reported mean; summed counts",
           "v1":versions.remove("v1"),"v2":versions.remove("v2"),"v2_vs_v1":cross})
}
pub(crate) fn run()->Result<Value,String>{
    let(mut seen1,mut seen2)=(BTreeSet::new(),BTreeSet::new());
    // Complete every fit before any holdout is evaluated.
    let mut families=vec![];
    for index in 0..fixtures::FAMILY_SEEDS.len(){
        families.push(train_family(index,[&mut seen1,&mut seen2])?);
    }
    if seen1!=seen2||seen1.len()!=1632{return Err("missing paired cases".into())}
    let reports:Vec<_>=families.iter().map(evaluate_family).collect::<Result<_,_>>()?;
    Ok(json!({"schema":"reflexcore.transfer-feature-study.audit.v2","source":"fbf0894e501446ef4a9635080a7ce56482caf190",
              "preregistered_sha256":"96283bbdbf879502cf6d8eb488cb50a3cbb9c5d5356ec692266ee7486b1a12a3",
              "scope":"frozen_synthetic_only_no_activation","unique_cases":seen1.len(),
              "model_parameters":160,"epochs":EPOCHS,"matched_target_budget":true,
              "same_v1_heuristic":true,"fit_scope":"verified selected legal training outcomes only",
              "all_fits_before_holdouts":true,"holdout_tuned":false,
              "aggregation":aggregate(&reports),"families":reports}))
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn feature_schema_mismatch_refused_without_weight_change(){
        let v1=fresh_cases(Panel::TargetAdapt,0,Schema::V1Clipped);
        let v2=fresh_cases(Panel::TargetAdapt,0,Schema::V2Overflow);
        let b1=Batch::collect(Schema::V1Clipped,Panel::TargetAdapt,&v1).unwrap();
        let b2=Batch::collect(Schema::V2Overflow,Panel::TargetAdapt,&v2).unwrap();
        let mut m1=Policy::seeded(Schema::V1Clipped,20261224);
        let mut m2=Policy::seeded(Schema::V2Overflow,20261224);
        let w=m1.weights();let w2=m2.weights();
        assert_eq!(w,w2);
        assert!(m1.fit(&b2).is_err()&&m2.fit(&b1).is_err());
        assert_eq!(m1.weights(),w);assert_eq!(m2.weights(),w2);
        assert!(m1.choose(&v2[0]).is_err()&&m2.choose(&v1[0]).is_err());
        assert!(Batch::collect(Schema::V1Clipped,Panel::TargetAdapt,&v2).is_err());
        assert!(Batch::collect(Schema::V2Overflow,Panel::TargetTest,&v2).is_err());
        assert!(m1.choose(&v1[0]).is_ok()&&m2.choose(&v2[0]).is_ok());
    }
    #[test]
    fn study_is_frozen_and_same_dynamics(){
        let a=run().unwrap();let b=run().unwrap();
        assert_eq!(a,b);
        assert_eq!(a["unique_cases"],1632);
        for f in a["families"].as_array().unwrap() {
            for panel in NAMES {
                let p=&f["panels"][panel];
                assert_eq!(p["counterfactual_legal_receipts_parity"],p["v1"]["legal_candidates"]);
                assert_eq!(p["counterfactual_legal_receipts_parity"],p["v2"]["legal_candidates"]);
                assert_eq!(p["v1"]["verified_cases"],p["v2"]["verified_cases"]);
            }
            for p in ["source","target_scratch","target_transfer"]{
                for k in ["total","verified","unknown","interrupted","samples","epochs","sample_presentations"]{
                    assert_eq!(f["v1"]["training"][p][k],f["v2"]["training"][p][k])
                }
            }
            for v in ["v1","v2"] {
                assert_eq!(f[v]["training"]["target_scratch"]["episodes_sha256"],f[v]["training"]["target_transfer"]["episodes_sha256"]);
                assert_eq!(f[v]["training"]["target_transfer"]["initial_weights_sha256"],f[v]["training"]["source"]["final_weights_sha256"]);
            }
        }
    }
}
