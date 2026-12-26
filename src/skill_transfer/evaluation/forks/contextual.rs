//! Journal-only full-site counterfactual acquisition. Learn one deviation
//! from a frozen table, not a trajectory reward. New fixed panels are opened
//! after all rules and the equal-case ordinary refit are frozen.
use super::*;
use crate::skill_transfer::policy::contextual as backend;
use serde::Deserialize;
pub(in crate::skill_transfer) mod cost;
use std::collections::BTreeMap;

pub(in crate::skill_transfer) const TRAIN_START: u16 = 16;
pub(in crate::skill_transfer) const TRAIN_END: u16 = 32;
const MAX_SITES: usize = 16;
pub(in crate::skill_transfer) const MAX_ACQUISITION_STARTS: usize = 16 * (1 + MAX_SITES * 2);
const PROTOCOL:&str="journal TRAIN 16..31; every legal non-Stop alternative at every frozen non-Stop baseline site; equal config worst paired costs, resolution losses/censor/sibling dominance veto, >=3 distinct strict supports, efficiency only: Pareto aggregate+leave-one-config-out and bounded individual cost regressions; unique robust coarse winner, otherwise disjoint exact-read-budget refinements with two strict distinct supports and no cost regressions; one deviation per episode then frozen parent";

#[derive(Debug, Serialize)]
struct Case {
    case: u16,
    case_id: String,
    configuration_sha256: String,
    baseline: EpisodeV1,
    branches: Vec<BranchReceipt>,
}
#[derive(Clone, Copy, Debug, Serialize)]
struct Cost {
    decisions: i32,
    charged_reads: i32,
    simulated_ms: i32,
}
fn cost_trace(ds: &[Decision]) -> Cost {
    Cost {
        decisions: ds.len() as i32,
        charged_reads: ds
            .iter()
            .filter(|d| matches!(d.intent, Intent::Reobserve | Intent::AlternateCheck))
            .count() as i32,
        simulated_ms: ds.last().map_or(0, |d| d.next.pending_ms as i32),
    }
}
fn savings(a: &[Decision], b: &[Decision]) -> [i32; 3] {
    let (a, b) = (cost_trace(a), cost_trace(b));
    [
        a.decisions - b.decisions,
        a.charged_reads - b.charged_reads,
        a.simulated_ms - b.simulated_ms,
    ]
}
fn dominates(a: &EpisodeV1, b: &EpisodeV1) -> bool {
    // a dominates b only by independently resolved vs unresolved, or same
    // resolved terminal with Pareto improvement. Unknown is never a win.
    if !eligible(a) {
        return false;
    }
    if !eligible(b) {
        return true;
    }
    if a.terminal != b.terminal {
        return false;
    }
    let v = savings(&b.decisions, &a.decisions);
    v.iter().all(|&x| x >= 0) && v.iter().any(|&x| x > 0)
}
#[derive(Debug, Serialize)]
struct Audit {
    row: backend::Row,
    qualification: Option<backend::Qualification>,
    selected: bool,
}
#[derive(Default)]
struct Accumulator {
    visits: u16,
    gain: bool,
    loss: bool,
    censored: bool,
    sibling_veto: bool,
    all_same_resolved: bool,
    worst: Option<[i32; 3]>,
}
impl Accumulator {
    fn observe(
        &mut self,
        base: &EpisodeV1,
        branch: &EpisodeV1,
        sibling_veto: bool,
    ) -> TransferResult<()> {
        if self.visits == 0 {
            self.all_same_resolved = true;
        }
        self.visits = self
            .visits
            .checked_add(1)
            .ok_or("too many contextual fork visits")?;
        self.sibling_veto |= sibling_veto;
        match (eligible(base), eligible(branch)) {
            (true, true) => {
                if base.terminal != branch.terminal {
                    return Err("conflicting verified contextual terminal".into());
                }
                let v = savings(&base.decisions, &branch.decisions);
                self.worst = Some(
                    self.worst
                        .map_or(v, |old| std::array::from_fn(|i| old[i].min(v[i]))),
                );
            }
            (false, true) => {
                self.gain = true;
                self.all_same_resolved = false;
            }
            (true, false) => {
                self.loss = true;
                self.all_same_resolved = false;
            }
            (false, false) => {
                self.censored = true;
                self.all_same_resolved = false;
            }
        }
        Ok(())
    }
    fn finish(self, configuration_sha256: String) -> backend::Support {
        backend::Support {
            configuration_sha256,
            visits: self.visits,
            resolution_gain: self.gain,
            resolution_loss: self.loss,
            censored: self.censored,
            sibling_veto: self.sibling_veto,
            same_verified_terminal: self.all_same_resolved,
            worst_savings: if self.all_same_resolved {
                self.worst
            } else {
                None
            },
        }
    }
}
fn infer(cases: &[Case]) -> TransferResult<(Vec<Audit>, Vec<backend::Row>)> {
    let mut groups: BTreeMap<
        (u16, Option<u8>, usize, usize),
        (Intent, Intent, BTreeMap<String, Accumulator>),
    > = BTreeMap::new();
    let mut known = BTreeMap::new();
    let intent_order = |x: Intent| match x {
        Intent::Wait => 0,
        Intent::Reobserve => 1,
        Intent::AlternateCheck => 2,
        Intent::Stop => 3,
    };
    for c in cases {
        if plan_sites(&c.baseline, MAX_SITES)
            != c.branches.iter().map(|b| b.spec).collect::<Vec<_>>()
        {
            return Err("missing or reordered full contextual fork inventory".into());
        }
        // Every genuine terminal claim under one config must agree even
        // across duplicate effective configurations.
        for e in std::iter::once(&c.baseline).chain(c.branches.iter().map(|b| &b.episode)) {
            if eligible(e)
                && known
                    .insert(&c.configuration_sha256, e.terminal)
                    .is_some_and(|prior| prior != e.terminal)
            {
                return Err(
                    "conflicting contextual verification across equivalent configuration".into(),
                );
            }
        }
        for b in &c.branches {
            let d = &c.baseline.decisions[b.spec.index];
            let sibling_veto = c
                .branches
                .iter()
                .filter(|s| s.spec.index == b.spec.index && s.spec != b.spec)
                .any(|s| dominates(&s.episode, &b.episode));
            for reads in [None, Some(d.observation.remaining_reads)] {
                let key = (
                    backend::class(&d.observation),
                    reads,
                    intent_order(d.intent),
                    intent_order(b.spec.alternative),
                );
                let (_, _, support) = groups
                    .entry(key)
                    .or_insert_with(|| (d.intent, b.spec.alternative, BTreeMap::new()));
                support
                    .entry(c.configuration_sha256.clone())
                    .or_default()
                    .observe(&c.baseline, &b.episode, sibling_veto)?;
            }
        }
    }
    let mut audits = vec![];
    let mut winners = BTreeMap::new();
    for ((class, remaining_reads, _, _), (baseline, alternative, support)) in groups {
        let row = backend::Row {
            class,
            remaining_reads,
            baseline,
            alternative,
            support: support.into_iter().map(|(id, a)| a.finish(id)).collect(),
        };
        let qualification = backend::qualifies(&row.support, row.remaining_reads.is_some());
        if qualification.is_some() {
            *winners.entry((class, remaining_reads)).or_insert(0usize) += 1;
        }
        audits.push(Audit {
            row,
            qualification,
            selected: false,
        });
    }
    let mut rows = vec![];
    for a in &mut audits {
        if a.qualification.is_some()
            && winners[&(a.row.class, a.row.remaining_reads)] == 1
            && (a.row.remaining_reads.is_none()
                || winners.get(&(a.row.class, None)).copied() != Some(1))
        {
            a.selected = true;
            rows.push(a.row.clone());
        }
    }
    Ok((audits, rows))
}

pub(in crate::skill_transfer) struct Prepared {
    cases: Vec<Case>,
    audits: Vec<Audit>,
    rows: Vec<backend::Row>,
    capsule: CapsuleV1,
    evidence_sha256: String,
    baseline_manifest_sha256: String,
    ordinary_fit_corpus_sha256: Option<String>,
    branch_starts: usize,
    acquisition_decisions: usize,
    parent_train: Arm,
    candidate_train: Arm,
    candidate_receipts: Option<CorpusV1>,
    train_vs_parent: Paired,
    pre_deviation_behavior: backend::PreDeviationBehavior,
}
// A bounded replay commits to the complete observed fork inventory before
// any branch reset. An imported count may reduce the allowance, never omit a fork.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(in crate::skill_transfer) struct ReplayProof {
    pub parent_sha256: String,
    pub batch_manifest_sha256: String,
    pub evidence_sha256: String,
    pub capsule_sha256: String,
    pub baseline_starts: usize,
    pub branch_starts: usize,
    pub acquisition_decisions: usize,
    pub train_replay_starts: usize,
    pub train_replay_sha256: String,
}
impl Prepared {
    // Last consumer is multidomain/permission acquisition; proof() below
    // hashes only serialized scores, not the released working traces.
    pub(in crate::skill_transfer) fn release_training_scratch(&mut self) {
        self.parent_train.release_traces();
        self.candidate_train.release_traces();
        self.candidate_receipts = None;
    }
    pub(in crate::skill_transfer) fn capsule(&self) -> &CapsuleV1 {
        &self.capsule
    }
    pub(in crate::skill_transfer) fn proof(&self) -> TransferResult<ReplayProof> {
        Ok(ReplayProof {
            parent_sha256: self
                .capsule
                .parent_sha256
                .clone()
                .ok_or("missing contextual parent")?,
            batch_manifest_sha256: self.baseline_manifest_sha256.clone(),
            evidence_sha256: self.evidence_sha256.clone(),
            capsule_sha256: self.capsule.digest()?,
            baseline_starts: self.cases.len(),
            branch_starts: self.branch_starts,
            acquisition_decisions: self.acquisition_decisions,
            train_replay_starts: self.candidate_train.totals.starts,
            train_replay_sha256: canonical_digest(
                "reflexcore.transfer.contextual-train-replay.v1",
                &self.candidate_train,
            )?,
        })
    }
}
pub(in crate::skill_transfer) fn prepare(
    parent: &CapsuleV1,
    batch: &crate::skill_transfer::policy::admission::Batch,
) -> TransferResult<Prepared> {
    prepare_bounded(parent, batch, None)
}
pub(in crate::skill_transfer) fn prepare_bounded(
    parent: &CapsuleV1,
    batch: &crate::skill_transfer::policy::admission::Batch,
    expected_branches: Option<usize>,
) -> TransferResult<Prepared> {
    let baseline = batch.raw();
    let frozen = load(parent)?;
    let ordinals: Vec<_> = (TRAIN_START..TRAIN_END).collect();
    let parent_train = Arm::from_ordinals(
        baseline,
        Domain::Journal,
        Split::Train,
        &frozen.revision(),
        &ordinals,
    )?;
    let mut inventory = Vec::new();
    for (&case, base) in ordinals.iter().zip(&baseline.episodes) {
        validate_base_for_domain(Domain::Journal, &frozen, case, base)?;
        let plan = plan_sites(base, MAX_SITES);
        if base.decisions.len() > MAX_SITES || plan.len() > 2 * MAX_SITES {
            return Err("contextual fork plan exceeds bound".into());
        }
        inventory.push(plan);
    }
    let planned: usize = inventory.iter().map(Vec::len).sum();
    if expected_branches.is_some_and(|n| n != planned)
        || planned + ordinals.len() > MAX_ACQUISITION_STARTS
    {
        return Err("complete contextual fork inventory exceeds explicit replay allowance".into());
    }
    let tasks = inventory
        .iter()
        .enumerate()
        .flat_map(|(i, plan)| plan.iter().map(move |&spec| (i, spec)))
        .collect::<Vec<_>>();
    let receipts = crate::skill_transfer::fixtures::parallel::ordered_map(&tasks, |&(i, spec)| {
        run_fork_for_domain(
            Domain::Journal,
            &frozen,
            ordinals[i],
            &baseline.episodes[i],
            spec,
        )
    })?;
    let mut receipts = receipts.into_iter();
    let mut cases = vec![];
    let mut branch_starts = 0usize;
    let mut acquisition_decisions = 0usize;
    for ((&case, base), plan) in ordinals.iter().zip(&baseline.episodes).zip(inventory) {
        let branches = receipts.by_ref().take(plan.len()).collect::<Vec<_>>();
        if branches.len() != plan.len() {
            return Err("incomplete ordered contextual fork inventory".into());
        }
        branch_starts += branches.len();
        acquisition_decisions += base.decisions.len()
            + branches
                .iter()
                .map(|b| b.episode.decisions.len())
                .sum::<usize>();
        cases.push(Case {
            case,
            case_id: fixture_case_id(Domain::Journal, Split::Train, case),
            configuration_sha256: fixture_config_id(Domain::Journal, Split::Train, case),
            baseline: base.clone(),
            branches,
        });
    }
    if cases.len() + branch_starts > MAX_ACQUISITION_STARTS {
        return Err("contextual acquisition exceeded frozen budget".into());
    }
    let evidence_sha256 = canonical_digest(
        "reflexcore.transfer.journal-contextual-evidence.v1",
        &(PROTOCOL, parent.digest()?, batch.manifest_sha256(), &cases),
    )?;
    let (audits, rows) = infer(&cases)?;
    let capsule = backend::build(parent, &evidence_sha256, rows.clone())?;
    let candidate = load(&capsule)?;
    let pre_deviation_behavior = backend::compare_before_deviation(&frozen, &candidate)?;
    if pre_deviation_behavior.changed_unsupported_classes != 0 {
        return Err("contextual overlay changes an unsupported class".into());
    }
    let mut replayed = vec![];
    for c in &cases {
        let e = run_episode(Domain::Journal, Split::Train, c.case, &candidate)?;
        // A one-shot intervention must exactly reproduce either the baseline
        // or the actual measured fork. No unmeasured composed trajectory.
        let same = |other: &EpisodeV1| {
            e.decisions == other.decisions
                && e.terminal == other.terminal
                && e.interventions == other.interventions
        };
        if !same(&c.baseline) && !c.branches.iter().any(|b| same(&b.episode)) {
            return Err(
                "contextual candidate TRAIN replay escaped a measured one-step intervention".into(),
            );
        }
        replayed.push(e);
    }
    let (candidate_train, candidate_receipts) = Arm::from_owned_episodes(
        replayed,
        Domain::Journal,
        Split::Train,
        &candidate.revision(),
        &ordinals,
    )?;
    let train_vs_parent = paired(&candidate_train, &parent_train)?;
    Ok(Prepared {
        cases,
        audits,
        rows,
        capsule,
        evidence_sha256,
        baseline_manifest_sha256: batch.manifest_sha256().to_owned(),
        ordinary_fit_corpus_sha256: batch.fit_corpus_sha256().map(str::to_owned),
        branch_starts,
        acquisition_decisions,
        parent_train,
        candidate_train,
        candidate_receipts: Some(candidate_receipts),
        train_vs_parent,
        pre_deviation_behavior,
    })
}

#[derive(Debug, Serialize)]
struct Panel {
    ordinals: Vec<u16>,
    manifest_sha256: String,
    arms: Vec<Arm>,
}
impl Panel {
    fn release_traces(&mut self) {
        for a in &mut self.arms {
            a.release_traces();
        }
    }
}
fn panel(
    domain: Domain,
    ordinals: Vec<u16>,
    policies: &[&(dyn Policy + Sync)],
    prior: &BTreeSet<String>,
) -> TransferResult<Panel> {
    let configs: BTreeSet<_> = ordinals
        .iter()
        .map(|&i| fixture_config_id(domain, Split::Holdout, i))
        .collect();
    if configs.len() != ordinals.len() || !configs.is_disjoint(prior) {
        return Err("new contextual evaluation overlaps prior configurations".into());
    }
    let manifest_sha256 = canonical_digest(
        "reflexcore.transfer.contextual-panel.v1",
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
    let mut arms = vec![];
    for p in policies {
        let episodes = crate::skill_transfer::fixtures::parallel::ordered_map(&ordinals, |&i| {
            run_episode(domain, Split::Holdout, i, *p)
        })?;
        arms.push(
            Arm::from_owned_episodes(episodes, domain, Split::Holdout, &p.revision(), &ordinals)?.0,
        );
    }
    for i in 0..ordinals.len() {
        let mut outcome = None;
        for a in &arms {
            let c = &a.cases[i];
            if c.autonomous_resolution()
                && outcome.replace(c.outcome).is_some_and(|o| o != c.outcome)
            {
                return Err("conflicting contextual evaluation outcomes".into());
            }
        }
    }
    Ok(Panel {
        ordinals,
        manifest_sha256,
        arms,
    })
}
fn safe(p: &Paired) -> bool {
    p.resolution_losses == 0 && p.confirmed_losses == 0 && p.new_intervened_starts == 0
}
#[derive(Debug, Serialize)]
struct MatchedEfficiency {
    matched_resolved: usize,
    pareto_wins: usize,
    pareto_regressions: usize,
    all_start_savings: [i64; 3],
}
fn efficiency(a: &Arm, b: &Arm) -> TransferResult<MatchedEfficiency> {
    paired(a, b)?;
    let mut out = MatchedEfficiency {
        matched_resolved: 0,
        pareto_wins: 0,
        pareto_regressions: 0,
        all_start_savings: [0; 3],
    };
    for (x, y) in a.cases.iter().zip(&b.cases) {
        let v = savings(y.trace()?, x.trace()?);
        for i in 0..3 {
            out.all_start_savings[i] += i64::from(v[i]);
        }
        if x.autonomous_resolution() && y.autonomous_resolution() && x.outcome == y.outcome {
            out.matched_resolved += 1;
            if v.iter().any(|&d| d < 0) {
                out.pareto_regressions += 1;
            } else if v.iter().any(|&d| d > 0) {
                out.pareto_wins += 1;
            }
        }
    }
    Ok(out)
}
#[derive(Debug, Serialize)]
pub(in crate::skill_transfer) struct Report {
    schema: &'static str,
    scope: &'static str,
    protocol: &'static str,
    verdict: &'static str,
    efficiency_signal: bool,
    active_in_core: bool,
    auto_approved: bool,
    evidence_sha256: String,
    parent_sha256: String,
    contextual_capsule: CapsuleV1,
    ordinary_control_sha256: String,
    ordinary_control_fit_corpus_sha256: Option<String>,
    baseline_starts: usize,
    branch_starts: usize,
    acquisition_starts: usize,
    max_acquisition_starts: usize,
    acquisition_decisions: usize,
    train_replay_starts: usize,
    heldout_starts: usize,
    retention_starts: usize,
    cases: Vec<Case>,
    audits: Vec<Audit>,
    rows: Vec<backend::Row>,
    pre_deviation_behavior: backend::PreDeviationBehavior,
    parent_train: Arm,
    candidate_train: Arm,
    train_vs_parent: Paired,
    journal: Panel,
    source_retention: Panel,
    target_retention: Panel,
    contextual_vs_parent: Paired,
    contextual_vs_ordinary: Paired,
    contextual_vs_fixed: Paired,
    source_retained: Paired,
    target_retained: Paired,
    efficiency_vs_parent: MatchedEfficiency,
    efficiency_vs_ordinary: MatchedEfficiency,
}
pub(in crate::skill_transfer) fn study(
    prepared: Prepared,
    parent: &CapsuleV1,
    ordinary: &CapsuleV1,
) -> TransferResult<Report> {
    let Prepared {
        cases,
        audits,
        rows,
        capsule,
        evidence_sha256,
        baseline_manifest_sha256: _,
        ordinary_fit_corpus_sha256,
        branch_starts,
        acquisition_decisions,
        parent_train,
        candidate_train,
        candidate_receipts: _,
        train_vs_parent,
        pre_deviation_behavior,
    } = prepared;
    let parent_sha = parent.digest()?;
    let ordinary_matches = match &ordinary_fit_corpus_sha256 {
        Some(sha) => {
            ordinary.corpus_sha256 == *sha
                && ordinary.parent_sha256.as_deref() == Some(parent_sha.as_str())
        }
        None => ordinary.digest()? == parent_sha,
    };
    if capsule.parent_sha256.as_deref() != Some(parent_sha.as_str())
        || capsule.corpus_sha256 != evidence_sha256
        || !ordinary_matches
    {
        return Err("contextual evaluation parent or equal-case control mismatch".into());
    }
    let p = load(parent)?;
    let c = load(&capsule)?;
    let m = load(ordinary)?;
    let prior: BTreeSet<_> = (0..32)
        .map(|i| fixture_config_id(Domain::Journal, Split::Train, i))
        .chain((16..48).map(|i| fixture_config_id(Domain::Journal, Split::Holdout, i)))
        .collect();
    // Arm order is part of the frozen protocol: fixed,parent,ordinary,contextual.
    let mut journal = panel(
        Domain::Journal,
        (48..80).collect(),
        &[&FixedPolicy, &p, &m, &c],
        &prior,
    )?;
    let retention = |domain| {
        let old: BTreeSet<_> = (0..48)
            .map(|i| fixture_config_id(domain, Split::Train, i))
            .chain((0..160).map(|i| fixture_config_id(domain, Split::Holdout, i)))
            .collect();
        panel(
            domain,
            (160..176).filter(|i| i % 8 != 5).collect(),
            &[&p, &c],
            &old,
        )
    };
    let mut source_retention = retention(Domain::Source)?;
    let mut target_retention = retention(Domain::Target)?;
    let contextual_vs_parent = paired(&journal.arms[3], &journal.arms[1])?;
    let contextual_vs_ordinary = paired(&journal.arms[3], &journal.arms[2])?;
    let contextual_vs_fixed = paired(&journal.arms[3], &journal.arms[0])?;
    let source_retained = paired(&source_retention.arms[1], &source_retention.arms[0])?;
    let target_retained = paired(&target_retention.arms[1], &target_retention.arms[0])?;
    let efficiency_vs_parent = efficiency(&journal.arms[3], &journal.arms[1])?;
    let efficiency_vs_ordinary = efficiency(&journal.arms[3], &journal.arms[2])?;
    let common = pre_deviation_behavior.changed_classes > 0
        && contextual_vs_parent.different_intent_same_observation > 0
        && safe(&train_vs_parent)
        && safe(&contextual_vs_parent)
        && safe(&contextual_vs_ordinary)
        && safe(&contextual_vs_fixed)
        && safe(&source_retained)
        && safe(&target_retained)
        && journal.arms[3].totals.interventions == 0
        && source_retention.arms[1].totals.interventions == 0
        && target_retention.arms[1].totals.interventions == 0;
    let passed = common
        && contextual_vs_parent.resolution_wins >= 2
        && contextual_vs_ordinary.resolution_wins >= 2;
    let strict_eff = |p: &Paired, e: &MatchedEfficiency| {
        p.resolution_wins == 0
            && p.resolution_losses == 0
            && e.pareto_wins >= 2
            && e.pareto_regressions == 0
            && e.all_start_savings.iter().all(|&v| v >= 0)
    };
    let efficiency_signal = common
        && strict_eff(&contextual_vs_parent, &efficiency_vs_parent)
        && strict_eff(&contextual_vs_ordinary, &efficiency_vs_ordinary);
    journal.release_traces();
    source_retention.release_traces();
    target_retention.release_traces();
    Ok(Report{schema:"reflexcore.transfer.journal-contextual-report.v1",scope:"owned simulated-time journal only; all one-step baseline forks, unique effective config support; no imported authority or auto approval; ordinary baseline-only refit shares TRAIN cases but fewer acquisition starts; heldout arm order fixed/parent/ordinary/contextual, retention parent/contextual",
        protocol:PROTOCOL,verdict:if passed{"fixture_transfer_signal"}else{"not_proven"},efficiency_signal,active_in_core:false,auto_approved:false,
        evidence_sha256,parent_sha256:parent.digest()?,contextual_capsule:capsule,ordinary_control_sha256:ordinary.digest()?,ordinary_control_fit_corpus_sha256:ordinary_fit_corpus_sha256,
        baseline_starts:cases.len(),branch_starts,acquisition_starts:cases.len()+branch_starts,max_acquisition_starts:MAX_ACQUISITION_STARTS,acquisition_decisions,
        train_replay_starts:candidate_train.totals.starts,heldout_starts:journal.ordinals.len()*4,retention_starts:(source_retention.ordinals.len()+target_retention.ordinals.len())*2,
        cases,audits,rows,pre_deviation_behavior,parent_train,candidate_train,train_vs_parent,journal,source_retention,target_retention,
        contextual_vs_parent,contextual_vs_ordinary,contextual_vs_fixed,source_retained,target_retained,efficiency_vs_parent,efficiency_vs_ordinary})
}

#[derive(Debug, Serialize)]
pub(in crate::skill_transfer) struct ReplayPanel {
    panel: Panel,
    restored_vs_original: Paired,
    restored_vs_parent: Paired,
    efficiency_vs_parent: MatchedEfficiency,
    exact_trajectory_match: bool,
    physical_starts: usize,
}
pub(in crate::skill_transfer) fn replay_panel(
    parent: &CapsuleV1,
    original: &CapsuleV1,
    restored: &CapsuleV1,
) -> TransferResult<ReplayPanel> {
    if original.digest()? != restored.digest()?
        || original.parent_sha256.as_deref() != Some(parent.digest()?.as_str())
    {
        return Err("restored contextual capsule differs".into());
    }
    let (p, o, r) = (load(parent)?, load(original)?, load(restored)?);
    let prior: BTreeSet<_> = (0..32)
        .map(|i| fixture_config_id(Domain::Journal, Split::Train, i))
        .chain((16..80).map(|i| fixture_config_id(Domain::Journal, Split::Holdout, i)))
        .collect();
    let panel = panel(Domain::Journal, (80..112).collect(), &[&p, &o, &r], &prior)?;
    let exact_trajectory_match = canonical_digest(
        "reflexcore.transfer.contextual-replay-arm.v1",
        &panel.arms[1],
    )? == canonical_digest(
        "reflexcore.transfer.contextual-replay-arm.v1",
        &panel.arms[2],
    )?;
    if !exact_trajectory_match {
        return Err("restored contextual trajectory diverges".into());
    }
    let restored_vs_original = paired(&panel.arms[2], &panel.arms[1])?;
    let restored_vs_parent = paired(&panel.arms[2], &panel.arms[0])?;
    let efficiency_vs_parent = efficiency(&panel.arms[2], &panel.arms[0])?;
    let physical_starts = panel.ordinals.len() * 3;
    Ok(ReplayPanel {
        panel,
        restored_vs_original,
        restored_vs_parent,
        efficiency_vs_parent,
        exact_trajectory_match,
        physical_starts,
    })
}

#[cfg(test)]
pub(in crate::skill_transfer) fn archived_replay_panel_digest(
    restored: &CapsuleV1,
) -> TransferResult<String> {
    // Same frozen v12 panel, only restored policy; not additional evidence
    // or an opportunity to fit using the now historical results.
    let r = load(restored)?;
    let prior: BTreeSet<_> = (0..32)
        .map(|i| fixture_config_id(Domain::Journal, Split::Train, i))
        .chain((16..80).map(|i| fixture_config_id(Domain::Journal, Split::Holdout, i)))
        .collect();
    let panel = panel(Domain::Journal, (80..112).collect(), &[&r], &prior)?;
    Ok(panel.arms[0].corpus_sha256.clone())
}
