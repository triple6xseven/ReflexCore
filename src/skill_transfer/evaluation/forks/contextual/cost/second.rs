//! Measure a genuine second correction on the complete actual v14 prefix.
//! Every alternate trajectory is a new owned reset, never a composed fork.
use super::*;
use crate::skill_transfer::policy::second_step as backend2;
use crate::skill_transfer::policy::TablePolicy;
pub(in crate::skill_transfer) mod challenge;
const PROTOCOL:&str="v16 second correction: exact actual v14 first-only TRAIN receipts from v15 plus new J80..95 S/T112..127 excluding family5; full legal non-Stop sibling inventory strictly after genuine first deviation, at all sites, budget preflight; actual first prefix and frozen v14 continuation; exact current class/read budget with observed first action/response or erased control; per-config worst, sticky loss/censor/cost/sibling veto, >=2 strict configs, unique qualified alternative, one additional deviation; fresh frozen panels only after full TRAIN replay";
const MAX_BRANCH_STARTS: usize = 2048;
#[derive(Debug, Serialize)]
struct Cohort {
    #[serde(skip)]
    domain: Domain,
    #[serde(skip)]
    split: Split,
    label: &'static str,
    cases: Vec<Case>,
    #[serde(skip)]
    table: Vec<EpisodeV1>,
    table_corpus_sha256: String,
    fork_plan_sha256: String,
    reused: usize,
    new_baselines: usize,
    actual_first: usize,
    eligible_sites: usize,
    #[serde(skip)]
    plans: Vec<Vec<ForkSpec>>,
}
fn label(d: Domain) -> &'static str {
    match d {
        Domain::Journal => "journal",
        Domain::Source => "source",
        Domain::Target => "target",
    }
}
fn start(d: Domain) -> u16 {
    if d == Domain::Journal {
        80
    } else {
        112
    }
}
fn reserved(begin: u16) -> Vec<u16> {
    (begin..begin + 16).filter(|i| i % 8 != 5).collect()
}
fn prior(d: Domain, end: u16) -> BTreeSet<String> {
    (0..end)
        .map(|i| fixture_config_id(d, Split::Train, i))
        .chain((0..240).map(|i| fixture_config_id(d, Split::Holdout, i)))
        .collect()
}
fn check(
    d: Domain,
    split: Split,
    ord: &[u16],
    prior: &BTreeSet<String>,
) -> TransferResult<BTreeSet<String>> {
    let ids: BTreeSet<_> = ord
        .iter()
        .map(|&i| fixture_config_id(d, split, i))
        .collect();
    if ids.len() != ord.len() || !ids.is_disjoint(prior) {
        return Err("second correction allocation overlap".into());
    }
    Ok(ids)
}
fn novel(d: Domain) -> Vec<u16> {
    (240..if d == Domain::Journal { 272 } else { 256 })
        .filter(|i| d == Domain::Journal || i % 8 != 5)
        .collect()
}
fn prepare(
    d: Domain,
    first: &TablePolicy,
    table: &TablePolicy,
    p: &super::permission::Report,
) -> TransferResult<Cohort> {
    let (ord, episodes) = p.measured_first_training(d)?;
    let old_table = p.table_cases(d)?;
    if ord.len() != episodes.len() || ord.len() != old_table.len() {
        return Err("second correction source alignment".into());
    }
    let begin = start(d);
    let added = reserved(begin);
    let mut used = prior(d, begin);
    used.extend(check(d, Split::Train, &added, &used)?);
    used.extend(check(d, Split::Train, &reserved(begin + 16), &used)?);
    check(d, Split::Holdout, &novel(d), &used)?;
    let mut cases = vec![];
    let mut tables = vec![];
    let mut plans = vec![];
    let mut actual_first = 0;
    let mut eligible_sites = 0;
    for (i, &case) in ord.iter().chain(&added).enumerate() {
        let (base, t) = if i < ord.len() {
            if old_table[i].case != case {
                return Err("second control identity mismatch".into());
            }
            (episodes[i].clone(), old_table[i].baseline.clone())
        } else {
            (
                run_episode(d, Split::Train, case, first)?,
                run_episode(d, Split::Train, case, table)?,
            )
        };
        validate_base_for_domain(d, first, case, &base)?;
        validate_base_for_domain(d, table, case, &t)?;
        if base.decisions.len() > MAX_SITES {
            return Err("second correction baseline exceeds bound".into());
        }
        let mut count = 0;
        for (index, decision) in base.decisions.iter().enumerate() {
            let input = PolicyInput::new(&decision.observation, &base.decisions[..index])?;
            if decision.intent != table.propose_history(input) {
                count += 1;
            }
        }
        if count > 1 {
            return Err("v14 produced more than one actual first correction".into());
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
            case_id: fixture_case_id(d, Split::Train, case),
            configuration_sha256: fixture_config_id(d, Split::Train, case),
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
        split: Split::Train,
        label: label(d),
        cases,
        table: tables,
        table_corpus_sha256,
        fork_plan_sha256,
        reused: ord.len(),
        new_baselines: added.len(),
        actual_first,
        eligible_sites,
        plans,
    })
}
fn acquire(cohorts: &mut [Cohort], first: &TablePolicy) -> TransferResult<usize> {
    let n = cohorts
        .iter()
        .flat_map(|c| &c.plans)
        .map(Vec::len)
        .sum::<usize>();
    if n > MAX_BRANCH_STARTS {
        return Err("second correction allocation exceeds predeclared fork budget".into());
    }
    let tasks = cohorts
        .iter()
        .enumerate()
        .flat_map(|(a, c)| {
            c.plans
                .iter()
                .enumerate()
                .flat_map(move |(b, plan)| plan.iter().map(move |&spec| (a, b, spec)))
        })
        .collect::<Vec<_>>();
    let receipts =
        crate::skill_transfer::fixtures::parallel::ordered_map(&tasks, |&(a, b, spec)| {
            let c = &cohorts[a];
            let case = &c.cases[b];
            run_fork_for_domain_split(c.domain, c.split, first, case.case, &case.baseline, spec)
        })?;
    for ((a, b, _), receipt) in tasks.into_iter().zip(receipts) {
        cohorts[a].cases[b].branches.push(receipt);
    }
    for cohort in cohorts.iter_mut() {
        for (c, plan) in cohort.cases.iter().zip(&cohort.plans) {
            if c.branches.len() != plan.len() {
                return Err("missing second fork inventory".into());
            }
        }
        cohort.plans = Vec::new();
    }
    Ok(n)
}
#[derive(Serialize, Debug)]
struct Audit {
    row: backend2::Row,
    qualified: bool,
    selected: bool,
}
fn intent_order(i: Intent) -> u8 {
    match i {
        Intent::Wait => 0,
        Intent::Reobserve => 1,
        Intent::AlternateCheck => 2,
        Intent::Stop => 3,
    }
}
fn infer<'a>(
    cohorts: impl IntoIterator<Item = &'a Cohort>,
    first: &TablePolicy,
    mode: backend2::Mode,
) -> TransferResult<(Vec<Audit>, Vec<backend2::Row>)> {
    let mut groups: BTreeMap<(backend2::Key, u8), (Intent, BTreeMap<String, Accumulator>)> =
        BTreeMap::new();
    let mut known = BTreeMap::new();
    for cohort in cohorts {
        for (c, t) in cohort.cases.iter().zip(&cohort.table) {
            for e in std::iter::once(t)
                .chain(std::iter::once(&c.baseline))
                .chain(c.branches.iter().map(|b| &b.episode))
            {
                if eligible(e)
                    && known
                        .insert(c.configuration_sha256.clone(), e.terminal)
                        .is_some_and(|o| o != e.terminal)
                {
                    return Err("conflicting actual second correction verification".into());
                }
            }
            // Every applicable measured visit, including shadowed sites.
            for branch in &c.branches {
                let d = &c.baseline.decisions[branch.spec.index];
                let input =
                    PolicyInput::new(&d.observation, &c.baseline.decisions[..branch.spec.index])?;
                let key = backend2::key(first, input, mode)
                    .ok_or("measured second fork outside arming predicate")?;
                let alt = branch.spec.alternative;
                let cost_veto = eligible(&c.baseline)
                    && eligible(&branch.episode)
                    && savings(&c.baseline.decisions, &branch.episode.decisions)
                        .iter()
                        .any(|&v| v < 0);
                let sibling = c.branches.iter().any(|b| {
                    b.spec.index == branch.spec.index
                        && b.spec != branch.spec
                        && dominates(&b.episode, &branch.episode)
                });
                groups
                    .entry((key, intent_order(alt)))
                    .or_insert_with(|| (alt, BTreeMap::new()))
                    .1
                    .entry(c.configuration_sha256.clone())
                    .or_default()
                    .observe(&c.baseline, &branch.episode, cost_veto || sibling)?;
            }
        }
    }
    let mut audit = vec![];
    let mut winners: BTreeMap<backend2::Key, usize> = BTreeMap::new();
    for ((key, _), (alternative, group)) in groups {
        let row = backend2::Row {
            key,
            alternative,
            support: group.into_iter().map(|(id, a)| a.finish(id)).collect(),
        };
        let qualified = backend2::qualifies(&row).is_some();
        if qualified {
            *winners.entry(key).or_default() += 1;
        }
        audit.push(Audit {
            row,
            qualified,
            selected: false,
        });
    }
    let mut rows = vec![];
    for a in &mut audit {
        a.selected = a.qualified && winners[&a.row.key] == 1;
        if a.selected {
            rows.push(a.row.clone());
        }
    }
    Ok((audit, rows))
}
#[derive(Serialize, Debug)]
struct Variant {
    capsule: CapsuleV1,
    rows: Vec<backend2::Row>,
    audit: Vec<Audit>,
}
fn variant(
    cohorts: &CompactJson<'_, [Cohort]>,
    parent: &CapsuleV1,
    first: &TablePolicy,
    mode: backend2::Mode,
) -> TransferResult<Variant> {
    let (audit, rows) = infer(cohorts.value(), first, mode)?;
    let parent_digest = parent.digest()?;
    let evidence = canonical_tuple_digest(
        "reflexcore.transfer.second-correction-evidence.v1",
        &[
            TupleField::Value(CompactJson::new(&PROTOCOL)?.part()),
            TupleField::Value(CompactJson::new(&parent_digest)?.part()),
            TupleField::Value(CompactJson::new(&mode)?.part()),
            TupleField::Value(cohorts.part()),
            TupleField::Value(CompactJson::new(&audit)?.part()),
        ],
    )?;
    let capsule = backend2::build(parent, &evidence, mode, rows.clone())?;
    Ok(Variant {
        capsule,
        rows,
        audit,
    })
}
fn expected<'a>(
    c: &'a Case,
    first: &TablePolicy,
    candidate: &dyn Policy,
) -> TransferResult<&'a EpisodeV1> {
    for (i, d) in c.baseline.decisions.iter().enumerate() {
        let input = PolicyInput::new(&d.observation, &c.baseline.decisions[..i])?;
        let alt = candidate.propose_history(input);
        if alt != d.intent {
            if backend2::first(first, input).is_none() {
                return Err("second policy changed actual first prefix".into());
            }
            return c
                .branches
                .iter()
                .find(|b| b.spec.index == i && b.spec.alternative == alt)
                .map(|b| &b.episode)
                .ok_or_else(|| "selected unmeasured second fork".into());
        }
    }
    Ok(&c.baseline)
}
#[derive(Serialize, Debug)]
struct Trial {
    #[serde(skip)]
    candidate_receipts: Option<CorpusV1>,
    domain: &'static str,
    panel: Panel,
    vs_first: Paired,
    vs_table: Paired,
    vs_erased: Paired,
    vs_positive: Option<Paired>,
    cost_vs_first: MatchedEfficiency,
    actual_second_starts: usize,
    erased_second_starts: usize,
}
fn verify_second(first: &TablePolicy, baseline: &Arm, candidate: &Arm) -> TransferResult<usize> {
    // Verify actual evaluated histories as well as counterfactual TRAIN
    // branches. No observed divergence is allowed before authentic first,
    // and after the second every subsequent choice must match frozen v14.
    paired(candidate, baseline)?;
    let mut used = 0;
    for (a, b) in baseline.cases.iter().zip(&candidate.cases) {
        if a.interventions != 0 || b.interventions != 0 {
            return Err(
                "intervened second correction cannot supply genuine action evidence".into(),
            );
        }
        let mut extra = None;
        let (a_trace, b_trace) = (a.trace()?, b.trace()?);
        for (i, d) in b_trace.iter().enumerate() {
            let input = PolicyInput::new(&d.observation, &b_trace[..i])?;
            if first.propose_history(input) != d.intent {
                if extra.is_some()
                    || d.intent == Intent::Stop
                    || backend2::first(first, input).is_none()
                    || a_trace
                        .get(i)
                        .is_none_or(|x| x.observation != d.observation)
                    || a_trace[..i] != b_trace[..i]
                {
                    return Err(
                        "second correction changed first prefix or attempted a third".into(),
                    );
                }
                extra = Some(i);
            }
        }
        if extra.is_some() {
            used += 1;
        } else if a_trace != b_trace || a.outcome != b.outcome || a.interventions != b.interventions
        {
            return Err("unchanged second correction did not reproduce first-only reset".into());
        }
    }
    Ok(used)
}
fn compare(d: Domain, panel: Panel, first: &TablePolicy) -> TransferResult<Trial> {
    super::permission::verify_outcomes(
        panel
            .arms
            .iter()
            .flat_map(|a| a.cases.iter())
            .filter(|c| c.autonomous_resolution())
            .map(|c| (c.configuration_sha256.as_str(), c.outcome)),
    )?;
    let a = &panel.arms;
    let last = a.len() - 1;
    Ok(Trial {
        candidate_receipts: None,
        domain: label(d),
        vs_first: paired(&a[last], &a[1])?,
        vs_table: paired(&a[last], &a[0])?,
        vs_erased: paired(&a[last], &a[last - 1])?,
        vs_positive: if a.len() == 5 {
            Some(paired(&a[last], &a[2])?)
        } else {
            None
        },
        cost_vs_first: efficiency(&a[last], &a[1])?,
        actual_second_starts: verify_second(first, &a[1], &a[last])?,
        erased_second_starts: verify_second(first, &a[1], &a[last - 1])?,
        panel,
    })
}
fn train(
    c: &Cohort,
    table: &TablePolicy,
    first: &TablePolicy,
    erased: &TablePolicy,
    new: &TablePolicy,
) -> TransferResult<Trial> {
    let ord = c.cases.iter().map(|c| c.case).collect::<Vec<_>>();
    let d = c.domain;
    let mut arms = vec![];
    let mut candidate_receipts = None;
    for (i, p) in [table, first, erased, new].into_iter().enumerate() {
        let cases = c.cases.iter().zip(&c.table).collect::<Vec<_>>();
        let episodes =
            crate::skill_transfer::fixtures::parallel::ordered_map(&cases, |&(case, t)| {
                let actual = match i {
                    0 => t.clone(),
                    1 => case.baseline.clone(),
                    _ => run_episode(d, Split::Train, case.case, p)?,
                };
                if i >= 2 {
                    let e = expected(case, first, p)?;
                    if actual.decisions != e.decisions
                        || actual.terminal != e.terminal
                        || actual.interventions != e.interventions
                    {
                        return Err(
                            "second correction actual replay differs from measured branch".into(),
                        );
                    }
                }
                Ok(actual)
            })?;
        let (arm, corpus) =
            Arm::from_owned_episodes(episodes, d, Split::Train, &p.revision(), &ord)?;
        arms.push(arm);
        if i == 3 {
            candidate_receipts = Some(corpus);
        }
    }
    let mut trial = compare(
        d,
        Panel {
            manifest_sha256: canonical_digest("reflexcore.transfer.second-train.v1", &c.cases)?,
            ordinals: ord,
            arms,
        },
        first,
    )?;
    trial.candidate_receipts = candidate_receipts;
    Ok(trial)
}
fn fresh(
    d: Domain,
    policies: &[&(dyn Policy + Sync)],
    first: &TablePolicy,
    same_family: bool,
) -> TransferResult<Trial> {
    let begin = start(d) + 16;
    let mut seen = prior(d, begin);
    if same_family {
        let ord = reserved(begin);
        check(d, Split::Train, &ord, &seen)?;
        let arms = policies
            .iter()
            .map(|p| {
                let episodes =
                    crate::skill_transfer::fixtures::parallel::ordered_map(&ord, |&i| {
                        run_episode(d, Split::Train, i, *p)
                    })?;
                Arm::from_episodes(episodes, d, Split::Train, &p.revision(), &ord)
            })
            .collect::<TransferResult<Vec<_>>>()?;
        compare(
            d,
            Panel {
                manifest_sha256: canonical_digest(
                    "reflexcore.transfer.second-reserved.v1",
                    &ord.iter()
                        .map(|&i| {
                            (
                                i,
                                fixture_case_id(d, Split::Train, i),
                                fixture_config_id(d, Split::Train, i),
                            )
                        })
                        .collect::<Vec<_>>(),
                )?,
                ordinals: ord,
                arms,
            },
            first,
        )
    } else {
        seen.extend(
            reserved(begin)
                .iter()
                .map(|&i| fixture_config_id(d, Split::Train, i)),
        );
        compare(d, panel(d, novel(d), policies, &seen)?, first)
    }
}
fn strict_win(a: &CaseScore, b: &CaseScore) -> TransferResult<bool> {
    let (a_trace, b_trace) = (a.trace()?, b.trace()?);
    let v = savings(a_trace, b_trace);
    Ok(b.autonomous_resolution()
        && (!a.autonomous_resolution() || v.iter().all(|&x| x >= 0) && v.iter().any(|&x| x > 0)))
}
fn safe_first(t: &Trial) -> bool {
    safe(&t.vs_first)
        && t.cost_vs_first.pareto_regressions == 0
        && t.panel.arms.last().unwrap().totals.interventions == 0
}
#[derive(Debug, Serialize)]
pub(in crate::skill_transfer) struct Report {
    schema: &'static str,
    protocol: &'static str,
    active_in_core: bool,
    auto_approved: bool,
    verdict: &'static str,
    train_qualified: bool,
    same_family_relative_resolution_signal: bool,
    reused_first_starts: usize,
    new_first_starts: usize,
    new_table_starts: usize,
    branch_starts: usize,
    train_replay_starts: usize,
    heldout_starts: usize,
    same_family_starts: usize,
    distinct_train_configs: usize,
    cohorts: Vec<Cohort>,
    aware: Variant,
    erased: Variant,
    train: Vec<Trial>,
    heldout: Vec<Trial>,
    same_family: Vec<Trial>,
}
impl Report {
    pub(super) fn release_scratch(&mut self) {
        for c in &mut self.cohorts {
            c.table = Vec::new();
            c.plans = Vec::new();
        }
        for t in &mut self.train {
            t.candidate_receipts = None;
        }
    }
}
pub(super) fn challenge_study(
    table: &CapsuleV1,
    first: &CapsuleV1,
    previous: &Report,
) -> TransferResult<challenge::Report> {
    challenge::study(table, first, previous)
}
pub(super) fn study(
    table_capsule: &CapsuleV1,
    first_capsule: &CapsuleV1,
    previous: &super::permission::Report,
) -> TransferResult<Report> {
    let table = load(table_capsule)?;
    let first = load(first_capsule)?;
    let domains = [Domain::Journal, Domain::Source, Domain::Target];
    let mut cohorts = domains
        .iter()
        .map(|&d| prepare(d, &first, &table, previous))
        .collect::<TransferResult<Vec<_>>>()?;
    let branch_starts = acquire(&mut cohorts, &first)?;
    let (aware, erased) = {
        let shared = CompactJson::new(cohorts.as_slice())?;
        (
            variant(
                &shared,
                first_capsule,
                &first,
                backend2::Mode::FirstResponse,
            )?,
            variant(&shared, first_capsule, &first, backend2::Mode::Erased)?,
        )
    };
    let new = load(&aware.capsule)?;
    let control = load(&erased.capsule)?;
    let mut train = if aware.rows.is_empty() && erased.rows.is_empty() {
        vec![]
    } else {
        cohorts
            .iter()
            .map(|c| train(c, &table, &first, &control, &new))
            .collect::<TransferResult<Vec<_>>>()?
    };
    // Preserve first-only independently verified outcomes, and no matched
    // cost regressions; preserve table and erased-control verification too.
    // Distinct effective configurations, not repeated receipts, count wins.
    // Inherited v14 losses cannot be disguised as improvement.
    let mut wins = BTreeSet::new();
    for (a, b) in train
        .iter()
        .flat_map(|t| t.panel.arms[1].cases.iter().zip(&t.panel.arms[3].cases))
    {
        if strict_win(a, b)? {
            wins.insert(b.configuration_sha256.as_str());
        }
    }
    let distinct_wins = wins.len();
    drop(wins);
    let train_qualified = !aware.rows.is_empty()
        && train
            .iter()
            .all(|t| safe_first(t) && safe(&t.vs_table) && safe(&t.vs_erased))
        && distinct_wins >= 2;
    let prior_positive = load(previous.positive_capsule())?;
    let policies: [&(dyn Policy + Sync); 5] = [&table, &first, &prior_positive, &control, &new];
    for t in &mut train {
        t.panel.release_traces();
    }
    let (mut heldout, mut same_family) = if train_qualified {
        (
            domains
                .iter()
                .map(|&d| fresh(d, &policies, &first, false))
                .collect::<TransferResult<Vec<_>>>()?,
            domains
                .iter()
                .map(|&d| fresh(d, &policies, &first, true))
                .collect::<TransferResult<Vec<_>>>()?,
        )
    } else {
        (vec![], vec![])
    };
    let verdict = if !train_qualified {
        "train_gate_failed"
    } else if heldout.iter().chain(&same_family).all(|t| {
        safe_first(t)
            && safe(&t.vs_table)
            && safe(&t.vs_erased)
            && t.vs_positive.as_ref().is_some_and(safe)
    }) && heldout
        .iter()
        .map(|t| t.vs_first.resolution_wins)
        .sum::<usize>()
        >= 2
        && heldout
            .iter()
            .map(|t| t.vs_erased.resolution_wins)
            .sum::<usize>()
            >= 2
    {
        "fixture_second_correction_resolution_signal"
    } else {
        "not_proven"
    };
    let family_signal = train_qualified
        && same_family.iter().all(|t| {
            safe_first(t)
                && safe(&t.vs_table)
                && safe(&t.vs_erased)
                && t.vs_positive.as_ref().is_some_and(safe)
        })
        && same_family
            .iter()
            .map(|t| t.vs_first.resolution_wins)
            .sum::<usize>()
            >= 2
        && same_family
            .iter()
            .map(|t| t.vs_erased.resolution_wins)
            .sum::<usize>()
            >= 2;
    for t in heldout.iter_mut().chain(&mut same_family) {
        t.panel.release_traces();
    }
    Ok(Report {
        schema: "reflexcore.transfer.second-correction-study.v1",
        protocol: PROTOCOL,
        active_in_core: false,
        auto_approved: false,
        verdict,
        train_qualified,
        same_family_relative_resolution_signal: family_signal,
        reused_first_starts: cohorts.iter().map(|c| c.reused).sum(),
        new_first_starts: cohorts.iter().map(|c| c.new_baselines).sum(),
        new_table_starts: cohorts.iter().map(|c| c.new_baselines).sum(),
        branch_starts,
        train_replay_starts: train.iter().map(|t| t.panel.ordinals.len() * 2).sum(),
        heldout_starts: heldout.iter().map(|t| t.panel.ordinals.len() * 5).sum(),
        same_family_starts: same_family.iter().map(|t| t.panel.ordinals.len() * 5).sum(),
        distinct_train_configs: cohorts
            .iter()
            .flat_map(|c| c.cases.iter().map(|c| &c.configuration_sha256))
            .collect::<BTreeSet<_>>()
            .len(),
        cohorts,
        aware,
        erased,
        train,
        heldout,
        same_family,
    })
}
