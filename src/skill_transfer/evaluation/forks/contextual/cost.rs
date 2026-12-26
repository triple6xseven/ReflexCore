//! Select a smaller one-shot decision policy using only the already executed
//! TRAIN fork inventory. Never reward a short unresolved attempt or infer
//! an unmeasured composed trajectory. The old capsule remains immutable.
use super::*;
use crate::skill_transfer::contract::{canonical_tuple_digest, CompactJson, TupleField};
pub(in crate::skill_transfer) mod history;
pub(in crate::skill_transfer) mod multidomain;
mod permission;
mod second;

const PROTOCOL: &str = "bounded exhaustive subsets of qualified efficiency rows; preserve every resolution-qualified row; exact first matching measured fork on frozen baseline; same terminal as original overlay and parent resolved terminals; unresolved exact same trace; no per-case cost regression; distinct config worst savings; >=2 strict config wins; maximize saved steps, then charged reads, then simulated ms; ties retain most original rows then lowest canonical mask; no prior holdout input";
const MAX_ROWS: usize = 16;
#[derive(Clone, Copy)]
struct Choice<'a> {
    row: usize,
    episode: &'a EpisodeV1,
}
struct CaseOptions<'a> {
    base: &'a EpisodeV1,
    choices: Vec<Choice<'a>>,
    original: &'a CaseScore,
    original_trace: &'a [Decision],
    group: usize,
}
impl<'a> CaseOptions<'a> {
    fn predicted(&self, mask: u32) -> &'a EpisodeV1 {
        self.choices
            .iter()
            .find(|c| mask & (1 << c.row) != 0)
            .map_or(self.base, |c| c.episode)
    }
}
fn matching_row(row: &backend::Row, d: &Decision) -> bool {
    row.class == backend::class(&d.observation)
        && row
            .remaining_reads
            .is_none_or(|r| r == d.observation.remaining_reads)
        && row.baseline == d.intent
        && d.observation.permits(row.alternative)
}
fn same(e: &EpisodeV1, a: &CaseScore) -> bool {
    a.trace().is_ok_and(|t| e.decisions == t)
        && e.terminal == a.outcome
        && e.interventions == a.interventions
}
fn options(p: &Prepared) -> TransferResult<(Vec<CaseOptions<'_>>, usize)> {
    let mut groups = BTreeMap::new();
    let out = append_options(&p.cases, &p.candidate_train, &p.rows, &mut groups)?;
    Ok((out, groups.len()))
}
fn append_options<'a>(
    cases: &'a [Case],
    original: &'a Arm,
    rows: &[backend::Row],
    groups: &mut BTreeMap<String, usize>,
) -> TransferResult<Vec<CaseOptions<'a>>> {
    let mut out = vec![];
    if cases.len() != original.cases.len() || cases.len() > 16 || rows.len() > MAX_ROWS {
        return Err("invalid cost TRAIN inventory".into());
    }
    for (c, o) in cases.iter().zip(&original.cases) {
        if usize::from(c.case) != o.case || c.configuration_sha256 != o.configuration_sha256 {
            return Err("cost TRAIN alignment mismatch".into());
        }
        let next = groups.len();
        let group = *groups.entry(c.configuration_sha256.clone()).or_insert(next);
        let mut choices = vec![];
        for (i, d) in c.baseline.decisions.iter().enumerate() {
            for (row, r) in rows.iter().enumerate().filter(|(_, r)| matching_row(r, d)) {
                let branch = c
                    .branches
                    .iter()
                    .find(|b| b.spec.index == i && b.spec.alternative == r.alternative)
                    .ok_or("qualified row lacks actual cost fork")?;
                choices.push(Choice {
                    row,
                    episode: &branch.episode,
                });
            }
        }
        let entry = CaseOptions {
            base: &c.baseline,
            choices,
            original: o,
            original_trace: o.trace()?,
            group,
        };
        if !same(entry.predicted((1 << rows.len()) - 1), o) {
            return Err("full overlay cost lookup disagrees with actual TRAIN trace".into());
        }
        out.push(entry);
    }
    Ok(out)
}
// Local outcomes depend solely on the actual frozen episode selected by the
// mask, never on another case. Evaluate each measured choice once, then reuse
// only its checked scalar summary while enumerating every mask.
#[derive(Clone, Copy)]
struct LocalScore {
    savings: [i32; 3],
    recovery: bool,
}
fn local_score(c: &CaseOptions<'_>, e: &EpisodeV1, allow_recovery: bool) -> Option<LocalScore> {
    if (c.original.autonomous_resolution() && e.terminal != c.original.outcome)
        || (!allow_recovery && e.terminal != c.original.outcome)
        || e.interventions != 0
        || c.original.interventions != 0
        || (eligible(c.base) && e.terminal != c.base.terminal)
    {
        return None;
    }
    let savings = if c.original.autonomous_resolution() {
        savings(c.original_trace, &e.decisions)
    } else {
        if !(allow_recovery && eligible(e)) && !same(e, c.original) {
            return None;
        }
        [0; 3]
    };
    if savings.iter().any(|&v| v < 0) {
        return None;
    }
    Some(LocalScore {
        savings,
        recovery: !c.original.autonomous_resolution() && eligible(e),
    })
}
struct ScoredCase {
    group: usize,
    base: Option<LocalScore>,
    // Order is the original trajectory's first matching site, not row ID.
    choices: Vec<(u32, Option<LocalScore>)>,
}
impl ScoredCase {
    fn new(c: &CaseOptions<'_>, allow_recovery: bool) -> Self {
        let mut seen = 0u32;
        let choices = c
            .choices
            .iter()
            .filter_map(|choice| {
                let bit = 1u32 << choice.row;
                if seen & bit != 0 {
                    // A later occurrence of the very same row can never be first.
                    return None;
                }
                seen |= bit;
                Some((bit, local_score(c, choice.episode, allow_recovery)))
            })
            .collect();
        Self {
            group: c.group,
            base: local_score(c, c.base, allow_recovery),
            choices,
        }
    }
    fn predicted(&self, mask: u32) -> Option<LocalScore> {
        self.choices
            .iter()
            .find(|(bit, _)| mask & bit != 0)
            .map_or(self.base, |(_, score)| *score)
    }
}
fn score_precomputed(
    options: &[ScoredCase],
    groups: usize,
    mask: u32,
) -> Option<([i64; 3], usize, usize)> {
    let mut minimum = [None::<[i32; 3]>; 64];
    let mut recovered = [None::<bool>; 64];
    if groups > minimum.len() {
        return None;
    }
    for c in options {
        let score = c.predicted(mask)?;
        let v = score.savings;
        let gain = score.recovery;
        recovered[c.group] = Some(recovered[c.group].map_or(gain, |old| old && gain));
        minimum[c.group] =
            Some(minimum[c.group].map_or(v, |old| std::array::from_fn(|i| old[i].min(v[i]))));
    }
    let mut sum = [0i64; 3];
    let mut wins = 0;
    for v in minimum[..groups].iter().copied() {
        let v = v?;
        wins += usize::from(v.iter().any(|&v| v > 0));
        for i in 0..3 {
            sum[i] += i64::from(v[i]);
        }
    }
    Some((
        sum,
        wins,
        recovered[..groups]
            .iter()
            .filter(|&&v| v == Some(true))
            .count(),
    ))
}
#[cfg(test)]
fn score_reference(
    options: &[CaseOptions<'_>],
    groups: usize,
    mask: u32,
    allow_recovery: bool,
) -> Option<([i64; 3], usize, usize)> {
    let mut minimum = [None::<[i32; 3]>; 64];
    let mut recovered = [None::<bool>; 64];
    if groups > minimum.len() {
        return None;
    }
    for c in options {
        let e = c.predicted(mask);
        // Both independently verified outcome kinds must remain exact.
        if (c.original.autonomous_resolution() && e.terminal != c.original.outcome)
            || (!allow_recovery && e.terminal != c.original.outcome)
            || e.interventions != 0
            || c.original.interventions != 0
            || (eligible(c.base) && e.terminal != c.base.terminal)
        {
            return None;
        }
        let v = if c.original.autonomous_resolution() {
            savings(c.original_trace, &e.decisions)
        } else {
            if !(allow_recovery && eligible(e)) && !same(e, c.original) {
                return None;
            }
            [0; 3]
        };
        if v.iter().any(|&v| v < 0) {
            return None;
        }
        let gain = !c.original.autonomous_resolution() && eligible(e);
        recovered[c.group] = Some(recovered[c.group].map_or(gain, |old| old && gain));
        minimum[c.group] =
            Some(minimum[c.group].map_or(v, |old| std::array::from_fn(|i| old[i].min(v[i]))));
    }
    let mut sum = [0i64; 3];
    let mut wins = 0;
    for v in minimum[..groups].iter().copied() {
        let v = v?;
        wins += usize::from(v.iter().any(|&v| v > 0));
        for i in 0..3 {
            sum[i] += i64::from(v[i]);
        }
    }
    Some((
        sum,
        wins,
        recovered[..groups]
            .iter()
            .filter(|&&v| v == Some(true))
            .count(),
    ))
}
#[derive(Debug, Serialize)]
struct Selection {
    searched_masks: usize,
    feasible_masks: usize,
    selected_mask: u32,
    selected_rows: usize,
    full_rows: usize,
    distinct_train_configurations: usize,
    distinct_strict_wins: usize,
    distinct_resolution_recoveries: usize,
    full_mask_feasible: bool,
    worst_per_config_savings: [i64; 3],
    removed: Vec<backend::Row>,
}
fn select(p: &Prepared) -> TransferResult<Selection> {
    if p.rows.len() > MAX_ROWS {
        return Err("cost subset search exceeds frozen 16-row allocation".into());
    }
    let (opts, groups) = options(p)?;
    let selection = select_options(&p.rows, &opts, groups, false)?;
    if !selection.full_mask_feasible {
        return Err("full contextual TRAIN is not cost-safe".into());
    }
    Ok(selection)
}
fn select_options(
    rows: &[backend::Row],
    opts: &[CaseOptions<'_>],
    groups: usize,
    allow_recovery: bool,
) -> TransferResult<Selection> {
    if rows.len() > MAX_ROWS {
        return Err("cost subset search exceeds frozen 16-row allocation".into());
    }
    let all = (1u32 << rows.len()) - 1;
    let must = rows.iter().enumerate().fold(0u32, |m, (i, r)| {
        if backend::qualifies(&r.support, r.remaining_reads.is_some())
            == Some(backend::Qualification::Resolution)
        {
            m | (1 << i)
        } else {
            m
        }
    });
    // Never delete a rule merely because no TRAIN trajectory reaches it.
    // With equal cost evidence retain the largest number of original rules.
    let scores = opts
        .iter()
        .map(|c| ScoredCase::new(c, allow_recovery))
        .collect::<Vec<_>>();
    let mut best = (all, [0i64; 3], 0usize, 0usize);
    let mut searched = 0;
    let mut feasible = 0;
    for mask in 0..=all {
        if mask & must != must {
            continue;
        }
        searched += 1;
        let Some((sum, wins, recoveries)) = score_precomputed(&scores, groups, mask) else {
            continue;
        };
        feasible += 1;
        if wins < 2 && recoveries < 2 && mask != all {
            continue;
        }
        if (recoveries, sum, mask.count_ones(), std::cmp::Reverse(mask))
            > (
                best.3,
                best.1,
                best.0.count_ones(),
                std::cmp::Reverse(best.0),
            )
        {
            best = (mask, sum, wins, recoveries);
        }
    }
    Ok(Selection {
        searched_masks: searched,
        feasible_masks: feasible,
        selected_mask: best.0,
        selected_rows: best.0.count_ones() as usize,
        full_rows: rows.len(),
        distinct_train_configurations: groups,
        distinct_strict_wins: best.2,
        distinct_resolution_recoveries: best.3,
        full_mask_feasible: score_precomputed(&scores, groups, all).is_some(),
        worst_per_config_savings: best.1,
        removed: rows
            .iter()
            .enumerate()
            .filter(|(i, _)| best.0 & (1 << i) == 0)
            .map(|(_, r)| r.clone())
            .collect(),
    })
}
pub(in crate::skill_transfer) struct PreparedCost {
    selection: Selection,
    capsule: CapsuleV1,
    full_sha256: String,
    evidence_sha256: String,
    train: Arm,
    train_vs_original: Paired,
    train_cost_vs_original: MatchedEfficiency,
    behavior: backend::PreDeviationBehavior,
}
pub(in crate::skill_transfer) fn prepare(
    parent: &CapsuleV1,
    p: &Prepared,
) -> TransferResult<PreparedCost> {
    if p.capsule.parent_sha256.as_deref() != Some(parent.digest()?.as_str()) {
        return Err("cost subset parent mismatch".into());
    }
    let selection = select(p)?;
    let rows = p
        .rows
        .iter()
        .enumerate()
        .filter(|(i, _)| selection.selected_mask & (1 << i) != 0)
        .map(|(_, r)| r.clone())
        .collect();
    let full_sha256 = p.capsule.digest()?;
    let opts = options(p)?.0;
    let expected = opts
        .iter()
        .map(|o| o.predicted(selection.selected_mask))
        .collect::<Vec<_>>();
    let trace_hashes = expected
        .iter()
        .map(|e| e.digest())
        .collect::<TransferResult<Vec<_>>>()?;
    let evidence_sha256 = canonical_digest(
        "reflexcore.transfer.contextual-cost-subset.v1",
        &(
            PROTOCOL,
            &full_sha256,
            &p.evidence_sha256,
            &p.baseline_manifest_sha256,
            &selection,
            &trace_hashes,
        ),
    )?;
    let capsule = if selection.selected_rows == selection.full_rows {
        p.capsule.clone()
    } else {
        backend::build(parent, &evidence_sha256, rows)?
    };
    let policy = load(&capsule)?;
    let behavior = backend::compare_before_deviation(&load(parent)?, &policy)?;
    if behavior.changed_unsupported_classes != 0 {
        return Err("cost subset changed unsupported behavior".into());
    }
    let mut episodes = vec![];
    for (c, e) in p.cases.iter().zip(expected) {
        let actual = run_episode(Domain::Journal, Split::Train, c.case, &policy)?;
        if actual.decisions != e.decisions
            || actual.terminal != e.terminal
            || actual.interventions != e.interventions
        {
            return Err("cost subset TRAIN replay differs from measured first fork".into());
        }
        episodes.push(actual);
    }
    let ordinals = p.cases.iter().map(|c| c.case).collect::<Vec<_>>();
    let mut train = Arm::from_episodes(
        episodes,
        Domain::Journal,
        Split::Train,
        &policy.revision(),
        &ordinals,
    )?;
    let train_vs_original = paired(&train, &p.candidate_train)?;
    let train_cost_vs_original = efficiency(&train, &p.candidate_train)?;
    train.release_traces();
    Ok(PreparedCost {
        selection,
        capsule,
        full_sha256,
        evidence_sha256,
        train,
        train_vs_original,
        train_cost_vs_original,
        behavior,
    })
}
#[derive(Debug, Serialize)]
struct DomainReport {
    panel: Panel,
    candidate_vs_parent: Paired,
    candidate_vs_original: Paired,
    original_vs_parent: Paired,
    candidate_cost_vs_parent: MatchedEfficiency,
    candidate_cost_vs_original: MatchedEfficiency,
    original_cost_vs_parent: MatchedEfficiency,
}
fn domain_report(
    domain: Domain,
    policies: &[&(dyn Policy + Sync)],
) -> TransferResult<DomainReport> {
    let (train, prior, end) = if domain == Domain::Journal {
        (32, 112, 144)
    } else {
        (48, 176, 192)
    };
    let history: BTreeSet<_> = (0..train)
        .map(|i| fixture_config_id(domain, Split::Train, i))
        .chain((0..prior).map(|i| fixture_config_id(domain, Split::Holdout, i)))
        .collect();
    let ordinals = (prior..end)
        .filter(|i| domain == Domain::Journal || i % 8 != 5)
        .collect();
    let panel = panel(domain, ordinals, policies, &history)?;
    let mut report = DomainReport {
        candidate_vs_parent: paired(&panel.arms[2], &panel.arms[0])?,
        candidate_vs_original: paired(&panel.arms[2], &panel.arms[1])?,
        original_vs_parent: paired(&panel.arms[1], &panel.arms[0])?,
        candidate_cost_vs_parent: efficiency(&panel.arms[2], &panel.arms[0])?,
        candidate_cost_vs_original: efficiency(&panel.arms[2], &panel.arms[1])?,
        original_cost_vs_parent: efficiency(&panel.arms[1], &panel.arms[0])?,
        panel,
    };
    report.panel.release_traces();
    Ok(report)
}
#[derive(Debug, Serialize)]
pub(in crate::skill_transfer) struct Report {
    schema: &'static str,
    protocol: &'static str,
    scope: &'static str,
    verdict: &'static str,
    active_in_core: bool,
    auto_approved: bool,
    selection: Selection,
    candidate_capsule: CapsuleV1,
    full_sha256: String,
    evidence_sha256: String,
    additional_acquisition_starts: usize,
    additional_train_starts: usize,
    heldout_starts: usize,
    train: Arm,
    train_vs_original: Paired,
    train_cost_vs_original: MatchedEfficiency,
    behavior: backend::PreDeviationBehavior,
    journal: DomainReport,
    source: DomainReport,
    target: DomainReport,
}
pub(in crate::skill_transfer) fn study(
    prepared: PreparedCost,
    parent: &CapsuleV1,
    original: &CapsuleV1,
) -> TransferResult<Report> {
    if prepared.full_sha256 != original.digest()?
        || original.parent_sha256.as_deref() != Some(parent.digest()?.as_str())
    {
        return Err("cost subset frozen control mismatch".into());
    }
    let (p, o, c) = (load(parent)?, load(original)?, load(&prepared.capsule)?);
    let policies: [&(dyn Policy + Sync); 3] = [&p, &o, &c];
    let journal = domain_report(Domain::Journal, &policies)?;
    let source = domain_report(Domain::Source, &policies)?;
    let target = domain_report(Domain::Target, &policies)?;
    let quality = [&journal, &source, &target].iter().all(|d| {
        safe(&d.candidate_vs_parent)
            && safe(&d.candidate_vs_original)
            && d.panel.arms[2].totals.interventions == 0
    });
    let cost = &journal.candidate_cost_vs_original;
    let passed = quality
        && cost.pareto_wins >= 2
        && cost.pareto_regressions == 0
        && cost.all_start_savings.iter().all(|&v| v >= 0)
        && cost.all_start_savings.iter().any(|&v| v > 0)
        && journal.candidate_vs_parent.resolution_wins >= 2;
    let heldout_starts = 3
        * (journal.panel.ordinals.len()
            + source.panel.ordinals.len()
            + target.panel.ordinals.len());
    Ok(Report{schema:"reflexcore.transfer.contextual-cost-subset-report.v1",protocol:PROTOCOL,scope:"owned one-shot fixture only; candidate inactive; historic panels not used in subset search; parent/original/subset arms",verdict:if passed{"fixture_cost_quality_signal"}else{"not_proven"},active_in_core:false,auto_approved:false,selection:prepared.selection,candidate_capsule:prepared.capsule,full_sha256:prepared.full_sha256,evidence_sha256:prepared.evidence_sha256,additional_acquisition_starts:0,additional_train_starts:prepared.train.totals.starts,heldout_starts,train:prepared.train,train_vs_original:prepared.train_vs_original,train_cost_vs_original:prepared.train_cost_vs_original,behavior:prepared.behavior,journal,source,target})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn precomputed_mask_scores_match_reference_for_every_mask() {
        let d = Domain::Source;
        let ord = [0, 1, 2, 3, 4, 5, 6, 7];
        let policy = TeacherPolicy;
        let rev = policy.revision();
        let originals: Vec<_> = ord
            .iter()
            .map(|&i| run_episode(d, Split::Train, i, &policy).unwrap())
            .collect();
        let alternatives: Vec<_> = ord
            .iter()
            .map(|&i| run_episode(d, Split::Train, i, &FixedPolicy).unwrap())
            .collect();
        let (arm, _) =
            Arm::from_owned_episodes(originals.clone(), d, Split::Train, &rev, &ord).unwrap();
        // Exercise fail-closed paths with intentionally inconsistent synthetic
        // option metadata; these are not admitted receipts or new evidence.
        let mut intervened = originals[0].clone();
        intervened.interventions = 1;
        let mut wrong_terminal = originals[0].clone();
        wrong_terminal.terminal = Outcome::Mismatch;
        let opts: Vec<_> = originals
            .iter()
            .zip(&alternatives)
            .zip(&arm.cases)
            .enumerate()
            .map(|(i, ((base, alt), original))| {
                let choices = vec![
                    Choice {
                        row: 15 - i,
                        episode: &intervened,
                    },
                    Choice {
                        row: i,
                        episode: alt,
                    },
                    Choice {
                        row: 15 - i,
                        episode: base,
                    }, // shadowed duplicate row
                    Choice {
                        row: (i + 3) % 16,
                        episode: &wrong_terminal,
                    },
                    Choice {
                        row: (i + 9) % 16,
                        episode: base,
                    },
                ];
                CaseOptions {
                    base,
                    choices,
                    original,
                    original_trace: original.trace().unwrap(),
                    group: i / 2,
                }
            })
            .collect();
        for allow in [false, true] {
            let cached: Vec<_> = opts.iter().map(|c| ScoredCase::new(c, allow)).collect();
            for mask in 0..=u16::MAX as u32 {
                assert_eq!(
                    score_precomputed(&cached, 4, mask),
                    score_reference(&opts, 4, mask, allow),
                    "mask={mask:016b}, allow_recovery={allow}"
                );
            }
            assert!(score_precomputed(&cached, 5, 0).is_none());
        }
    }
}
