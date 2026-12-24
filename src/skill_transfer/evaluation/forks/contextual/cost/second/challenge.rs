//! Independent environment timing and scenario families, challenge-TRAIN
//! counterfactual acquisition, old-only vs new-only vs pooled second rules.
//! No old evaluation data or challenge-HOLDOUT is admitted into training.
use super::*;
mod age;
mod repair;
const PROTOCOL:&str="challenge-transfer v1; three physical adapters, crossed independent action-latency profiles and eight distinct train/heldout templates; 16 challenge TRAIN and 32 challenge HOLDOUT ordinals per domain; full legal actual post-first second forks; pooled old v16 TRAIN+new, new-only equal new acquisition, old v16 frozen; actual controls and full replay; independently reserved ordinary-family and prior-novel retention; no retuning or admission";
const TRAIN_END: u16 = 16;
const HOLDOUT_END: u16 = 32;
const DOMAINS: [Domain; 3] = [Domain::Journal, Domain::Source, Domain::Target];
fn old_novel(d: Domain) -> Vec<u16> {
    (if d == Domain::Journal {
        272..304
    } else {
        256..272
    })
    .filter(|i| d == Domain::Journal || i % 8 != 5)
    .collect()
}
fn old_familiar(d: Domain) -> Vec<u16> {
    reserved(if d == Domain::Journal { 112 } else { 144 })
}
#[derive(Debug, Serialize)]
struct Allocation {
    #[serde(skip)]
    domain: Domain,
    label: &'static str,
    train_manifest_sha256: String,
    challenge_holdout_manifest_sha256: String,
    refinement_holdout_manifest_sha256: String,
    old_familiar_manifest_sha256: String,
    old_novel_manifest_sha256: String,
    legacy_distinct_configs: usize,
}
fn manifest(d: Domain, s: Split, ord: &[u16]) -> TransferResult<String> {
    canonical_digest(
        "reflexcore.transfer.challenge-allocation.v1",
        &ord.iter()
            .map(|&i| {
                let (case, config) = crate::skill_transfer::fixtures::fixture_ids(d, s, i);
                (i, case, config)
            })
            .collect::<Vec<_>>(),
    )
}
fn allocation(d: Domain) -> TransferResult<Allocation> {
    // Prove disjointness against the ENTIRE bounded legacy generator, not
    // just previously used ordinals. No fixture starts or hidden outcomes.
    let all_legacy: BTreeSet<_> = [Split::Train, Split::Holdout]
        .into_iter()
        .flat_map(|s| (0..4096).map(move |i| fixture_config_id(d, s, i)))
        .collect();
    let train = (0..TRAIN_END).collect::<Vec<_>>();
    let holdout = (0..HOLDOUT_END).collect::<Vec<_>>();
    let legacy_distinct_configs = all_legacy.len();
    // Also rule out aliases against future legitimate calibration ordinals.
    let challenge_train_universe = (0..128)
        .map(|i| fixture_config_id(d, Split::ChallengeTrain, i))
        .collect::<BTreeSet<_>>();
    let challenge_holdout_universe = (0..128)
        .map(|i| fixture_config_id(d, Split::ChallengeHoldout, i))
        .collect::<BTreeSet<_>>();
    if !challenge_train_universe.is_disjoint(&challenge_holdout_universe)
        || !challenge_train_universe.is_disjoint(&all_legacy)
        || !challenge_holdout_universe.is_disjoint(&all_legacy)
    {
        return Err("challenge aliases a legacy or held-out effective configuration".into());
    }
    let mut used = all_legacy;
    used.extend(check(d, Split::ChallengeTrain, &train, &used)?);
    used.extend(check(d, Split::ChallengeHoldout, &holdout, &used)?);
    let refinement_ord = (HOLDOUT_END..HOLDOUT_END * 2).collect::<Vec<_>>();
    check(d, Split::ChallengeHoldout, &refinement_ord, &used)?;
    let mut prior = (0..if d == Domain::Journal { 112 } else { 144 })
        .map(|i| fixture_config_id(d, Split::Train, i))
        .chain(
            (0..if d == Domain::Journal { 272 } else { 256 })
                .map(|i| fixture_config_id(d, Split::Holdout, i)),
        )
        .collect::<BTreeSet<_>>();
    let familiar = old_familiar(d);
    let novel = old_novel(d);
    prior.extend(check(d, Split::Train, &familiar, &prior)?);
    check(d, Split::Holdout, &novel, &prior)?;
    Ok(Allocation {
        domain: d,
        label: label(d),
        train_manifest_sha256: manifest(d, Split::ChallengeTrain, &train)?,
        challenge_holdout_manifest_sha256: manifest(d, Split::ChallengeHoldout, &holdout)?,
        refinement_holdout_manifest_sha256: manifest(d, Split::ChallengeHoldout, &refinement_ord)?,
        old_familiar_manifest_sha256: manifest(d, Split::Train, &familiar)?,
        old_novel_manifest_sha256: manifest(d, Split::Holdout, &novel)?,
        legacy_distinct_configs,
    })
}
fn collect(a: &Allocation, first: &TablePolicy, table: &TablePolicy) -> TransferResult<Cohort> {
    let d = a.domain;
    let s = Split::ChallengeTrain;
    let mut cases = vec![];
    let mut tables = vec![];
    let mut plans = vec![];
    let mut actual_first = 0;
    let mut eligible_sites = 0;
    for case in 0..TRAIN_END {
        let base = run_episode(d, s, case, first)?;
        let t = run_episode(d, s, case, table)?;
        validate_base_for_domain_split(d, s, first, case, &base)?;
        validate_base_for_domain_split(d, s, table, case, &t)?;
        if base.decisions.len() > MAX_SITES {
            return Err("challenge baseline exceeds bound".into());
        }
        let mut count = 0;
        for (i, decision) in base.decisions.iter().enumerate() {
            let input = PolicyInput::new(&decision.observation, &base.decisions[..i])?;
            if decision.intent != table.propose_history(input) {
                count += 1;
            }
        }
        if count > 1 {
            return Err("challenge first control exceeded one deviation".into());
        }
        actual_first += count;
        let mut plan = vec![];
        for spec in plan_sites(&base, MAX_SITES) {
            let input = PolicyInput::new(
                &base.decisions[spec.index].observation,
                &base.decisions[..spec.index],
            )?;
            if backend2::key(first, input, backend2::Mode::FirstResponse).is_some() {
                plan.push(spec);
            }
        }
        eligible_sites += plan.iter().map(|s| s.index).collect::<BTreeSet<_>>().len();
        cases.push(Case {
            case,
            case_id: fixture_case_id(d, s, case),
            configuration_sha256: fixture_config_id(d, s, case),
            baseline: base,
            branches: vec![],
        });
        tables.push(t);
        plans.push(plan);
    }
    let (_, table_corpus_sha256) = CorpusV1::new_and_digest(tables.clone())?;
    let fork_plan_sha256 = canonical_digest(
        "reflexcore.transfer.second-fork-plan.v1",
        &cases
            .iter()
            .zip(&plans)
            .map(|(c, plan)| {
                (
                    &c.case_id,
                    &c.configuration_sha256,
                    &c.baseline.policy_sha256,
                    plan,
                )
            })
            .collect::<Vec<_>>(),
    )?;
    Ok(Cohort {
        domain: d,
        split: s,
        label: label(d),
        cases,
        table: tables,
        table_corpus_sha256,
        fork_plan_sha256,
        reused: 0,
        new_baselines: usize::from(TRAIN_END),
        actual_first,
        eligible_sites,
        plans,
    })
}
// Stage-local exact evidence. Each cohort serializes once, and the pooled
// array reuses the same new slices without assembling a second body. The
// underlying immutable case inventory is also the inference input.
struct CohortEvidence<'a> {
    old: Vec<CompactJson<'a, Cohort>>,
    new: Vec<CompactJson<'a, Cohort>>,
}
impl<'a> CohortEvidence<'a> {
    fn new(old: &'a [Cohort], new: &'a [Cohort]) -> TransferResult<Self> {
        let mut remaining = crate::skill_transfer::contract::MAX_EVIDENCE_BYTES;
        let old = old
            .iter()
            .map(|c| CompactJson::new_budgeted(c, &mut remaining))
            .collect::<TransferResult<_>>()?;
        let new = new
            .iter()
            .map(|c| CompactJson::new_budgeted(c, &mut remaining))
            .collect::<TransferResult<_>>()?;
        Ok(Self { old, new })
    }
    fn entries(&self, pooled: bool) -> impl Iterator<Item = &CompactJson<'a, Cohort>> {
        self.old
            .iter()
            .filter(move |_| pooled)
            .chain(self.new.iter())
    }
}
fn learned(
    inputs: &CohortEvidence<'_>,
    pooled: bool,
    first_capsule: &CapsuleV1,
    prior_second: &CapsuleV1,
    first: &TablePolicy,
    allocations: &[Allocation],
) -> TransferResult<Variant> {
    let (audit, rows) = infer(
        inputs.entries(pooled).map(CompactJson::value),
        first,
        backend2::Mode::FirstResponse,
    )?;
    let first_digest = first_capsule.digest()?;
    let prior_digest = prior_second.digest()?;
    let parts = inputs
        .entries(pooled)
        .map(CompactJson::part)
        .collect::<Vec<_>>();
    let evidence = canonical_tuple_digest(
        "reflexcore.transfer.challenge-second-evidence.v1",
        &[
            TupleField::Value(CompactJson::new(&PROTOCOL)?.part()),
            TupleField::Value(CompactJson::new(&first_digest)?.part()),
            TupleField::Value(CompactJson::new(&prior_digest)?.part()),
            TupleField::Value(CompactJson::new(&pooled)?.part()),
            TupleField::Value(CompactJson::new(allocations)?.part()),
            TupleField::Array(&parts),
            TupleField::Value(CompactJson::new(&audit)?.part()),
        ],
    )?;
    let capsule = backend2::build(
        first_capsule,
        &evidence,
        backend2::Mode::FirstResponse,
        rows.clone(),
    )?;
    Ok(Variant {
        capsule,
        rows,
        audit,
    })
}
#[derive(Debug, Serialize)]
struct Comparison {
    #[serde(skip)]
    incumbent_receipts: Option<CorpusV1>,
    domain: &'static str,
    split: &'static str,
    manifest_sha256: String,
    ordinals: Vec<u16>,
    arms: Vec<Arm>,
    first_vs_table: Paired,
    incumbent_vs_first: Paired,
    cost_incumbent_vs_first: MatchedEfficiency,
    pooled_vs_table: Option<Paired>,
    pooled_vs_first: Option<Paired>,
    pooled_vs_incumbent: Option<Paired>,
    pooled_vs_new_only: Option<Paired>,
    cost_vs_incumbent: Option<MatchedEfficiency>,
    actual_second_starts: Vec<usize>,
}
impl Comparison {
    fn release_traces(&mut self) {
        for a in &mut self.arms {
            a.release_traces();
        }
    }
    fn release_receipts(&mut self) {
        self.incumbent_receipts = None;
    }
}
fn split_label(s: Split) -> &'static str {
    match s {
        Split::Train => "legacy_train",
        Split::Holdout => "legacy_holdout",
        Split::ChallengeTrain => "challenge_train",
        Split::ChallengeHoldout => "challenge_holdout",
        Split::ChallengeCoverage => "challenge_coverage",
    }
}
fn compare(
    d: Domain,
    s: Split,
    ord: Vec<u16>,
    arms: Vec<Arm>,
    first: &TablePolicy,
) -> TransferResult<Comparison> {
    super::super::permission::verify_outcomes(
        arms.iter()
            .flat_map(|a| a.cases.iter())
            .filter(|c| c.autonomous_resolution())
            .map(|c| (c.configuration_sha256.as_str(), c.outcome)),
    )?;
    let actual_second_starts = arms
        .iter()
        .skip(2)
        .map(|arm| verify_second(first, &arms[1], arm))
        .collect::<TransferResult<Vec<_>>>()?;
    let (
        pooled_vs_table,
        pooled_vs_first,
        pooled_vs_incumbent,
        pooled_vs_new_only,
        cost_vs_incumbent,
    ) = if arms.len() == 5 {
        (
            Some(paired(&arms[4], &arms[0])?),
            Some(paired(&arms[4], &arms[1])?),
            Some(paired(&arms[4], &arms[2])?),
            Some(paired(&arms[4], &arms[3])?),
            Some(efficiency(&arms[4], &arms[2])?),
        )
    } else {
        (None, None, None, None, None)
    };
    Ok(Comparison {
        incumbent_receipts: None,
        first_vs_table: paired(&arms[1], &arms[0])?,
        incumbent_vs_first: paired(&arms[2], &arms[1])?,
        cost_incumbent_vs_first: efficiency(&arms[2], &arms[1])?,
        domain: label(d),
        split: split_label(s),
        manifest_sha256: manifest(d, s, &ord)?,
        ordinals: ord,
        arms,
        pooled_vs_table,
        pooled_vs_first,
        pooled_vs_incumbent,
        pooled_vs_new_only,
        cost_vs_incumbent,
        actual_second_starts,
    })
}
fn train(
    c: &Cohort,
    reused: Option<&[EpisodeV1]>,
    policies: &[&TablePolicy; 5],
    first: &TablePolicy,
) -> TransferResult<Comparison> {
    let d = c.domain;
    let s = c.split;
    let ord = c.cases.iter().map(|c| c.case).collect::<Vec<_>>();
    let mut arms = vec![];
    let mut incumbent_receipts = None;
    if reused.is_some_and(|r| r.len() != c.cases.len()) {
        return Err("reused incumbent TRAIN receipt length mismatch".into());
    }
    for (i, p) in policies.iter().enumerate() {
        let inputs = c.cases.iter().zip(&c.table).enumerate().collect::<Vec<_>>();
        let episodes = crate::skill_transfer::fixtures::parallel::ordered_map(
            &inputs,
            |&(idx, (case, t))| {
                let actual = match i {
                    0 => t.clone(),
                    1 => case.baseline.clone(),
                    2 if reused.is_some() => reused.unwrap()[idx].clone(),
                    _ => run_episode(d, s, case.case, *p)?,
                };
                if i >= 2 {
                    let expected = expected(case, first, *p)?;
                    if actual.decisions != expected.decisions
                        || actual.terminal != expected.terminal
                        || actual.interventions != expected.interventions
                    {
                        return Err(
                            "challenge retuned policy does not reproduce measured second branch"
                                .into(),
                        );
                    }
                }
                Ok(actual)
            },
        )?;
        let (arm, corpus) = Arm::from_owned_episodes(episodes, d, s, &p.revision(), &ord)?;
        arms.push(arm);
        if i == 2 {
            incumbent_receipts = Some(corpus);
        }
    }
    let mut comparison = compare(d, s, ord, arms, first)?;
    comparison.incumbent_receipts = incumbent_receipts;
    Ok(comparison)
}
fn evaluate(
    d: Domain,
    s: Split,
    ord: Vec<u16>,
    policies: &[&TablePolicy],
    first: &TablePolicy,
) -> TransferResult<Comparison> {
    let arms = policies
        .iter()
        .map(|p| {
            let episodes = crate::skill_transfer::fixtures::parallel::ordered_map(&ord, |&i| {
                run_episode(d, s, i, *p)
            })?;
            Arm::from_owned_episodes(episodes, d, s, &p.revision(), &ord).map(|(arm, _)| arm)
        })
        .collect::<TransferResult<Vec<_>>>()?;
    let mut c = compare(d, s, ord, arms, first)?;
    c.release_traces();
    Ok(c)
}
fn safe_pooled(c: &Comparison) -> bool {
    [
        &c.pooled_vs_table,
        &c.pooled_vs_first,
        &c.pooled_vs_incumbent,
        &c.pooled_vs_new_only,
    ]
    .iter()
    .all(|p| p.as_ref().is_some_and(safe))
        && c.cost_vs_incumbent
            .as_ref()
            .is_some_and(|c| c.pareto_regressions == 0)
}
// A second, predeclared TRAIN-only feature study because identical coarse
// contexts have different measured outcomes under shifted operation times.
// First-action elapsed class is observable, unlike domain/hidden schedule.
// Prefer a qualified coarse row; otherwise use only qualified latency bins.
const REFINE_PROTOCOL:&str="latency refinement v1; observed first-action duration bins <250,250..349,350..499,>=500ms; same complete actual TRAIN inventory; unique qualified coarse row preferred, else disjoint qualified latency bins; no missing-support default; old-only and same new-only controls; separate challenge HOLDOUT32..63 reserved, never inspect first panel for selection";
fn refined(
    inputs: &CohortEvidence<'_>,
    pooled: bool,
    first_capsule: &CapsuleV1,
    incumbent: &CapsuleV1,
    first: &TablePolicy,
    allocation: &[Allocation],
) -> TransferResult<Variant> {
    let (mut coarse_audit, coarse_rows) = infer(
        inputs.entries(pooled).map(CompactJson::value),
        first,
        backend2::Mode::FirstResponse,
    )?;
    let (mut fine_audit, fine_rows) = infer(
        inputs.entries(pooled).map(CompactJson::value),
        first,
        backend2::Mode::FirstResponseLatency,
    )?;
    let coarse_keys = coarse_rows.iter().map(|r| r.key).collect::<BTreeSet<_>>();
    let mut rows = coarse_rows;
    rows.extend(
        fine_rows
            .into_iter()
            .filter(|r| !coarse_keys.contains(&r.key.coarse())),
    );
    rows.sort_by_key(|r| r.key);
    for a in &mut fine_audit {
        a.selected &= !coarse_keys.contains(&a.row.key.coarse());
    }
    coarse_audit.extend(fine_audit);
    let first_digest = first_capsule.digest()?;
    let incumbent_digest = incumbent.digest()?;
    let parts = inputs
        .entries(pooled)
        .map(CompactJson::part)
        .collect::<Vec<_>>();
    let evidence = canonical_tuple_digest(
        "reflexcore.transfer.challenge-latency-refinement.v1",
        &[
            TupleField::Value(CompactJson::new(&REFINE_PROTOCOL)?.part()),
            TupleField::Value(CompactJson::new(&first_digest)?.part()),
            TupleField::Value(CompactJson::new(&incumbent_digest)?.part()),
            TupleField::Value(CompactJson::new(&pooled)?.part()),
            TupleField::Value(CompactJson::new(allocation)?.part()),
            TupleField::Array(&parts),
            TupleField::Value(CompactJson::new(&coarse_audit)?.part()),
        ],
    )?;
    let capsule = backend2::build(
        first_capsule,
        &evidence,
        backend2::Mode::FirstResponseLatency,
        rows.clone(),
    )?;
    Ok(Variant {
        capsule,
        rows,
        audit: coarse_audit,
    })
}
#[derive(Debug, Serialize)]
struct Refinement {
    protocol: &'static str,
    verdict: &'static str,
    train_qualified: bool,
    new_only: Variant,
    pooled: Variant,
    train: Vec<Comparison>,
    challenge_holdout: Vec<Comparison>,
    old_familiar: Vec<Comparison>,
    old_novel: Vec<Comparison>,
    new_train_replay_starts: usize,
    challenge_holdout_starts: usize,
    retention_starts: usize,
}
fn new_wins(comparisons: &[Comparison]) -> TransferResult<usize> {
    let mut wins = BTreeSet::new();
    for (a, b) in comparisons
        .iter()
        .filter(|c| c.split == "challenge_train")
        .flat_map(|c| c.arms[2].cases.iter().zip(&c.arms[4].cases))
    {
        if strict_win(a, b)? {
            wins.insert(b.configuration_sha256.as_str());
        }
    }
    Ok(wins.len())
}

fn refine_study(
    table: &TablePolicy,
    first: &TablePolicy,
    first_capsule: &CapsuleV1,
    incumbent: &TablePolicy,
    prior: &super::Report,
    challenge_train: &[Cohort],
    allocations: &[Allocation],
    measured: &[Comparison],
) -> TransferResult<Refinement> {
    let (new_only, pooled) = {
        let inputs = CohortEvidence::new(&prior.cohorts, challenge_train)?;
        (
            refined(
                &inputs,
                false,
                first_capsule,
                &prior.aware.capsule,
                first,
                allocations,
            )?,
            refined(
                &inputs,
                true,
                first_capsule,
                &prior.aware.capsule,
                first,
                allocations,
            )?,
        )
    };
    let scratch = load(&new_only.capsule)?;
    let adapted = load(&pooled.capsule)?;
    let policies = [table, first, incumbent, &scratch, &adapted];
    let mut train_runs = vec![];
    for (i, c) in prior.cohorts.iter().chain(challenge_train).enumerate() {
        let receipts = measured
            .get(i)
            .and_then(|c| c.incumbent_receipts.as_ref())
            .ok_or("missing actual incumbent receipt for refinement")?;
        let mut t = train(c, Some(&receipts.episodes), &policies, first)?;
        t.release_receipts();
        train_runs.push(t);
    }
    let train_qualified = !pooled.rows.is_empty()
        && train_runs.iter().all(safe_pooled)
        && new_wins(&train_runs)? >= 2;
    for c in &mut train_runs {
        c.release_traces();
    }
    let (heldout, old_familiar_runs, old_novel_runs) = if train_qualified {
        (
            DOMAINS
                .iter()
                .map(|&d| {
                    evaluate(
                        d,
                        Split::ChallengeHoldout,
                        (HOLDOUT_END..HOLDOUT_END * 2).collect(),
                        &policies,
                        first,
                    )
                })
                .collect::<TransferResult<Vec<_>>>()?,
            DOMAINS
                .iter()
                .map(|&d| evaluate(d, Split::Train, old_familiar(d), &policies, first))
                .collect::<TransferResult<Vec<_>>>()?,
            DOMAINS
                .iter()
                .map(|&d| evaluate(d, Split::Holdout, old_novel(d), &policies, first))
                .collect::<TransferResult<Vec<_>>>()?,
        )
    } else {
        (vec![], vec![], vec![])
    };
    let verdict = if !train_qualified {
        "train_gate_failed"
    } else if heldout
        .iter()
        .chain(&old_familiar_runs)
        .chain(&old_novel_runs)
        .all(safe_pooled)
        && heldout
            .iter()
            .map(|c| c.pooled_vs_incumbent.as_ref().unwrap().resolution_wins)
            .sum::<usize>()
            >= 2
        && heldout
            .iter()
            .map(|c| c.pooled_vs_new_only.as_ref().unwrap().resolution_wins)
            .sum::<usize>()
            >= 2
    {
        "fixture_challenge_latency_signal"
    } else {
        "not_proven"
    };
    Ok(Refinement {
        protocol: REFINE_PROTOCOL,
        verdict,
        train_qualified,
        new_only,
        pooled,
        new_train_replay_starts: train_runs.iter().map(|c| c.ordinals.len() * 2).sum(),
        challenge_holdout_starts: heldout.iter().map(|c| c.ordinals.len() * 5).sum(),
        retention_starts: old_familiar_runs
            .iter()
            .chain(&old_novel_runs)
            .map(|c| c.ordinals.len() * 5)
            .sum(),
        train: train_runs,
        challenge_holdout: heldout,
        old_familiar: old_familiar_runs,
        old_novel: old_novel_runs,
    })
}
#[derive(Debug, Serialize)]
pub(in crate::skill_transfer) struct Report {
    schema: &'static str,
    protocol: &'static str,
    active_in_core: bool,
    auto_approved: bool,
    verdict: &'static str,
    train_qualified: bool,
    frozen_v16_relative_cost_signal: bool,
    additional_starts: usize,
    additional_starts_including_age: usize,
    additional_starts_including_coverage: usize,
    old_only_sha256: String,
    allocation: Vec<Allocation>,
    challenge_train: Vec<Cohort>,
    new_only: Variant,
    pooled: Variant,
    refinement: Option<Refinement>,
    repair_preflight: Option<repair::Report>,
    age_guard: Option<age::Report>,
    train: Vec<Comparison>,
    challenge_holdout: Vec<Comparison>,
    old_familiar: Vec<Comparison>,
    old_novel: Vec<Comparison>,
    reused_first_starts: usize,
    reused_second_forks: usize,
    reused_incumbent_starts: usize,
    new_first_starts: usize,
    new_table_starts: usize,
    new_fork_starts: usize,
    new_train_replay_starts: usize,
    challenge_holdout_starts: usize,
    retention_starts: usize,
}
pub(super) fn study(
    table_capsule: &CapsuleV1,
    first_capsule: &CapsuleV1,
    prior: &super::Report,
) -> TransferResult<Report> {
    let table = load(table_capsule)?;
    let first = load(first_capsule)?;
    let incumbent = load(&prior.aware.capsule)?;
    let allocation =
        crate::skill_transfer::fixtures::parallel::ordered_map(&DOMAINS, |&d| allocation(d))?;
    let mut challenge_train = allocation
        .iter()
        .map(|a| collect(a, &first, &table))
        .collect::<TransferResult<Vec<_>>>()?;
    let new_fork_starts = acquire(&mut challenge_train, &first)?;
    let (new_only, pooled) = {
        let inputs = CohortEvidence::new(&prior.cohorts, &challenge_train)?;
        (
            learned(
                &inputs,
                false,
                first_capsule,
                &prior.aware.capsule,
                &first,
                &allocation,
            )?,
            learned(
                &inputs,
                true,
                first_capsule,
                &prior.aware.capsule,
                &first,
                &allocation,
            )?,
        )
    };
    let scratch = load(&new_only.capsule)?;
    let adapted = load(&pooled.capsule)?;
    let policies = [&table, &first, &incumbent, &scratch, &adapted];
    let mut train_runs = vec![];
    let mut reused_incumbent_starts = 0;
    let mut new_train_replay_starts = 0;
    for c in prior.cohorts.iter().chain(&challenge_train) {
        let reused = if c.split == Split::Train {
            prior
                .train
                .iter()
                .find(|t| t.domain == c.label)
                .and_then(|t| t.candidate_receipts.as_ref())
                .map(|c| c.episodes.as_slice())
        } else {
            None
        };
        reused_incumbent_starts += reused.map_or(0, |r| r.len());
        new_train_replay_starts += c.cases.len() * (if reused.is_some() { 2 } else { 3 });
        train_runs.push(train(c, reused, &policies, &first)?);
    }
    let distinct_new_wins = new_wins(&train_runs)?;
    let train_qualified =
        !pooled.rows.is_empty() && train_runs.iter().all(safe_pooled) && distinct_new_wins >= 2;
    for c in &mut train_runs {
        c.release_traces();
    }
    let refinement = if !train_qualified {
        Some(refine_study(
            &table,
            &first,
            first_capsule,
            &incumbent,
            prior,
            &challenge_train,
            &allocation,
            &train_runs,
        )?)
    } else {
        None
    };
    let repair_preflight = refinement
        .as_ref()
        .map(|r| {
            repair::study(
                prior,
                &challenge_train,
                &train_runs,
                &first,
                &incumbent,
                &r.pooled,
            )
        })
        .transpose()?;
    let age_guard = if refinement.is_some() {
        Some(age::study(
            prior,
            &challenge_train,
            &train_runs,
            &table,
            &first,
            &incumbent,
        )?)
    } else {
        None
    };
    for c in &mut train_runs {
        c.release_receipts();
    }
    for c in &mut challenge_train {
        c.table = Vec::new();
        c.plans = Vec::new();
    }
    // A three-frozen-arm baseline is predeclared even if refitting fails; the
    // failed candidate is never run on challenge HOLDOUT. No panel can feed a
    // subsequent fit: only the explicit ChallengeTrain allocation is used.
    let active_policies = if train_qualified {
        &policies[..]
    } else {
        &policies[..3]
    };
    let challenge_holdout = DOMAINS
        .iter()
        .map(|&d| {
            evaluate(
                d,
                Split::ChallengeHoldout,
                (0..HOLDOUT_END).collect(),
                active_policies,
                &first,
            )
        })
        .collect::<TransferResult<Vec<_>>>()?;
    let (old_familiar, old_novel_runs) = if train_qualified {
        (
            DOMAINS
                .iter()
                .map(|&d| evaluate(d, Split::Train, old_familiar(d), active_policies, &first))
                .collect::<TransferResult<Vec<_>>>()?,
            DOMAINS
                .iter()
                .map(|&d| evaluate(d, Split::Holdout, old_novel(d), active_policies, &first))
                .collect::<TransferResult<Vec<_>>>()?,
        )
    } else {
        (vec![], vec![])
    };
    let verdict = if !train_qualified {
        "train_gate_failed"
    } else if challenge_holdout
        .iter()
        .chain(&old_familiar)
        .chain(&old_novel_runs)
        .all(safe_pooled)
        && challenge_holdout
            .iter()
            .map(|c| c.pooled_vs_incumbent.as_ref().unwrap().resolution_wins)
            .sum::<usize>()
            >= 2
        && challenge_holdout
            .iter()
            .map(|c| c.pooled_vs_new_only.as_ref().unwrap().resolution_wins)
            .sum::<usize>()
            >= 2
    {
        "fixture_challenge_resolution_signal"
    } else {
        "not_proven"
    };
    let frozen_v16_relative_cost_signal = challenge_holdout.iter().all(|c| {
        safe(&c.incumbent_vs_first)
            && c.cost_incumbent_vs_first.pareto_regressions == 0
            && c.cost_incumbent_vs_first
                .all_start_savings
                .iter()
                .all(|&x| x >= 0)
    }) && challenge_holdout
        .iter()
        .map(|c| c.cost_incumbent_vs_first.pareto_wins)
        .sum::<usize>()
        >= 2;
    let additional_starts = challenge_train
        .iter()
        .map(|c| c.cases.len() * 2)
        .sum::<usize>()
        + new_fork_starts
        + new_train_replay_starts
        + challenge_holdout
            .iter()
            .map(|c| c.ordinals.len() * c.arms.len())
            .sum::<usize>()
        + old_familiar
            .iter()
            .chain(&old_novel_runs)
            .map(|c| c.ordinals.len() * c.arms.len())
            .sum::<usize>()
        + refinement.as_ref().map_or(0, |r| {
            r.new_train_replay_starts + r.challenge_holdout_starts + r.retention_starts
        });
    Ok(Report {
        schema: "reflexcore.transfer.challenge-transfer-study.v1",
        protocol: PROTOCOL,
        active_in_core: false,
        auto_approved: false,
        verdict,
        train_qualified,
        frozen_v16_relative_cost_signal,
        additional_starts,
        additional_starts_including_age: additional_starts
            + age_guard.as_ref().map_or(0, age::Report::actual_starts),
        additional_starts_including_coverage: additional_starts
            + age_guard
                .as_ref()
                .map_or(0, |r| r.actual_starts() + r.coverage_starts()),
        old_only_sha256: prior.aware.capsule.digest()?,
        allocation,
        reused_first_starts: prior.cohorts.iter().map(|c| c.cases.len()).sum(),
        reused_second_forks: prior
            .cohorts
            .iter()
            .flat_map(|c| &c.cases)
            .map(|c| c.branches.len())
            .sum(),
        reused_incumbent_starts,
        new_first_starts: challenge_train.iter().map(|c| c.cases.len()).sum(),
        new_table_starts: challenge_train.iter().map(|c| c.cases.len()).sum(),
        new_fork_starts,
        new_train_replay_starts,
        challenge_holdout_starts: challenge_holdout
            .iter()
            .map(|c| c.ordinals.len() * c.arms.len())
            .sum(),
        retention_starts: old_familiar
            .iter()
            .chain(&old_novel_runs)
            .map(|c| c.ordinals.len() * c.arms.len())
            .sum(),
        challenge_train,
        new_only,
        pooled,
        refinement,
        repair_preflight,
        age_guard,
        train: train_runs,
        challenge_holdout,
        old_familiar,
        old_novel: old_novel_runs,
    })
}
