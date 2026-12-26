//! TRAIN-only finite counterfactual repair preflight. Existing actual fork
//! receipts are projections, never fabricated candidate executions.
use super::*;

const PROTOCOL: &str = "repair preflight v1: group by coarse second key; independently drop, keep v16 or use complete qualified v17 latency group, deduplicate identical behavior; enumerate every bounded assignment; predict earliest legal measured second fork; require exact table/first/incumbent verified retention, no matched incumbent cost regression, no intervention, unchanged unresolved trace unless genuinely resolved, >=2 distinct strict challenge TRAIN wins; never inspect heldout; physical replay required before any candidate claim";
const MAX_ASSIGNMENTS: usize = 4096;

#[derive(Debug)]
struct Group {
    key: backend2::Key,
    variants: Vec<Vec<backend2::Row>>,
}
fn same_rows(a: &[backend2::Row], b: &[backend2::Row]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(x, y)| x.key == y.key && x.alternative == y.alternative)
}
fn groups(old: &[backend2::Row], refined: &[backend2::Row]) -> TransferResult<Vec<Group>> {
    let mut keys = BTreeSet::new();
    keys.extend(old.iter().chain(refined).map(|r| r.key.coarse()));
    let mut result = Vec::new();
    for key in keys {
        let v16 = old
            .iter()
            .filter(|r| r.key.coarse() == key)
            .cloned()
            .collect::<Vec<_>>();
        let v17 = refined
            .iter()
            .filter(|r| r.key.coarse() == key)
            .cloned()
            .collect::<Vec<_>>();
        let mut variants = vec![vec![]];
        if !v16.is_empty() {
            variants.push(v16);
        }
        if !v17.is_empty() && !variants.iter().any(|rows| same_rows(rows, &v17)) {
            variants.push(v17);
        }
        result.push(Group { key, variants });
    }
    Ok(result)
}
#[derive(Clone, Copy)]
struct Choice<'a> {
    index: usize,
    episode: &'a EpisodeV1,
}
struct Projection<'a> {
    cohort: &'a Cohort,
    case: &'a Case,
    table: &'a EpisodeV1,
    incumbent: &'a EpisodeV1,
    choices: Vec<Vec<Option<Choice<'a>>>>,
}
impl<'a> Projection<'a> {
    fn new(
        cohort: &'a Cohort,
        case: &'a Case,
        table: &'a EpisodeV1,
        incumbent: &'a EpisodeV1,
        first: &TablePolicy,
        groups: &[Group],
    ) -> TransferResult<Self> {
        // Acquisition already validated every actual receipt; recheck the
        // complete ordered inventory after its transient plan was released.
        let mut plan = vec![];
        for spec in plan_sites(&case.baseline, MAX_SITES) {
            let input = PolicyInput::new(
                &case.baseline.decisions[spec.index].observation,
                &case.baseline.decisions[..spec.index],
            )?;
            if backend2::key(first, input, backend2::Mode::FirstResponse).is_some() {
                plan.push(spec);
            }
        }
        if plan.len() != case.branches.len()
            || plan.iter().zip(&case.branches).any(|(s, b)| *s != b.spec)
        {
            return Err("repair preflight incomplete measured sibling inventory".into());
        }
        let mut choices = groups
            .iter()
            .map(|g| vec![None; g.variants.len()])
            .collect::<Vec<_>>();
        for (index, d) in case.baseline.decisions.iter().enumerate() {
            let input = PolicyInput::new(&d.observation, &case.baseline.decisions[..index])?;
            let Some(key) = backend2::key(first, input, backend2::Mode::FirstResponseLatency)
            else {
                continue;
            };
            let Ok(group) = groups.binary_search_by_key(&key.coarse(), |g| g.key) else {
                continue;
            };
            for (slot, rows) in groups[group].variants.iter().enumerate() {
                if choices[group][slot].is_some() {
                    continue;
                }
                let row = rows
                    .iter()
                    .find(|r| r.key == key)
                    .or_else(|| rows.iter().find(|r| r.key == key.coarse()));
                let Some(row) = row else {
                    continue;
                };
                if row.alternative == d.intent || !d.observation.permits(row.alternative) {
                    return Err("repair preflight unpermitted selected row".into());
                }
                let measured = case
                    .branches
                    .iter()
                    .find(|b| b.spec.index == index && b.spec.alternative == row.alternative)
                    .ok_or("repair preflight selected unmeasured sibling")?;
                choices[group][slot] = Some(Choice {
                    index,
                    episode: &measured.episode,
                });
            }
        }
        Ok(Self {
            cohort,
            case,
            table,
            incumbent,
            choices,
        })
    }
    fn predict(&self, assignment: &[usize]) -> TransferResult<&'a EpisodeV1> {
        if assignment.len() != self.choices.len() {
            return Err("repair preflight assignment length".into());
        }
        let mut earliest: Option<Choice<'a>> = None;
        for (choices, &slot) in self.choices.iter().zip(assignment) {
            let c = choices.get(slot).ok_or("repair preflight choice index")?;
            if let Some(c) = c {
                if earliest.is_some_and(|e| e.index == c.index) {
                    return Err("repair preflight overlapping coarse groups".into());
                }
                if earliest.is_none_or(|e| c.index < e.index) {
                    earliest = Some(*c);
                }
            }
        }
        Ok(earliest.map_or(&self.case.baseline, |c| c.episode))
    }
}
fn same_trace(a: &EpisodeV1, b: &EpisodeV1) -> bool {
    a.decisions == b.decisions && a.terminal == b.terminal && a.interventions == b.interventions
}
fn lost(baseline: &EpisodeV1, predicted: &EpisodeV1) -> bool {
    eligible(baseline) && (!eligible(predicted) || baseline.terminal != predicted.terminal)
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
struct Score {
    losses_table: usize,
    losses_first: usize,
    losses_incumbent: usize,
    cost_regressions_incumbent: usize,
    unresolved_changes: usize,
    intervened: usize,
    strict_challenge_configs: usize,
    strict_all_configs: usize,
    changed_cases: usize,
}
impl Score {
    fn incumbent_safe(&self) -> bool {
        self.losses_incumbent == 0
            && self.cost_regressions_incumbent == 0
            && self.unresolved_changes == 0
            && self.intervened == 0
    }
    fn safe(&self) -> bool {
        self.incumbent_safe() && self.losses_first == 0 && self.losses_table == 0
    }
    fn penalty(&self) -> usize {
        self.losses_table
            + self.losses_first
            + self.losses_incumbent
            + self.cost_regressions_incumbent
            + self.unresolved_changes
            + self.intervened
    }
}
#[derive(Debug, Serialize)]
struct Issue {
    domain: &'static str,
    split: &'static str,
    case: u16,
    configuration_sha256: String,
    predicted_measured_episode_id: String,
    incumbent_episode_id: String,
    predicted: Outcome,
    incumbent: Outcome,
    lost_table: bool,
    lost_first: bool,
    lost_incumbent: bool,
    cost_regression: bool,
    unresolved_changed: bool,
    savings_vs_incumbent: [i32; 3],
}
// One shared definition of per-case admissibility, used by both exhaustive
// selection and the independently enumerated minimal conflict certificate.
struct Assessment {
    table_loss: bool,
    first_loss: bool,
    incumbent_loss: bool,
    cost_regression: bool,
    unresolved_change: bool,
    intervened: bool,
    changed: bool,
    win: bool,
    savings: [i32; 3],
}
impl Assessment {
    fn new(p: &Projection<'_>, e: &EpisodeV1) -> Self {
        let b = p.incumbent;
        let v = savings(&b.decisions, &e.decisions);
        let old_resolved = eligible(b);
        let new_resolved = eligible(e);
        let matched = old_resolved && new_resolved && b.terminal == e.terminal;
        let changed = !same_trace(b, e);
        Self {
            table_loss: lost(p.table, e),
            first_loss: lost(&p.case.baseline, e),
            incumbent_loss: lost(b, e),
            cost_regression: matched && v.iter().any(|&v| v < 0),
            unresolved_change: !old_resolved && !new_resolved && changed,
            intervened: e.interventions != 0,
            changed,
            win: new_resolved
                && (!old_resolved
                    || (matched && v.iter().all(|&x| x >= 0) && v.iter().any(|&x| x > 0))),
            savings: v,
        }
    }
    fn safe(&self) -> bool {
        !(self.table_loss
            || self.first_loss
            || self.incumbent_loss
            || self.cost_regression
            || self.unresolved_change
            || self.intervened)
    }
    fn issue(&self, p: &Projection<'_>, e: &EpisodeV1) -> Issue {
        Issue {
            domain: p.cohort.label,
            split: split_label(p.cohort.split),
            case: p.case.case,
            configuration_sha256: p.case.configuration_sha256.clone(),
            predicted_measured_episode_id: e.episode_id.clone(),
            incumbent_episode_id: p.incumbent.episode_id.clone(),
            predicted: e.terminal,
            incumbent: p.incumbent.terminal,
            lost_table: self.table_loss,
            lost_first: self.first_loss,
            lost_incumbent: self.incumbent_loss,
            cost_regression: self.cost_regression,
            unresolved_changed: self.unresolved_change,
            savings_vs_incumbent: self.savings,
        }
    }
}
fn assignment(mut ordinal: usize, groups: &[Group]) -> Vec<usize> {
    groups
        .iter()
        .map(|g| {
            let i = ordinal % g.variants.len();
            ordinal /= g.variants.len();
            i
        })
        .collect()
}
#[derive(Debug, Serialize)]
struct ConflictCase {
    domain: &'static str,
    split: &'static str,
    case: u16,
    configuration_sha256: String,
    admissible_assignments: usize,
}
#[derive(Debug, Serialize)]
struct GroupConflict {
    coarse_key: backend2::Key,
    left_options: Vec<usize>,
    right_options: Vec<usize>,
}
#[derive(Debug, Serialize)]
struct Conflict {
    left: ConflictCase,
    right: ConflictCase,
    shared_admissible_assignments: usize,
    disjoint_group_options: Vec<GroupConflict>,
}
fn minimal_pair(
    cases: &[Projection<'_>],
    groups: &[Group],
    total: usize,
) -> TransferResult<Option<Conflict>> {
    // At most MAX_ASSIGNMENTS * bounded TRAIN cases, represented as bitsets.
    // Every bit uses the exact same per-case constraints as the global gate.
    let mut allowed = vec![vec![0u64; total.div_ceil(64)]; cases.len()];
    for n in 0..total {
        let mask = assignment(n, groups);
        for (i, p) in cases.iter().enumerate() {
            if Assessment::new(p, p.predict(&mask)?).safe() {
                allowed[i][n / 64] |= 1u64 << (n % 64);
            }
        }
    }
    let counts = allowed
        .iter()
        .map(|a| a.iter().map(|x| x.count_ones() as usize).sum::<usize>())
        .collect::<Vec<_>>();
    // Pair is a minimal obstruction (each singleton must be feasible).
    for i in 0..cases.len() {
        for j in i + 1..cases.len() {
            if counts[i] == 0
                || counts[j] == 0
                || allowed[i].iter().zip(&allowed[j]).any(|(a, b)| a & b != 0)
            {
                continue;
            }
            let mut left = vec![BTreeSet::new(); groups.len()];
            let mut right = vec![BTreeSet::new(); groups.len()];
            for n in 0..total {
                let on_left = allowed[i][n / 64] & (1u64 << (n % 64)) != 0;
                let on_right = allowed[j][n / 64] & (1u64 << (n % 64)) != 0;
                if on_left || on_right {
                    for (g, o) in assignment(n, groups).into_iter().enumerate() {
                        if on_left {
                            left[g].insert(o);
                        }
                        if on_right {
                            right[g].insert(o);
                        }
                    }
                }
            }
            let describe = |n: usize| {
                let p = &cases[n];
                ConflictCase {
                    domain: p.cohort.label,
                    split: split_label(p.cohort.split),
                    case: p.case.case,
                    configuration_sha256: p.case.configuration_sha256.clone(),
                    admissible_assignments: counts[n],
                }
            };
            return Ok(Some(Conflict {
                left: describe(i),
                right: describe(j),
                shared_admissible_assignments: 0,
                disjoint_group_options: groups
                    .iter()
                    .zip(left.into_iter().zip(right))
                    .filter_map(|(g, (l, r))| {
                        l.is_disjoint(&r).then(|| GroupConflict {
                            coarse_key: g.key,
                            left_options: l.into_iter().collect(),
                            right_options: r.into_iter().collect(),
                        })
                    })
                    .collect(),
            }));
        }
    }
    Ok(None)
}
fn score(
    cases: &[Projection<'_>],
    assignment: &[usize],
    include_issues: bool,
) -> TransferResult<(Score, Vec<Issue>)> {
    let mut s = Score::default();
    let mut issues = Vec::new();
    let mut strict: BTreeMap<&str, bool> = BTreeMap::new();
    let mut challenge: BTreeMap<&str, bool> = BTreeMap::new();
    for p in cases {
        let e = p.predict(assignment)?;
        let a = Assessment::new(p, e);
        let config = p.case.configuration_sha256.as_str();
        strict
            .entry(config)
            .and_modify(|old| *old &= a.win)
            .or_insert(a.win);
        if p.cohort.split == Split::ChallengeTrain {
            challenge
                .entry(config)
                .and_modify(|old| *old &= a.win)
                .or_insert(a.win);
        }
        s.losses_table += usize::from(a.table_loss);
        s.losses_first += usize::from(a.first_loss);
        s.losses_incumbent += usize::from(a.incumbent_loss);
        s.cost_regressions_incumbent += usize::from(a.cost_regression);
        s.unresolved_changes += usize::from(a.unresolved_change);
        s.intervened += usize::from(a.intervened);
        s.changed_cases += usize::from(a.changed);
        if include_issues && !a.safe() {
            issues.push(a.issue(p, e));
        }
    }
    s.strict_all_configs = strict.values().filter(|&&w| w).count();
    s.strict_challenge_configs = challenge.values().filter(|&&w| w).count();
    Ok((s, issues))
}
#[derive(Debug, Serialize)]
struct RowChoice {
    key: backend2::Key,
    alternative: Intent,
}
#[derive(Debug, Serialize)]
struct GroupReport {
    coarse_key: backend2::Key,
    alternatives: Vec<Vec<RowChoice>>,
}
#[derive(Debug, Serialize)]
struct SelectionReport {
    assignment: Vec<usize>,
    score: Score,
    issues: Vec<Issue>,
    strict_gains: Vec<Issue>,
}
#[derive(Debug, Serialize)]
pub(super) struct Report {
    schema: &'static str,
    protocol: &'static str,
    incumbent_sha256: String,
    refined_sha256: String,
    evaluated_cases: usize,
    distinct_configurations: usize,
    assignments: usize,
    incumbent_safe_assignments: usize,
    strict_safe_assignments: usize,
    qualifying_assignments: usize,
    verdict: &'static str,
    groups: Vec<GroupReport>,
    incumbent: SelectionReport,
    nearest: SelectionReport,
    best_incumbent_safe: Option<SelectionReport>,
    minimal_pair_conflict: Option<Conflict>,
    projected_only: bool,
    additional_starts: usize,
}
fn report_selection(
    cases: &[Projection<'_>],
    assignment: Vec<usize>,
) -> TransferResult<SelectionReport> {
    let (score, issues) = score(cases, &assignment, true)?;
    let mut strict_gains = Vec::new();
    for p in cases {
        let e = p.predict(&assignment)?;
        let a = Assessment::new(p, e);
        if a.win {
            strict_gains.push(a.issue(p, e));
        }
    }
    Ok(SelectionReport {
        assignment,
        score,
        issues,
        strict_gains,
    })
}
pub(super) fn study(
    prior: &super::super::Report,
    challenge: &[Cohort],
    measured: &[Comparison],
    first: &TablePolicy,
    incumbent: &TablePolicy,
    refined: &Variant,
) -> TransferResult<Report> {
    let groups = groups(&prior.aware.rows, &refined.rows)?;
    let total = groups.iter().try_fold(1usize, |n, g| {
        n.checked_mul(g.variants.len())
            .filter(|&n| n <= MAX_ASSIGNMENTS)
            .ok_or("repair preflight assignment cap")
    })?;
    let incumbent_mask = groups
        .iter()
        .map(|g| {
            let rows = prior
                .aware
                .rows
                .iter()
                .filter(|r| r.key.coarse() == g.key)
                .cloned()
                .collect::<Vec<_>>();
            g.variants
                .iter()
                .position(|v| same_rows(v, &rows))
                .ok_or_else(|| "repair preflight incumbent variant missing".to_owned())
        })
        .collect::<TransferResult<Vec<_>>>()?;
    let refined_mask = groups
        .iter()
        .map(|g| {
            let rows = refined
                .rows
                .iter()
                .filter(|r| r.key.coarse() == g.key)
                .cloned()
                .collect::<Vec<_>>();
            g.variants
                .iter()
                .position(|v| same_rows(v, &rows))
                .ok_or_else(|| "repair preflight refined variant missing".to_owned())
        })
        .collect::<TransferResult<Vec<_>>>()?;
    if measured.len() != prior.cohorts.len() + challenge.len() {
        return Err("repair preflight cohort count mismatch".into());
    }
    let refined_policy = load(&refined.capsule)?;
    let mut cases = vec![];
    for (cohort, comparison) in prior.cohorts.iter().chain(challenge).zip(measured) {
        if !matches!(cohort.split, Split::Train | Split::ChallengeTrain) {
            return Err("repair preflight rejected non-TRAIN cohort".into());
        }
        let receipts = comparison
            .incumbent_receipts
            .as_ref()
            .ok_or("repair preflight actual incumbent receipts missing")?;
        let ord = cohort.cases.iter().map(|c| c.case).collect::<Vec<_>>();
        if cohort.table.len() != ord.len()
            || receipts.episodes.len() != ord.len()
            || comparison.ordinals != ord
            || comparison.domain != cohort.label
            || comparison.split != split_label(cohort.split)
            || receipts.digest()? != comparison.arms[2].corpus_sha256
            || comparison.arms[2].policy_sha256 != incumbent.revision()
        {
            return Err("repair preflight frozen control identity mismatch".into());
        }
        for ((case, t), actual) in cohort
            .cases
            .iter()
            .zip(&cohort.table)
            .zip(&receipts.episodes)
        {
            if !matches_fixture_case(
                actual,
                cohort.domain,
                cohort.split,
                case.case,
                &incumbent.revision(),
            ) || !same_trace(expected(case, first, incumbent)?, actual)
            {
                return Err(
                    "repair preflight incumbent receipt differs from actual measured branch".into(),
                );
            }
            let p = Projection::new(cohort, case, t, actual, first, &groups)?;
            if !same_trace(p.predict(&incumbent_mask)?, actual)
                || !same_trace(
                    p.predict(&refined_mask)?,
                    expected(case, first, &refined_policy)?,
                )
            {
                return Err("repair preflight projection disagrees with frozen runtime".into());
            }
            cases.push(p);
        }
    }
    let mut safe_count = 0;
    let mut incumbent_safe = 0;
    let mut qualified = 0;
    let mut nearest: Option<(Score, Vec<usize>)> = None;
    let mut best_relative: Option<(Score, Vec<usize>)> = None;
    let edits = |mask: &[usize]| {
        mask.iter()
            .zip(&incumbent_mask)
            .filter(|(a, b)| a != b)
            .count()
    };
    for ordinal in 0..total {
        let mask = assignment(ordinal, &groups);
        let (s, _) = score(&cases, &mask, false)?;
        if s.safe() {
            safe_count += 1;
            if s.strict_challenge_configs >= 2 {
                qualified += 1;
            }
        }
        if s.incumbent_safe() {
            incumbent_safe += 1;
            if best_relative.as_ref().is_none_or(|(old, old_mask)| {
                (
                    s.strict_challenge_configs,
                    s.strict_all_configs,
                    std::cmp::Reverse(s.penalty()),
                    std::cmp::Reverse(edits(&mask)),
                    std::cmp::Reverse(s.changed_cases),
                ) > (
                    old.strict_challenge_configs,
                    old.strict_all_configs,
                    std::cmp::Reverse(old.penalty()),
                    std::cmp::Reverse(edits(old_mask)),
                    std::cmp::Reverse(old.changed_cases),
                )
            }) {
                best_relative = Some((s.clone(), mask.clone()));
            }
        }
        if nearest.as_ref().is_none_or(|(old, old_mask)| {
            (
                std::cmp::Reverse(s.penalty()),
                s.strict_challenge_configs,
                s.strict_all_configs,
                std::cmp::Reverse(edits(&mask)),
                std::cmp::Reverse(s.changed_cases),
            ) > (
                std::cmp::Reverse(old.penalty()),
                old.strict_challenge_configs,
                old.strict_all_configs,
                std::cmp::Reverse(edits(old_mask)),
                std::cmp::Reverse(old.changed_cases),
            )
        }) {
            nearest = Some((s, mask));
        }
    }
    // A projection is not a candidate execution or a qualification. If the
    // finite family has headroom, a separate frozen actual replay is required.
    let nearest = report_selection(&cases, nearest.ok_or("repair preflight empty search")?.1)?;
    let best_incumbent_safe = best_relative
        .map(|(_, mask)| report_selection(&cases, mask))
        .transpose()?;
    Ok(Report {
        schema: "reflexcore.transfer.incumbent-repair-preflight.v1",
        protocol: PROTOCOL,
        incumbent_sha256: incumbent.revision(),
        refined_sha256: refined.capsule.digest()?,
        evaluated_cases: cases.len(),
        distinct_configurations: cases
            .iter()
            .map(|p| &p.case.configuration_sha256)
            .collect::<BTreeSet<_>>()
            .len(),
        assignments: total,
        incumbent_safe_assignments: incumbent_safe,
        strict_safe_assignments: safe_count,
        qualifying_assignments: qualified,
        verdict: if qualified == 0 {
            "no_admissible_projected_repair"
        } else {
            "actual_replay_required"
        },
        groups: groups
            .iter()
            .map(|g| GroupReport {
                coarse_key: g.key,
                alternatives: g
                    .variants
                    .iter()
                    .map(|v| {
                        v.iter()
                            .map(|r| RowChoice {
                                key: r.key,
                                alternative: r.alternative,
                            })
                            .collect()
                    })
                    .collect(),
            })
            .collect(),
        incumbent: report_selection(&cases, incumbent_mask)?,
        nearest,
        best_incumbent_safe,
        minimal_pair_conflict: if safe_count == 0 {
            minimal_pair(&cases, &groups, total)?
        } else {
            None
        },
        projected_only: true,
        additional_starts: 0,
    })
}
