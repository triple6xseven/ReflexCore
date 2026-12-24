//! Separate fixed-budget journal transfer study. No change to historical
//! Source/Target panels; genuine independent readback with synthetic timing.
use super::*;
use crate::skill_transfer::contract::Intent;
use std::collections::BTreeMap;

const JOURNAL_TRAIN: u16 = 16;
const JOURNAL_HELDOUT_START: u16 = 16;
const JOURNAL_HELDOUT_END: u16 = 48;

#[derive(Debug, Serialize)]
struct Cost {
    decisions: usize,
    charged_read_intents: usize,
    waits: usize,
    simulated_ms: u64,
}
fn cost(a: &Arm) -> TransferResult<Cost> {
    let traces = a.checked_traces()?;
    Ok(Cost {
        decisions: a.totals.decisions,
        charged_read_intents: traces
            .iter()
            .flat_map(|t| t.iter())
            .filter(|d| matches!(d.intent, Intent::Reobserve | Intent::AlternateCheck))
            .count(),
        waits: traces
            .iter()
            .flat_map(|t| t.iter())
            .filter(|d| d.intent == Intent::Wait)
            .count(),
        simulated_ms: traces
            .iter()
            .filter_map(|t| t.last())
            .map(|d| u64::from(d.next.pending_ms))
            .sum(),
    })
}
fn panel(
    domain: Domain,
    ordinals: &[u16],
    prior: &BTreeSet<String>,
    policies: &[&dyn Policy],
) -> TransferResult<(String, Vec<Arm>)> {
    let configs: BTreeSet<_> = ordinals
        .iter()
        .map(|&i| fixture_config_id(domain, Split::Holdout, i))
        .collect();
    if configs.len() != ordinals.len() || !configs.is_disjoint(prior) {
        return Err("journal study evaluation configuration collision".into());
    }
    let manifest = canonical_digest(
        "reflexcore.transfer.journal-panel.v1",
        &ordinals
            .iter()
            .map(|&i| {
                (
                    i,
                    fixture_case_id(domain, Split::Holdout, i),
                    fixture_config_id(domain, Split::Holdout, i),
                )
            })
            .collect::<Vec<_>>(),
    )?;
    let arms: Vec<Arm> = policies
        .iter()
        .map(|p| {
            let corpus = CorpusV1::new(
                ordinals
                    .iter()
                    .map(|&case| run_episode(domain, Split::Holdout, case, *p))
                    .collect::<TransferResult<_>>()?,
            )?;
            Arm::from_ordinals(&corpus, domain, Split::Holdout, &p.revision(), ordinals)
        })
        .collect::<TransferResult<_>>()?;
    for i in 0..ordinals.len() {
        let mut outcome = None;
        for arm in &arms {
            let c = &arm.cases[i];
            if c.autonomous_resolution()
                && outcome
                    .replace(c.outcome)
                    .is_some_and(|old| old != c.outcome)
            {
                return Err("conflicting independently resolved journal panel outcomes".into());
            }
        }
    }
    Ok((manifest, arms))
}
#[derive(Debug, Serialize)]
struct Retention {
    ordinals: Vec<u16>,
    manifest_sha256: String,
    parent: Arm,
    adapted: Arm,
    adapted_vs_parent: Paired,
}
fn retention(domain: Domain, p: &dyn Policy, a: &dyn Policy) -> TransferResult<Retention> {
    // No earlier holdout result is reused; these are unseen configurations
    // of familiar families, not new families or statistical independence.
    let ordinals: Vec<_> = (144..160).filter(|i| i % 8 != 5).collect();
    let prior: BTreeSet<_> = (0..144)
        .map(|i| fixture_config_id(domain, Split::Holdout, i))
        .chain((0..48).map(|i| fixture_config_id(domain, Split::Train, i)))
        .collect();
    let (manifest_sha256, arms) = panel(domain, &ordinals, &prior, &[p, a])?;
    let [parent, adapted]: [Arm; 2] = arms
        .try_into()
        .map_err(|_| "missing journal retention arm")?;
    Ok(Retention {
        ordinals,
        manifest_sha256,
        adapted_vs_parent: paired(&adapted, &parent)?,
        parent,
        adapted,
    })
}
#[derive(Debug, Serialize)]
pub(in crate::skill_transfer) struct Report {
    schema: &'static str,
    scope: &'static str,
    verdict: &'static str,
    active_in_core: bool,
    auto_approved: bool,
    heldout_ordinals: Vec<u16>,
    heldout_manifest_sha256: String,
    heldout_starts: usize,
    retention_starts: usize,
    fixed: Arm,
    frozen_parent: Arm,
    scratch: Arm,
    adapted: Arm,
    adapted_vs_fixed: Paired,
    adapted_vs_parent: Paired,
    adapted_vs_scratch: Paired,
    costs: BTreeMap<&'static str, Cost>,
    source_retention: Retention,
    target_retention: Retention,
}
pub(in crate::skill_transfer) fn study(
    parent: &CapsuleV1,
    scratch: &CapsuleV1,
    adapted: &CapsuleV1,
    behavior: &BehaviorComparison,
    actual_train_configs: &BTreeSet<String>,
    actual_fit_sha: &str,
) -> TransferResult<Report> {
    if adapted.parent_sha256.as_deref() != Some(parent.digest()?.as_str())
        || scratch.parent_sha256.is_some()
        || adapted.corpus_sha256 != actual_fit_sha
        || scratch.corpus_sha256 != actual_fit_sha
    {
        return Err("journal learning arms do not share the exact admitted training corpus".into());
    }
    let p = load(parent)?;
    let s = load(scratch)?;
    let a = load(adapted)?;
    let heldout_ordinals: Vec<_> = (JOURNAL_HELDOUT_START..JOURNAL_HELDOUT_END).collect();
    let train: BTreeSet<_> = (0..JOURNAL_TRAIN)
        .map(|i| fixture_config_id(Domain::Journal, Split::Train, i))
        .collect();
    if &train != actual_train_configs {
        return Err("journal actual training configurations differ from frozen manifest".into());
    }
    let (heldout_manifest_sha256, arms) = panel(
        Domain::Journal,
        &heldout_ordinals,
        actual_train_configs,
        &[&FixedPolicy, &p, &s, &a],
    )?;
    let [fixed, frozen_parent, scratch, adapted]: [Arm; 4] = arms
        .try_into()
        .map_err(|_| "missing journal transfer arm")?;
    let adapted_vs_fixed = paired(&adapted, &fixed)?;
    let adapted_vs_parent = paired(&adapted, &frozen_parent)?;
    let adapted_vs_scratch = paired(&adapted, &scratch)?;
    let source_retention = retention(Domain::Source, &p, &a)?;
    let target_retention = retention(Domain::Target, &p, &a)?;
    let safe = |r: &Paired| {
        r.resolution_losses == 0 && r.confirmed_losses == 0 && r.new_intervened_starts == 0
    };
    let gain = |r: &Paired| safe(r) && r.resolution_wins >= 2;
    let passed = behavior.changed_classes > 0
        && adapted_vs_parent.different_intent_same_observation > 0
        && gain(&adapted_vs_parent)
        && gain(&adapted_vs_scratch)
        && safe(&adapted_vs_fixed)
        && safe(&source_retention.adapted_vs_parent)
        && safe(&target_retention.adapted_vs_parent)
        && adapted.totals.interventions == 0
        && source_retention.adapted.totals.interventions == 0
        && target_retention.adapted.totals.interventions == 0;
    let costs = [
        ("fixed", cost(&fixed)?),
        ("frozen_parent", cost(&frozen_parent)?),
        ("scratch", cost(&scratch)?),
        ("adapted", cost(&adapted)?),
    ]
    .into_iter()
    .collect();
    Ok(Report{schema:"reflexcore.transfer.journal-qualification.v1",scope:"fixed disjoint owned journal configurations; simulated clock and sensing availability, actual separate transaction record readback; costs count charged read intents, not disk IO or wall latency; prior domains fresh familiar-family retention; no game/general-purpose guarantee",
        verdict:if passed{"fixture_transfer_signal"}else{"not_proven"},active_in_core:false,auto_approved:false,
        heldout_starts:heldout_ordinals.len()*4,retention_starts:(source_retention.ordinals.len()+target_retention.ordinals.len())*2,
        heldout_ordinals,heldout_manifest_sha256,fixed,frozen_parent,scratch,adapted,adapted_vs_fixed,adapted_vs_parent,adapted_vs_scratch,costs,source_retention,target_retention})
}
