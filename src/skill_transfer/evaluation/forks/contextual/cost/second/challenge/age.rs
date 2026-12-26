//! Owned fixture research only. A conservative veto on a completed, observable
//! age bin protects the frozen incumbent's policy revision. No live backend,
//! imported training input, automatic admission, or executable capsule.
use super::*;
mod coverage;

const PROTOCOL: &str = "current-age guard v1: frozen uniform 100ms observable pending age bins, coarse genuine first response key; all actual incumbent-eligible sites including shadowed, complete measured siblings; compare skip (next measured incumbent hit, else frozen v14 trajectory) against measured second fork; sticky adverse/censored/config aliases, >=2 distinct strict configs across >=2 domains; no new action or third correction; require all TRAIN table/first/incumbent verified retention, no matched cost regressions vs incumbent, >=2 distinct challenge strict wins; freeze before independently reserved ChallengeHoldout64..95; no runtime activation";
const BIN_MS: u32 = 100;
const HOLDOUT_BEGIN: u16 = 64;
const HOLDOUT_END_AGE: u16 = 96;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq, PartialOrd, Ord)]
struct GuardKey {
    incumbent: backend2::Key,
    current_age_bin: u32,
}
fn age_bin(pending_ms: u32) -> u32 {
    pending_ms / BIN_MS
}
fn guard_key(first: &TablePolicy, input: PolicyInput<'_>) -> Option<GuardKey> {
    Some(GuardKey {
        incumbent: backend2::key(first, input, backend2::Mode::FirstResponse)?,
        current_age_bin: age_bin(input.observation().pending_ms),
    })
}
#[derive(Debug, Default, Serialize)]
struct Support {
    domain: &'static str,
    visits: usize,
    recovery: bool,
    cost_win: bool,
    adverse: bool,
    censored: bool,
}
impl Support {
    fn observe(&mut self, baseline: &EpisodeV1, branch: &EpisodeV1) -> TransferResult<()> {
        self.visits += 1;
        if baseline.interventions != 0 || branch.interventions != 0 {
            self.censored = true;
        } else {
            match (eligible(baseline), eligible(branch)) {
                (true, false) => self.recovery = true,
                (false, true) => self.adverse = true,
                (false, false) => self.censored = true,
                (true, true) => {
                    if baseline.terminal != branch.terminal {
                        return Err("age guard conflicting verified terminal".into());
                    }
                    let v = savings(&branch.decisions, &baseline.decisions);
                    self.adverse |= v.iter().any(|&v| v < 0);
                    self.cost_win |= v.iter().all(|&v| v >= 0) && v.iter().any(|&v| v > 0);
                }
            }
        }
        Ok(())
    }
    fn strict(&self) -> bool {
        !self.adverse && !self.censored && (self.recovery || self.cost_win)
    }
}
#[derive(Debug, Serialize)]
struct GuardAudit {
    key: GuardKey,
    support: BTreeMap<String, Support>,
    strict_configs: usize,
    strict_domains: usize,
    qualified: bool,
}
fn learn(
    cohorts: &[&Cohort],
    first: &TablePolicy,
    incumbent: &TablePolicy,
) -> TransferResult<(Vec<GuardAudit>, BTreeSet<GuardKey>)> {
    let mut groups: BTreeMap<GuardKey, BTreeMap<String, Support>> = BTreeMap::new();
    for cohort in cohorts {
        if !matches!(cohort.split, Split::Train | Split::ChallengeTrain) {
            return Err("age guard received non-TRAIN cohort".into());
        }
        for c in &cohort.cases {
            // Reconstruct the complete ordered plan after acquisition releases
            // scratch. Every eligible incumbent visit (including shadowed)
            // must have its actual alternative, rather than a favorable guess.
            let mut plan = vec![];
            for spec in plan_sites(&c.baseline, MAX_SITES) {
                let input = PolicyInput::new(
                    &c.baseline.decisions[spec.index].observation,
                    &c.baseline.decisions[..spec.index],
                )?;
                if backend2::key(first, input, backend2::Mode::FirstResponse).is_some() {
                    plan.push(spec);
                }
            }
            if plan.len() != c.branches.len()
                || plan.iter().zip(&c.branches).any(|(s, b)| *s != b.spec)
            {
                return Err("age guard incomplete actual fork allocation".into());
            }
            let mut hits = vec![];
            for (index, d) in c.baseline.decisions.iter().enumerate() {
                let input = PolicyInput::new(&d.observation, &c.baseline.decisions[..index])?;
                if first.propose_history(input) != d.intent {
                    return Err("age guard frozen first trace mismatch".into());
                }
                let alternative = incumbent.propose_history(input);
                if alternative == d.intent {
                    continue;
                }
                let key = guard_key(first, input)
                    .ok_or("age guard incumbent action lacks genuine first response")?;
                if !d.observation.permits(alternative) || alternative == Intent::Stop {
                    return Err("age guard illegal incumbent second action".into());
                }
                let branch = c
                    .branches
                    .iter()
                    .find(|b| b.spec.index == index && b.spec.alternative == alternative)
                    .ok_or("age guard missing measured incumbent sibling")?;
                hits.push((key, &branch.episode));
            }
            // Skipping an opportunity can leave a later incumbent opportunity.
            // Compare that actual measured sibling, not an imaginary no-op.
            for (i, (key, branch)) in hits.iter().enumerate() {
                let fallback = hits.get(i + 1).map_or(&c.baseline, |(_, next)| *next);
                let support = groups
                    .entry(*key)
                    .or_default()
                    .entry(c.configuration_sha256.clone())
                    .or_insert_with(|| Support {
                        domain: cohort.label,
                        ..Support::default()
                    });
                if support.domain != cohort.label {
                    return Err("age guard reused effective config across domain identities".into());
                }
                support.observe(fallback, branch)?;
            }
        }
    }
    let mut audit = vec![];
    let mut selected = BTreeSet::new();
    for (key, support) in groups {
        let strict_configs = support.values().filter(|s| s.strict()).count();
        let strict_domains = support
            .values()
            .filter(|s| s.strict())
            .map(|s| s.domain)
            .collect::<BTreeSet<_>>()
            .len();
        let qualified = strict_configs >= 2
            && strict_domains >= 2
            && support.values().all(|s| !s.adverse && !s.censored);
        if qualified {
            selected.insert(key);
        }
        audit.push(GuardAudit {
            key,
            support,
            strict_configs,
            strict_domains,
            qualified,
        });
    }
    Ok((audit, selected))
}
fn erased_qualified(audit: &[GuardAudit]) -> usize {
    let mut groups: BTreeMap<backend2::Key, BTreeMap<&str, Support>> = BTreeMap::new();
    for row in audit {
        for (config, s) in &row.support {
            let item = groups
                .entry(row.key.incumbent)
                .or_default()
                .entry(config.as_str())
                .or_insert_with(|| Support {
                    domain: s.domain,
                    ..Support::default()
                });
            item.visits += s.visits;
            item.recovery |= s.recovery;
            item.cost_win |= s.cost_win;
            item.adverse |= s.adverse;
            item.censored |= s.censored;
        }
    }
    groups
        .values()
        .filter(|g| {
            g.values().all(|s| !s.adverse && !s.censored)
                && g.values().filter(|s| s.strict()).count() >= 2
                && g.values()
                    .filter(|s| s.strict())
                    .map(|s| s.domain)
                    .collect::<BTreeSet<_>>()
                    .len()
                    >= 2
        })
        .count()
}
#[derive(Debug, Serialize)]
struct Plan {
    schema: &'static str,
    protocol: &'static str,
    parent_sha256: String,
    first_sha256: String,
    evidence_sha256: String,
    guards: BTreeSet<GuardKey>,
}
struct AgeGuardPolicy<'a> {
    incumbent: &'a TablePolicy,
    first: &'a TablePolicy,
    plan: Plan,
    revision: String,
}
impl AgeGuardPolicy<'_> {
    fn vetoes(&self, input: PolicyInput<'_>, base: Intent, proposed: Intent) -> bool {
        base != proposed
            && guard_key(self.first, input).is_some_and(|k| self.plan.guards.contains(&k))
    }
}
impl Policy for AgeGuardPolicy<'_> {
    fn revision(&self) -> String {
        self.revision.clone()
    }
    fn propose(&self, observation: &Observation) -> Intent {
        self.incumbent.propose(observation)
    }
    fn propose_history(&self, input: PolicyInput<'_>) -> Intent {
        let base = self.first.propose_history(input);
        let proposed = self.incumbent.propose_history(input);
        if self.vetoes(input, base, proposed) {
            base
        } else {
            proposed
        }
    }
}
fn same(a: &EpisodeV1, b: &EpisodeV1) -> bool {
    a.decisions == b.decisions && a.terminal == b.terminal && a.interventions == b.interventions
}
fn validate_trace(policy: &dyn Policy, e: &EpisodeV1) -> TransferResult<()> {
    for (i, d) in e.decisions.iter().enumerate() {
        let input = PolicyInput::new(&d.observation, &e.decisions[..i])?;
        if policy.propose_history(input) != d.intent {
            return Err("age guard measured path suffix disagrees with proposed policy".into());
        }
    }
    Ok(())
}
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
struct Projection {
    cases: usize,
    table_losses: usize,
    first_losses: usize,
    incumbent_losses: usize,
    incumbent_cost_regressions: usize,
    unresolved_changes: usize,
    interventions: usize,
    challenge_strict_wins: usize,
    challenge_resolution_recoveries: usize,
}
fn lost(b: &EpisodeV1, e: &EpisodeV1) -> bool {
    eligible(b) && (!eligible(e) || b.terminal != e.terminal)
}
fn safe_projection(p: &Projection) -> bool {
    p.table_losses == 0
        && p.first_losses == 0
        && p.incumbent_losses == 0
        && p.incumbent_cost_regressions == 0
        && p.unresolved_changes == 0
        && p.interventions == 0
        && p.challenge_strict_wins >= 2
}
#[derive(Debug, Serialize)]
struct Trial {
    domain: &'static str,
    split: &'static str,
    manifest_sha256: String,
    ordinals: Vec<u16>,
    arms: Vec<Arm>,
    candidate_vs_table: Paired,
    candidate_vs_first: Paired,
    candidate_vs_incumbent: Paired,
    candidate_cost_vs_incumbent: MatchedEfficiency,
    candidate_cost_vs_first: MatchedEfficiency,
    actual_second_starts: usize,
    restored_relative_to_incumbent: usize,
    novel_resolution_beyond_all_controls: usize,
    guard_veto_starts: usize,
    guard_veto_decisions: usize,
    unresolved_changes_vs_incumbent: usize,
}
fn trial(
    d: Domain,
    s: Split,
    ord: Vec<u16>,
    mut arms: Vec<Arm>,
    first: &TablePolicy,
    candidate: &AgeGuardPolicy<'_>,
) -> TransferResult<Trial> {
    if arms.len() != 4 {
        return Err("age guard expected four actual control/candidate arms".into());
    }
    super::super::permission::verify_outcomes(
        arms.iter()
            .flat_map(|a| a.cases.iter())
            .filter(|c| c.autonomous_resolution())
            .map(|c| (c.configuration_sha256.as_str(), c.outcome)),
    )?;
    let actual_second_starts = verify_second(first, &arms[1], &arms[3])?;
    let candidate_vs_table = paired(&arms[3], &arms[0])?;
    let candidate_vs_first = paired(&arms[3], &arms[1])?;
    let candidate_vs_incumbent = paired(&arms[3], &arms[2])?;
    let candidate_cost_vs_incumbent = efficiency(&arms[3], &arms[2])?;
    let candidate_cost_vs_first = efficiency(&arms[3], &arms[1])?;
    let mut restored_relative_to_incumbent = 0;
    let mut novel_resolution_beyond_all_controls = 0;
    let mut guard_veto_starts = 0;
    let mut guard_veto_decisions = 0;
    let mut unresolved_changes_vs_incumbent = 0;
    for i in 0..ord.len() {
        let c = &arms[3].cases[i];
        let b = &arms[2].cases[i];
        let trace = c.trace()?;
        let mut vetoed = false;
        for (index, d) in trace.iter().enumerate() {
            let input = PolicyInput::new(&d.observation, &trace[..index])?;
            let base = candidate.first.propose_history(input);
            let proposed = candidate.incumbent.propose_history(input);
            if d.intent != candidate.propose_history(input) {
                return Err("age guard actual trace disagrees with frozen policy".into());
            }
            if candidate.vetoes(input, base, proposed) {
                guard_veto_decisions += 1;
                vetoed = true;
            }
        }
        guard_veto_starts += usize::from(vetoed);
        // No actual policy veto means no causal effect is attributable to
        // the guard. Reject unexplained divergent readback even if favorable.
        if !vetoed
            && (c.outcome != b.outcome
                || c.interventions != b.interventions
                || trace != b.trace()?)
        {
            return Err("age guard changed a nonactivated incumbent trajectory".into());
        }
        if !c.autonomous_resolution()
            && !b.autonomous_resolution()
            && (c.outcome != b.outcome
                || c.interventions != b.interventions
                || trace != b.trace()?)
        {
            unresolved_changes_vs_incumbent += 1;
        }
        if c.autonomous_resolution() && !arms[2].cases[i].autonomous_resolution() {
            if arms[..2]
                .iter()
                .any(|a| a.cases[i].autonomous_resolution() && a.cases[i].outcome == c.outcome)
            {
                restored_relative_to_incumbent += 1;
            } else if arms[..3]
                .iter()
                .all(|a| !a.cases[i].autonomous_resolution())
            {
                novel_resolution_beyond_all_controls += 1;
            }
        }
    }
    for a in &mut arms {
        a.release_traces();
    }
    Ok(Trial {
        domain: label(d),
        split: split_label(s),
        manifest_sha256: manifest(d, s, &ord)?,
        ordinals: ord,
        arms,
        candidate_vs_table,
        candidate_vs_first,
        candidate_vs_incumbent,
        candidate_cost_vs_incumbent,
        candidate_cost_vs_first,
        actual_second_starts,
        restored_relative_to_incumbent,
        novel_resolution_beyond_all_controls,
        guard_veto_starts,
        guard_veto_decisions,
        unresolved_changes_vs_incumbent,
    })
}
fn safe_trial(t: &Trial) -> bool {
    safe(&t.candidate_vs_table)
        && safe(&t.candidate_vs_first)
        && safe(&t.candidate_vs_incumbent)
        && t.candidate_cost_vs_incumbent.pareto_regressions == 0
        && t.arms[3].totals.interventions == 0
        && t.unresolved_changes_vs_incumbent == 0
}
#[derive(Debug, Serialize)]
struct FreshAllocation {
    domain: &'static str,
    manifest_sha256: String,
    ordinals: Vec<u16>,
}
fn allocation_age(d: Domain) -> TransferResult<FreshAllocation> {
    // All legacy generator configurations and all challenge TRAIN plus both
    // earlier HOLDOUT reservations (including unopened) are excluded.
    let prior: BTreeSet<_> = [Split::Train, Split::Holdout]
        .into_iter()
        .flat_map(|s| (0..4096).map(move |i| fixture_config_id(d, s, i)))
        .chain((0..128).map(|i| fixture_config_id(d, Split::ChallengeTrain, i)))
        .chain((0..HOLDOUT_BEGIN).map(|i| fixture_config_id(d, Split::ChallengeHoldout, i)))
        .collect();
    let ordinals = (HOLDOUT_BEGIN..HOLDOUT_END_AGE).collect::<Vec<_>>();
    check(d, Split::ChallengeHoldout, &ordinals, &prior)?;
    Ok(FreshAllocation {
        domain: label(d),
        manifest_sha256: manifest(d, Split::ChallengeHoldout, &ordinals)?,
        ordinals,
    })
}
#[derive(Debug, Serialize)]
pub(super) struct Report {
    schema: &'static str,
    protocol: &'static str,
    plan: Plan,
    policy_sha256: String,
    audit: Vec<GuardAudit>,
    age_erased_qualified_groups: usize,
    allocation: Vec<FreshAllocation>,
    projection: Projection,
    projected_train_qualified: bool,
    actual_train_qualified: bool,
    verdict: &'static str,
    train_starts: usize,
    holdout_starts: usize,
    holdout_veto_starts: usize,
    holdout_coverage: &'static str,
    train: Vec<Trial>,
    heldout: Vec<Trial>,
    active_in_core: bool,
    conditional_coverage: Option<coverage::Report>,
}

impl Report {
    pub(super) fn actual_starts(&self) -> usize {
        self.train_starts + self.holdout_starts
    }
    pub(super) fn coverage_starts(&self) -> usize {
        self.conditional_coverage
            .as_ref()
            .map_or(0, coverage::Report::starts)
    }
}
pub(super) fn study(
    prior: &super::super::Report,
    challenge: &[Cohort],
    measured: &[Comparison],
    table: &TablePolicy,
    first: &TablePolicy,
    incumbent: &TablePolicy,
) -> TransferResult<Report> {
    // Metadata only; reserve before fitting or opening any evaluation.
    let coverage_allocation = DOMAINS
        .iter()
        .map(|&d| coverage::reserve(d))
        .collect::<TransferResult<Vec<_>>>()?;
    let allocation = DOMAINS
        .iter()
        .map(|&d| allocation_age(d))
        .collect::<TransferResult<Vec<_>>>()?;
    let cohorts = prior.cohorts.iter().chain(challenge).collect::<Vec<_>>();
    if measured.len() != cohorts.len() {
        return Err("age guard missing actual control cohort".into());
    }
    let (audit, guards) = learn(&cohorts, first, incumbent)?;
    let age_erased_qualified_groups = erased_qualified(&audit);
    let parent_sha256 = incumbent.revision();
    let first_sha256 = first.revision();
    let controls = measured
        .iter()
        .map(|m| {
            m.arms
                .iter()
                .take(3)
                .map(|a| &a.corpus_sha256)
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let evidence_sha256 = canonical_digest(
        "reflexcore.transfer.current-age-guard-evidence.v1",
        &(
            PROTOCOL,
            &parent_sha256,
            &first_sha256,
            table.revision(),
            &cohorts,
            &controls,
            &audit,
            &allocation,
        ),
    )?;
    let plan = Plan {
        schema: "reflexcore.transfer.current-age-guard-research.v1",
        protocol: PROTOCOL,
        parent_sha256,
        first_sha256,
        evidence_sha256,
        guards,
    };
    let revision = canonical_digest("reflexcore.transfer.current-age-guard-policy.v1", &plan)?;
    let candidate = AgeGuardPolicy {
        incumbent,
        first,
        plan,
        revision,
    };
    let mut projection = Projection::default();
    let mut distinct_strict = BTreeMap::<String, bool>::new();
    let mut distinct_recovery = BTreeMap::<String, bool>::new();
    // Independently bind source controls to retained original Arm digests.
    // The projected branch remains a pointer to a previously measured
    // receipt under its original policy, never a new candidate episode.
    for (cohort, m) in cohorts.iter().zip(measured) {
        let rec = m
            .incumbent_receipts
            .as_ref()
            .ok_or("age guard missing actual incumbent TRAIN receipts")?;
        let ord = cohort.cases.iter().map(|c| c.case).collect::<Vec<_>>();
        let first_episodes = cohort
            .cases
            .iter()
            .map(|c| c.baseline.clone())
            .collect::<Vec<_>>();
        let (_, first_digest) = CorpusV1::new_and_digest(first_episodes)?;
        let (_, table_digest) = CorpusV1::new_and_digest(cohort.table.clone())?;
        if m.domain != cohort.label
            || m.split != split_label(cohort.split)
            || m.ordinals != ord
            || m.arms.len() < 3
            || rec.episodes.len() != ord.len()
            || cohort.table.len() != ord.len()
            || rec.digest()? != m.arms[2].corpus_sha256
            || first_digest != m.arms[1].corpus_sha256
            || table_digest != m.arms[0].corpus_sha256
            || m.arms[2].policy_sha256 != incumbent.revision()
            || m.arms[1].policy_sha256 != first.revision()
            || m.arms[0].policy_sha256 != table.revision()
        {
            return Err("age guard actual control identity mismatch".into());
        }
        for ((c, t), b) in cohort.cases.iter().zip(&cohort.table).zip(&rec.episodes) {
            if !matches_fixture_case(
                b,
                cohort.domain,
                cohort.split,
                c.case,
                &incumbent.revision(),
            ) || !same(expected(c, first, incumbent)?, b)
            {
                return Err("age guard incumbent actual receipt mismatch".into());
            }
            let e = expected(c, first, &candidate)?;
            validate_trace(&candidate, e)?;
            let v = savings(&b.decisions, &e.decisions);
            let er = eligible(e);
            let br = eligible(b);
            let matched = er && br && e.terminal == b.terminal;
            projection.cases += 1;
            projection.table_losses += usize::from(lost(t, e));
            projection.first_losses += usize::from(lost(&c.baseline, e));
            projection.incumbent_losses += usize::from(lost(b, e));
            projection.incumbent_cost_regressions +=
                usize::from(matched && v.iter().any(|&v| v < 0));
            projection.unresolved_changes += usize::from(!er && !br && !same(b, e));
            projection.interventions += usize::from(e.interventions != 0);
            let recovery = er && !br;
            let win = recovery || matched && v.iter().all(|&v| v >= 0) && v.iter().any(|&v| v > 0);
            if cohort.split == Split::ChallengeTrain {
                distinct_strict
                    .entry(c.configuration_sha256.clone())
                    .and_modify(|x| *x &= win)
                    .or_insert(win);
                distinct_recovery
                    .entry(c.configuration_sha256.clone())
                    .and_modify(|x| *x &= recovery)
                    .or_insert(recovery);
            }
        }
    }
    projection.challenge_strict_wins = distinct_strict.values().filter(|&&b| b).count();
    projection.challenge_resolution_recoveries = distinct_recovery.values().filter(|&&b| b).count();
    let projected_train_qualified =
        !candidate.plan.guards.is_empty() && safe_projection(&projection);
    let mut train = vec![];
    if projected_train_qualified {
        for (cohort, m) in cohorts.iter().zip(measured) {
            let ord = cohort.cases.iter().map(|c| c.case).collect::<Vec<_>>();
            let rec = m
                .incumbent_receipts
                .as_ref()
                .ok_or("age guard actual train control missing")?;
            let controls = [
                (cohort.table.clone(), table.revision()),
                (
                    cohort.cases.iter().map(|c| c.baseline.clone()).collect(),
                    first.revision(),
                ),
                (rec.episodes.clone(), incumbent.revision()),
            ];
            let mut arms = vec![];
            for (i, (episodes, rev)) in controls.into_iter().enumerate() {
                let a = Arm::from_episodes(episodes, cohort.domain, cohort.split, &rev, &ord)?;
                if a.corpus_sha256 != m.arms[i].corpus_sha256 {
                    return Err("age guard reused control changed".into());
                }
                arms.push(a);
            }
            let actual =
                crate::skill_transfer::fixtures::parallel::ordered_map(&cohort.cases, |c| {
                    let e = run_episode(cohort.domain, cohort.split, c.case, &candidate)?;
                    if !same(&e, expected(c, first, &candidate)?) {
                        return Err(
                            "age guard actual candidate TRAIN replay disagrees with projection"
                                .into(),
                        );
                    }
                    Ok(e)
                })?;
            arms.push(Arm::from_episodes(
                actual,
                cohort.domain,
                cohort.split,
                &candidate.revision(),
                &ord,
            )?);
            train.push(trial(
                cohort.domain,
                cohort.split,
                ord,
                arms,
                first,
                &candidate,
            )?);
        }
    }
    let actual_train_qualified =
        projected_train_qualified && train.len() == cohorts.len() && train.iter().all(safe_trial);
    let mut heldout = vec![];
    if actual_train_qualified {
        for (&d, a) in DOMAINS.iter().zip(&allocation) {
            let policies: [&dyn Policy; 4] = [table, first, incumbent, &candidate];
            let mut arms = vec![];
            for p in policies {
                arms.push(Arm::collect_ordinals(
                    d,
                    Split::ChallengeHoldout,
                    &a.ordinals,
                    p,
                )?);
            }
            let t = trial(
                d,
                Split::ChallengeHoldout,
                a.ordinals.clone(),
                arms,
                first,
                &candidate,
            )?;
            if t.manifest_sha256 != a.manifest_sha256 {
                return Err("age guard heldout allocation drift".into());
            }
            heldout.push(t);
        }
    }
    // A restoration from frozen table/first is NOT a new task success or
    // general superiority. This pilot reports only relative incumbent
    // robustness, explicitly retaining stronger earlier controls.
    let relative = !heldout.is_empty()
        && heldout.iter().all(safe_trial)
        && heldout
            .iter()
            .map(|t| t.candidate_vs_incumbent.resolution_wins)
            .sum::<usize>()
            >= 2;
    let verdict = if !projected_train_qualified {
        "projection_gate_failed"
    } else if !actual_train_qualified {
        "actual_train_gate_failed"
    } else if relative {
        "fixture_incumbent_relative_recovery_signal"
    } else {
        "not_proven"
    };
    let holdout_veto_starts = heldout.iter().map(|t| t.guard_veto_starts).sum::<usize>();
    let holdout_coverage = if heldout.is_empty() {
        "not_opened"
    } else if holdout_veto_starts == 0 {
        "no_observed_guard_activation"
    } else {
        "guard_activated"
    };
    // Independent conditional study; not dependent on the previous holdout
    // outcome, not used to fit, and never modifies the frozen guard plan.
    let conditional_coverage = if actual_train_qualified {
        Some(coverage::study(
            &coverage_allocation,
            table,
            first,
            incumbent,
            &candidate,
        )?)
    } else {
        None
    };
    let policy_sha256 = candidate.revision();
    Ok(Report {
        schema: "reflexcore.transfer.current-age-guard-study.v1",
        protocol: PROTOCOL,
        plan: candidate.plan,
        policy_sha256,
        audit,
        age_erased_qualified_groups,
        allocation,
        projection,
        projected_train_qualified,
        actual_train_qualified,
        verdict,
        train_starts: train.iter().map(|t| t.ordinals.len()).sum(),
        holdout_starts: heldout.iter().map(|t| t.ordinals.len() * 4).sum(),
        holdout_veto_starts,
        holdout_coverage,
        train,
        heldout,
        active_in_core: false,
        conditional_coverage,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn current_age_bins_have_uniform_boundaries() {
        assert_eq!(
            [0, 99, 100, 199, 200, 799, 800, 899, 900, 120_000].map(age_bin),
            [0, 0, 1, 1, 2, 7, 8, 8, 9, 1200]
        );
    }
}
