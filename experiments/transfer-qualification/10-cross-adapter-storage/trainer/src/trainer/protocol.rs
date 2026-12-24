// Storage-repair-v3 typed study boundary. No holdout outcome or previous
// checkpoint can be deserialized. Independent verifier is outside this CLI.
use super::{contract::{Candidate,Episode,Observation,Outcome,Panel,Sample,Witness},model::Model};
use crate::replanning::retain;
use serde::Deserialize;
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use std::collections::BTreeSet;

const SCHEMA:&str="storage-repair-v3";
const EPOCHS:usize=64;
const SOURCE_COUNT:usize=128;
const ADAPT_COUNT:usize=32;
const TEST_COUNT:usize=64;
const FAMILY_COUNT:usize=2;
const CANDIDATE_COUNT:usize=6;

#[derive(Clone,Copy,Debug,Deserialize)]
enum WirePanel{SourceTrain,SourceTest,TargetAdapt,TargetTest}
impl From<WirePanel> for Panel{
    fn from(p:WirePanel)->Self{
        match p{WirePanel::SourceTrain=>Panel::SourceTrain,WirePanel::SourceTest=>Panel::SourceTest,
            WirePanel::TargetAdapt=>Panel::TargetAdapt,WirePanel::TargetTest=>Panel::TargetTest}
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireCandidate{id:u8,legal:bool,features:[f32;8]}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireObservation{id:u64,panel:WirePanel,candidates:Vec<WireCandidate>}
impl WireObservation{
    fn checked(self,expected:Panel,seen:&mut BTreeSet<u64>)->Result<Observation,String>{
        let panel=self.panel.into();
        if panel!=expected{return Err("Observation entered the wrong panel".into())}
        if !seen.insert(self.id){return Err("Case IDs must be disjoint across all families and panels".into())}
        let obs=Observation{id:self.id,panel,candidates:self.candidates.into_iter()
            .map(|c|Candidate{id:c.id,legal:c.legal,features:c.features}).collect()};
        obs.validate()?;
        // Specific frozen study: six numbered fixture-only legal operations.
        let ids:BTreeSet<_>=obs.candidates.iter().map(|c|c.id).collect();
        if obs.candidates.len()!=CANDIDATE_COUNT||
           !obs.candidates.iter().all(|c|c.legal)||
           !ids.iter().copied().eq(0..CANDIDATE_COUNT as u8){
            return Err("The fixed storage-repair-v3 panel requires legal candidate IDs 0..5".into())
        }
        // v3 known single-decision constants. No future measurements supplied.
        if obs.candidates.iter().any(|c|c.features[1]!=0.0||c.features[2]!=0.0){
            return Err("Prior-progress and stall must be zero in this single-decision study".into())
        }
        Ok(obs)
    }
}
#[derive(Deserialize)]
#[serde(tag="status",deny_unknown_fields)]
enum WireWitness{
    Verified{metrics:[f32;4]},
    Unknown{},
    Interrupted{},
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireEpisode{observation:WireObservation,chosen_id:u8,witness:WireWitness}
impl WireEpisode{
    fn checked(self,expected:Panel,ordinal:usize,seen:&mut BTreeSet<u64>)->Result<Episode,String>{
        if !expected.is_training(){return Err("Test outcome cannot enter training".into())}
        let observation=self.observation.checked(expected,seen)?;
        let mut legal:Vec<u8>=observation.candidates.iter().filter(|c|c.legal).map(|c|c.id).collect();
        legal.sort_unstable();
        if self.chosen_id!=legal[ordinal%legal.len()]{return Err("Training choice does not match fixed cyclic legal-ID order".into())}
        let witness=match self.witness{
            WireWitness::Verified{metrics}=>Witness::Verified(Outcome{metrics}),
            WireWitness::Unknown{}=>Witness::Unknown,
            WireWitness::Interrupted{}=>Witness::Interrupted,
        };
        let ep=Episode{observation,chosen_id:self.chosen_id,witness};
        // Validates chosen membership/legality, finite labels, stopped flag,
        // and training-only provenance even for Unknown/Interrupted.
        ep.training_sample()?;
        Ok(ep)
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireFamily{
    family:usize,source_train:Vec<WireEpisode>,target_adapt:Vec<WireEpisode>,
    source_test:Vec<WireObservation>,target_test:Vec<WireObservation>
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireInput{schema:String,families:Vec<WireFamily>}

struct TrainingBatch{
    panel:Panel,episodes:Vec<Episode>,samples:Vec<Sample>,
    verified:usize,unknown:usize,interrupted:usize
}
impl TrainingBatch{
    fn checked(wire:Vec<WireEpisode>,panel:Panel,count:usize,seen:&mut BTreeSet<u64>)->Result<Self,String>{
        if !panel.is_training()||wire.len()!=count{return Err("Invalid frozen training panel count or provenance".into())}
        let mut batch=Self{panel,episodes:Vec::with_capacity(count),samples:vec![],verified:0,unknown:0,interrupted:0};
        for(ordinal,w)in wire.into_iter().enumerate(){
            let ep=w.checked(panel,ordinal,seen)?;
            match ep.witness{
                Witness::Verified(_)=>batch.verified+=1,
                Witness::Unknown=>batch.unknown+=1,
                Witness::Interrupted=>batch.interrupted+=1,
            }
            if let Some(sample)=ep.training_sample()?{batch.samples.push(sample)}
            batch.episodes.push(ep);
        }
        if batch.verified!=batch.samples.len(){return Err("Training sample count and witnesses disagree".into())}
        Ok(batch)
    }
}
fn test_panel(wire:Vec<WireObservation>,panel:Panel,seen:&mut BTreeSet<u64>)->Result<Vec<Observation>,String>{
    if panel.is_training()||wire.len()!=TEST_COUNT{return Err("Invalid frozen holdout count or provenance".into())}
    wire.into_iter().map(|w|w.checked(panel,seen)).collect()
}
struct Family{family:usize,source:TrainingBatch,target:TrainingBatch,source_test:Vec<Observation>,target_test:Vec<Observation>}
fn validate(input:WireInput)->Result<Vec<Family>,String>{
    if input.schema!=SCHEMA{return Err("Unsupported feature schema; expected storage-repair-v3, fresh weights only".into())}
    if input.families.len()!=FAMILY_COUNT{return Err("Expected exactly two frozen families".into())}
    let mut seen=BTreeSet::new();
    let mut families_seen=BTreeSet::new();
    let mut families=vec![];
    for f in input.families{
        if f.family>=FAMILY_COUNT||!families_seen.insert(f.family){return Err("Family IDs must be exactly 0 and 1".into())}
        families.push(Family{
            family:f.family,
            source:TrainingBatch::checked(f.source_train,Panel::SourceTrain,SOURCE_COUNT,&mut seen)?,
            target:TrainingBatch::checked(f.target_adapt,Panel::TargetAdapt,ADAPT_COUNT,&mut seen)?,
            source_test:test_panel(f.source_test,Panel::SourceTest,&mut seen)?,
            target_test:test_panel(f.target_test,Panel::TargetTest,&mut seen)?
        })
    }
    families.sort_by_key(|f| f.family);
    if seen.len()!=(SOURCE_COUNT+ADAPT_COUNT+TEST_COUNT*2)*FAMILY_COUNT{return Err("Incomplete case identity accounting".into())}
    Ok(families)
}
fn hash_ids(ids:impl IntoIterator<Item=u64>)->String{
    let mut h=Sha256::new();
    for id in ids{h.update(id.to_le_bytes());}
    format!("{:x}",h.finalize())
}
fn hash_episodes(episodes:&[Episode])->String{
    // Same exact canonical numeric byte witness as P0 evaluator.
    let mut h=Sha256::new();
    for ep in episodes{
        let o=&ep.observation;
        let panel=match o.panel{Panel::SourceTrain=>0,Panel::SourceTest=>1,Panel::TargetAdapt=>2,Panel::TargetTest=>3};
        h.update([panel]);h.update(o.id.to_le_bytes());h.update([o.candidates.len() as u8]);
        for c in &o.candidates{
            h.update([c.id,u8::from(c.legal)]);
            for v in c.features{h.update(v.to_le_bytes());}
        }
        h.update([ep.chosen_id]);
        match ep.witness{
            Witness::Verified(v)=>{h.update([0]);for m in v.metrics{h.update(m.to_le_bytes());}},
            Witness::Unknown=>h.update([1]),Witness::Interrupted=>h.update([2]),
        }
    }
    format!("{:x}",h.finalize())
}
fn hash_weights(model:&Model)->String{format!("{:x}",Sha256::digest(model.weight_bytes()))}
fn fit(model:&mut Model,b:&TrainingBatch)->Result<Value,String>{
    if !b.panel.is_training(){return Err("Cannot fit on a heldout panel".into())}
    let initial=hash_weights(model);
    let epochs=if b.samples.is_empty(){0}else{EPOCHS};
    if epochs!=0{model.fit(&b.samples,epochs)?;}
    let final_hash=hash_weights(model);
    Ok(json!({
        "schema":SCHEMA,"panel":b.panel,"total":b.episodes.len(),"verified":b.verified,
        "unknown":b.unknown,"interrupted":b.interrupted,"samples":b.samples.len(),
        "requested_epochs":EPOCHS,"epochs":epochs,"sample_presentations":epochs*b.samples.len(),
        "case_ids_sha256":hash_ids(b.episodes.iter().map(|e|e.observation.id)),
        "verified_case_ids_sha256":hash_ids(b.episodes.iter().filter(|e|matches!(e.witness,Witness::Verified(_))).map(|e|e.observation.id)),
        "episodes_sha256":hash_episodes(&b.episodes),
        "initial_weights_sha256":initial,"final_weights_sha256":final_hash,
        "weights_changed":initial!=final_hash
    }))
}
struct TrainedFamily{family:Family,training:Value,models:[Model;4]}
fn train(family:Family)->Result<TrainedFamily,String>{
    // Fresh seed only; no external weight or checkpoint input.
    let fresh=Model::seeded(20261224+family.family as u64);
    let mut frozen=fresh.clone();
    let source_training=fit(&mut frozen,&family.source)?;
    let mut scratch=fresh.clone();
    let mut transfer=frozen.clone();
    let scratch_training=fit(&mut scratch,&family.target)?;
    let transfer_training=fit(&mut transfer,&family.target)?;
    if scratch_training["episodes_sha256"]!=transfer_training["episodes_sha256"]||
       scratch_training["samples"]!=transfer_training["samples"]||
       scratch_training["sample_presentations"]!=transfer_training["sample_presentations"]||
       transfer_training["initial_weights_sha256"]!=source_training["final_weights_sha256"]||
       scratch_training["initial_weights_sha256"]!=json!(hash_weights(&fresh)){
        return Err("Unmatched target adaptation evidence".into())
    }
    Ok(TrainedFamily{training:json!({"model_seed":20261224+family.family as u64,
        "untrained_weights_sha256":hash_weights(&fresh),"source":source_training,
        "target_scratch":scratch_training,"target_transfer":transfer_training}),
        family,models:[fresh,frozen,scratch,transfer]})
}
fn utility(m:[f32;4])->f64{
    let [p,t,r,s]=m.map(f64::from);p-(t+r)/4.-s
}
fn heuristic(c:&Candidate)->f64{
    let [_,_,_,fresh,effort,demand,coverage,uncertainty]=c.features.map(f64::from);
    coverage+fresh-effort-demand-uncertainty
}
fn choose(obs:&Observation,score:impl Fn(&Candidate)->Result<f64,String>)->Result<u8,String>{
    obs.validate()?;
    let mut best:Option<(u8,f64)>=None;
    for c in obs.candidates.iter().filter(|c|c.legal){
        let s=score(c)?;
        if !s.is_finite(){return Err("Nonfinite candidate score".into())}
        best=retain(best,Some((c.id,s)),|p,n|n.1>p.1||(n.1==p.1&&n.0<p.0)).0;
    }
    best.map(|p|p.0).ok_or("No legal candidate".into())
}
fn decide(model:Option<&Model>,observations:&[Observation])->Result<Vec<Value>,String>{
    observations.iter().map(|o|{
        if o.panel.is_training(){return Err("Cannot emit holdout decisions for training panel".into())}
        let chosen_id=match model{
            Some(m)=>choose(o,|c|{
                let p=m.predict(c.features);
                if !p.iter().all(|x|(0.0..=1.0).contains(x)){return Err("Invalid model prediction".into())}
                Ok(utility(p))
            })?,
            None=>choose(o,|c|Ok(heuristic(c)))?
        };
        Ok(json!({"id":o.id,"chosen_id":chosen_id}))
    }).collect()
}
fn output(trained:&TrainedFamily)->Result<Value,String>{
    let mut arms=serde_json::Map::new();
    let models=std::iter::once(None).chain(trained.models.iter().map(Some));
    for(name,model) in ["heuristic","untrained","source_frozen","target_scratch","target_transfer"].into_iter().zip(models){
        arms.insert(name.into(),json!({
            "source_test":decide(model,&trained.family.source_test)?,
            "target_test":decide(model,&trained.family.target_test)?
        }));
    }
    Ok(json!({"family":trained.family.family,"training":trained.training,"arms":arms}))
}
pub(crate) fn run(input:&[u8])->Result<Value,String>{
    let wire:WireInput=serde_json::from_slice(input).map_err(|e|format!("Invalid strict input schema: {e}"))?;
    let families=validate(wire)?;
    // Every fit completes before test decisions are generated. The input
    // includes no test outcomes and no callback, external verifier or fitter IO.
    let trained=families.into_iter().map(train).collect::<Result<Vec<_>,_>>()?;
    let families=trained.iter().map(output).collect::<Result<Vec<_>,_>>()?;
    Ok(json!({"schema":SCHEMA,"families":families}))
}
#[cfg(test)]
mod tests{
    use super::*;
    fn observation(id:u64,panel:&str)->Value{
        // Ordered backwards to prove lower-ID tie depends on ID, not array order.
        json!({"id":id,"panel":panel,"candidates":(0..6u8).rev().map(|id|json!({
            "id":id,"legal":true,"features":[0.5,0.,0.,0.75,0.2+f32::from(id)*0.1,0.3,0.5,0.25]})).collect::<Vec<_>>()})
    }
    fn family(f:usize)->Value{
        let base=f as u64*100_000+1000;
        let train=|panel:&str,offset:u64,count:usize| (0..count).map(|i|{
            let witness=match i%19{
                4=>json!({"status":"Unknown"}),11=>json!({"status":"Interrupted"}),
                _=>json!({"status":"Verified","metrics":[0.5,0.25,0.2,1.0]})
            };
            json!({"observation":observation(base+offset+i as u64,panel),"chosen_id":i%6,"witness":witness})
        }).collect::<Vec<_>>();
        let holdout=|panel:&str,offset:u64| (0..64).map(|i|observation(base+offset+i,panel)).collect::<Vec<_>>();
        json!({"family":f,"source_train":train("SourceTrain",0,128),"target_adapt":train("TargetAdapt",1000,32),
               "source_test":holdout("SourceTest",2000),"target_test":holdout("TargetTest",3000)})
    }
    fn fixture()->Value{json!({"schema":SCHEMA,"families":[family(0),family(1)]})}
    fn checked(v:&Value)->Result<Value,String>{run(&serde_json::to_vec(v).unwrap())}
    #[test]
    fn deterministic_fits_and_frozen_choice_ids_only(){
        let input=fixture();
        let a=checked(&input).unwrap();
        assert_eq!(a,checked(&input).unwrap());
        assert_eq!(a["schema"],SCHEMA);
        for f in a["families"].as_array().unwrap(){
            let t=&f["training"];
            for key in ["verified","unknown","interrupted","samples","epochs","sample_presentations","verified_case_ids_sha256","episodes_sha256"]{
                assert_eq!(t["target_scratch"][key],t["target_transfer"][key]);
            }
            assert_eq!(t["source"]["final_weights_sha256"],t["target_transfer"]["initial_weights_sha256"]);
            assert_eq!(t["untrained_weights_sha256"],t["target_scratch"]["initial_weights_sha256"]);
            assert_eq!(t["source"]["samples"],114);
            assert_eq!(t["source"]["unknown"],7);
            assert_eq!(t["source"]["interrupted"],7);
            assert_eq!(t["target_scratch"]["samples"],28);
            for arm in f["arms"].as_object().unwrap().values(){
                for pane in ["source_test","target_test"]{
                    let choices=arm[pane].as_array().unwrap();
                    assert_eq!(choices.len(),64);
                    for c in choices{
                        assert_eq!(c.as_object().unwrap().len(),2);
                        assert!(c["chosen_id"].as_u64().unwrap()<6);
                    }
                }
            }
        }
    }
    #[test]
    fn strict_schema_refuses_labels_or_extra_fields_on_tests(){
        let mut v=fixture();v["families"][0]["source_test"][0]["witness"]=json!({"status":"Verified","metrics":[1.,0.,0.,0.]});
        assert!(checked(&v).is_err());
        let mut v=fixture();v["families"][1]["target_test"][0]["outcome"]=json!([1.,0.,0.,0.]);
        assert!(checked(&v).is_err());
        let mut v=fixture();v["families"][0]["target_adapt"][4]["witness"]["metrics"]=json!([1.,0.,0.,0.]);
        assert!(checked(&v).is_err());
        let mut v=fixture();v["families"][0]["target_adapt"][11]["witness"]["metrics"]=Value::Null;
        assert!(checked(&v).is_err());
        let mut v=fixture();v["schema"]=json!("v2");assert!(checked(&v).is_err());
        let mut v=fixture();v["weights"]=json!([0.0]);assert!(checked(&v).is_err());
    }
    #[test]
    fn rejects_wrong_membership_panels_labels_and_orders(){
        let mutations:Vec<(&str,Value)>=vec![
            ("/families/1/family",json!(0)),
            ("/families/1/source_test/0/id",json!(1000)),
            ("/families/0/source_train/0/observation/panel",json!("TargetTest")),
            ("/families/0/target_test/0/panel",json!("TargetAdapt")),
            ("/families/0/source_train/0/chosen_id",json!(1)),
            ("/families/0/source_train/0/witness/metrics/3",json!(0.5)),
            ("/families/0/source_train/0/witness/metrics/0",json!(1.1)),
            ("/families/0/source_train/0/observation/candidates/0/legal",json!(false)),
            ("/families/0/source_train/0/observation/candidates/0/id",json!(4)),
            ("/families/0/source_train/0/observation/candidates/0/features/4",json!(1.1)),
            ("/families/0/source_train/0/observation/candidates/0/features/1",json!(0.1)),
        ];
        for (path,value)in mutations{
            let mut v=fixture();*v.pointer_mut(path).unwrap()=value;
            assert!(checked(&v).is_err(),"{path}");
        }
        let mut v=fixture();v["families"][0]["source_train"].as_array_mut().unwrap().pop();
        assert!(checked(&v).is_err());
    }
    #[test]
    fn lower_id_even_when_reversed_and_illegal_is_not_scored(){
        let obs=Observation{id:1,panel:Panel::SourceTest,candidates:vec![
            Candidate{id:9,legal:true,features:[0.;8]},
            Candidate{id:4,legal:true,features:[0.;8]},
            Candidate{id:0,legal:false,features:[0.;8]}]};
        let selected=choose(&obs,|c|{assert!(c.legal);Ok(1.)}).unwrap();
        assert_eq!(selected,4);
        assert!(choose(&obs,|_|Ok(f64::NAN)).is_err());
    }
    #[test]
    fn all_unavailable_training_counts_no_fit_or_weight_change(){
        let mut v=fixture();
        for case in v["families"][0]["source_train"].as_array_mut().unwrap(){
            case["witness"]=json!({"status":"Unknown"});
        }
        let report=checked(&v).unwrap();
        let s=&report["families"][0]["training"]["source"];
        assert_eq!(s["verified"],0);assert_eq!(s["epochs"],0);
        assert_eq!(s["initial_weights_sha256"],s["final_weights_sha256"]);
        assert_eq!(s["weights_changed"],false);
    }
}
