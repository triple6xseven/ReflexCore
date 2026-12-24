// Read-only descriptive accounting over the exact frozen synthetic panels.
// No changed feature, policy, seed, training budget, or holdout contributes to a fit.
use super::{contract::{Panel,Witness}, fixtures, evaluation};
use serde_json::{json,Value};
use std::collections::{BTreeMap,BTreeSet};
use crate::descriptor;
const BASE:&str="fbf0894e501446ef4a9635080a7ce56482caf190";
const WITNESS_ID:u64=12884901891;
const EPS:f64=1e-6;
type Key=[u32;8];
fn key(x:[f32;8])->Key{x.map(|v|if v==0.{0}else{v.to_bits()})}
fn utility(x:[f32;4])->f64 {
    let [p,t,r,s]=x.map(f64::from);
    p-(t+r)/4.-s
}
fn audit(panel:Panel)->Value{
    let mut total_cases=0;
    let mut verified_cases=0;
    let mut legal_candidates=0;
    let mut duplicate_cases=0;
    let mut duplicate_verified_cases=0;
    let mut conflict_cases=0;
    let mut stop_conflict_cases=0;
    let mut saturation_effort=0;
    let mut saturation_resource=0;
    let mut saturation_both=0;
    let mut oracle_tie_penalty_cases=0;
    let mut penalty_total=0.;
    let mut conflicts=vec![];
    let mut penalty_cases=vec![];
    for case in fixtures::cases(panel){
        total_cases+=1;
        let obs=case.observation();
        let mut keys=BTreeSet::new();
        let mut groups:BTreeMap<Key,Vec<(u8,[f32;4])>>=BTreeMap::new();
        let mut duplicate=false;
        for c in obs.candidates.iter().filter(|c|c.legal){
            legal_candidates+=1;
            duplicate |= !keys.insert(key(c.features));
            saturation_effort+=usize::from(c.features[4]==1.);
            saturation_resource+=usize::from(c.features[5]==1.);
            saturation_both+=usize::from(c.features[4]==1.&&c.features[5]==1.);
            if let Witness::Verified(outcome)=case.execute(c.id).unwrap().witness {
                groups.entry(key(c.features)).or_default().push((c.id,outcome.metrics));
            }
        }
        duplicate_cases+=usize::from(duplicate);
        if groups.is_empty(){continue}
        verified_cases+=1;
        duplicate_verified_cases+=usize::from(duplicate);
        // Legal candidates sharing identical features have identical model outputs.
        // On equal predicted scores the P0 selector always retains lowest ID.
        let mut best=f64::NEG_INFINITY;
        let mut reachable_best=f64::NEG_INFINITY;
        let mut conflict=false;
        let mut stop_conflict=false;
        for (k, mut v) in groups {
            v.sort_unstable_by_key(|x|x.0);
            let low=v[0];
            reachable_best=reachable_best.max(utility(low.1));
            for other in v{
                best=best.max(utility(other.1));
                if other.1!=low.1 {
                    conflict=true;
                    stop_conflict|=other.1[3]!=low.1[3];
                    conflicts.push(json!({"case_id":obs.id,"features":k.map(f32::from_bits),"low_id":low.0,"low_metrics":low.1,
                                           "other_id":other.0,"other_metrics":other.1}));
                }
            }
        }
        conflict_cases+=usize::from(conflict);
        stop_conflict_cases+=usize::from(stop_conflict);
        let regret=best-reachable_best;
        if regret>EPS {
            oracle_tie_penalty_cases+=1;
            penalty_total+=regret;
            penalty_cases.push(json!({"case_id":obs.id,"best":best,"best_low_id_representative":reachable_best,"regret_floor":regret}));
        }
    }
    json!({"panel":panel,"cases":total_cases,"verified_cases":verified_cases,"legal_candidates":legal_candidates,
           "identical_feature_cases":duplicate_cases,"identical_feature_verified_cases":duplicate_verified_cases,
           "equal_feature_different_outcome_cases":conflict_cases,"equal_feature_different_stopped_cases":stop_conflict_cases,
           "effort_saturated":saturation_effort,"resource_saturated":saturation_resource,"both_saturated":saturation_both,
           "oracle_tie_penalty_cases":oracle_tie_penalty_cases,"regret_floor_total":penalty_total,
           "conflicts":conflicts,"penalty_witnesses":penalty_cases})
}
fn witness()->Value {
    let case = fixtures::cases(Panel::TargetAdapt).into_iter().find(|x|x.observation().id==WITNESS_ID).unwrap();
    let mut details=vec![];
    for c in case.observation().candidates.iter().filter(|x|x.legal) {
        let Witness::Verified(o)=case.execute(c.id).unwrap().witness else{panic!("unavailable witness")};
        details.push(json!({"id":c.id,"features":c.features,"metrics":o.metrics,"utility":utility(o.metrics)}));
    }
    details.sort_by_key(|x|x["id"].as_u64().unwrap());
    // Raw values verified independently by the original fixture's pre-action
    // demand formula (17 items, setup 1, reconnect 1, per-item costs 3 and 2).
    // Audit-only proposed encoding; never enters a fitting set.
    let budget=48u32;
    let raw0=17*(3+1)+1+1;
    let raw1=17*(2+1)+1+1;
    json!({"id":WITNESS_ID,"legal":details,
           "raw_demand_witness":{"demand_units_id0":raw0,"demand_units_id1":raw1,"budget_units":budget,"note":"source inspection: fixture pre-action estimate = remaining*(stage_cost+1)+estimated_setup; simulation raw demand is not supplied to any P0 fit"},
           "p0":{"id0":raw0.min(budget) as f32/budget as f32, "id1":raw1.min(budget) as f32/budget as f32},
           "audit_descriptor":{"schema":descriptor::SCHEMA,"id0":descriptor::encode(Some(raw0),Some(budget)),"id1":descriptor::encode(Some(raw1),Some(budget)),"used_for_fit":false}})
}
pub(crate) fn report()->Value{
    json!({"schema":"reflexcore.transfer-feature-aliasing-audit.v1","p0_head":BASE,
           "scope":"frozen_synthetic_observation_audit_only","fit_performed":false,
           "note":"No counterfactual outcome admitted to training; all legal alternatives enumerated only in owned frozen simulation to diagnose representation ceilings. No live or hidden real-world state.",
           "panels":([Panel::SourceTrain,Panel::SourceTest,Panel::TargetAdapt,Panel::TargetTest].map(audit)),
           "minimal_witness":witness()})
}
pub(crate) fn verify_p0()->Value{evaluation::run().unwrap()}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frozen_minimal_witness_forces_lower_id_tie() {
        let w=witness();let legal=w["legal"].as_array().unwrap();
        assert_eq!(legal.len(),3);
        assert_eq!(legal[0]["id"],0); assert_eq!(legal[1]["id"],1);
        assert_eq!(legal[0]["features"],legal[1]["features"]);
        assert_ne!(legal[0]["metrics"],legal[1]["metrics"]);
        let a=legal[0]["utility"].as_f64().unwrap();
        let b=legal[1]["utility"].as_f64().unwrap();
        let c=legal[2]["utility"].as_f64().unwrap();
        assert!(b>a && b>c);
        assert!((b-a.max(c)-0.28370095789432526).abs()<EPS);
        assert_eq!(w["p0"]["id0"],w["p0"]["id1"]);
        assert_ne!(w["audit_descriptor"]["id0"],w["audit_descriptor"]["id1"]);
    }
    #[test]
    fn frozen_panel_collision_counts() {
        for (panel,n,duplicates,conflicts,penalty,legal) in [
            (Panel::SourceTrain,229,4,2,0,787),
            (Panel::SourceTest,114,5,4,0,400),
            (Panel::TargetAdapt,28,1,1,1,95),
            (Panel::TargetTest,114,4,2,0,383),
        ] {
            let p=audit(panel);
            for (field,expected) in [("verified_cases",n),("identical_feature_cases",duplicates),
                ("equal_feature_different_outcome_cases",conflicts),("oracle_tie_penalty_cases",penalty),("legal_candidates",legal)] {
                assert_eq!(p[field],expected,"{panel:?}/{field}");
            }
        }
    }
}
