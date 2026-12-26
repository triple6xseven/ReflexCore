//! Frozen-policy conditional coverage. Screen every reset in a complete
//! predeclared crossed-clock factorial. Selection is based exclusively on
//! the observable pre-action guard opportunity, never terminal/readback
//! outcomes. All screened starts are charged and represented.
use super::*;
use crate::skill_transfer::fixtures::COVERAGE_CASES;

const PROTOCOL:&str="conditional coverage v1: frozen age policy, complete 16-template x 9 uniform crossed-clock factorial per adapter; disjoint configuration universe; run frozen v16 incumbent on every case, select every actual pre-action veto opportunity plus four predefined sentinel ordinals per domain; selection sees only authenticated observable prefix and guard key, never terminal or future readback; exact independent table/v14/candidate resets with original incumbent receipt reuse, require identical prefix at activation and no untriggered divergence; conditional recovery signal needs >=2 distinct covered domains and >=2 distinct independently restored incumbent resolutions across domains, zero losses, matched cost regressions, unresolved drift or interventions; no fit or population claim";
const SENTINELS: [u16; 4] = [0, 37, 106, 143];
#[derive(Debug, Serialize)]
pub(super) struct Allocation {
    domain: &'static str,
    manifest_sha256: String,
    ordinals: Vec<u16>,
}
pub(super) fn reserve(d: Domain) -> TransferResult<Allocation> {
    let prior: BTreeSet<_> = [Split::Train, Split::Holdout]
        .into_iter()
        .flat_map(|s| (0..4096).map(move |i| fixture_config_id(d, s, i)))
        .chain(
            [Split::ChallengeTrain, Split::ChallengeHoldout]
                .into_iter()
                .flat_map(|s| (0..128).map(move |i| fixture_config_id(d, s, i))),
        )
        .collect();
    let ordinals = (0..COVERAGE_CASES).collect::<Vec<_>>();
    check(d, Split::ChallengeCoverage, &ordinals, &prior)?;
    Ok(Allocation {
        domain: label(d),
        manifest_sha256: manifest(d, Split::ChallengeCoverage, &ordinals)?,
        ordinals,
    })
}
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
struct Hit {
    index: usize,
    pending_ms: u32,
    key: GuardKey,
    prefix_sha256: String,
}
// No access to EpisodeV1, terminal, future observation or finding here.
// Only past completed decisions and the current observation/intent are
// inspected. Return immediately at the first qualifying pre-action input.
fn first_hit(
    trace: &[Decision],
    candidate: &AgeGuardPolicy<'_>,
    incumbent_trace: bool,
) -> TransferResult<Option<Hit>> {
    for (index, d) in trace.iter().enumerate() {
        let input = PolicyInput::new(&d.observation, &trace[..index])?;
        let base = candidate.first.propose_history(input);
        let proposed = candidate.incumbent.propose_history(input);
        let expected = if incumbent_trace {
            proposed
        } else {
            candidate.propose_history(input)
        };
        if d.intent != expected {
            return Err("coverage trace did not follow frozen policy".into());
        }
        if candidate.vetoes(input, base, proposed) {
            let key =
                guard_key(candidate.first, input).ok_or("coverage missing observable guard key")?;
            return Ok(Some(Hit {
                index,
                pending_ms: d.observation.pending_ms,
                key,
                prefix_sha256: canonical_digest(
                    "reflexcore.transfer.coverage-pre-action.v1",
                    &(&trace[..index], &d.observation),
                )?,
            }));
        }
    }
    Ok(None)
}
#[derive(Debug, Serialize)]
struct ScreenCase {
    case: u16,
    template: u16,
    clock_profile: u16,
    authentic_first_seen: bool,
    incumbent_second_seen: bool,
    trained_coarse_key_age: Option<u32>,
    case_id: String,
    configuration_sha256: String,
    incumbent_episode_id: String,
    opportunity: Option<Hit>,
    selected: bool,
    sentinel: bool,
}
fn select(screen: &mut [ScreenCase]) -> Vec<u16> {
    for s in screen.iter_mut() {
        s.sentinel = SENTINELS.contains(&s.case);
        s.selected = s.opportunity.is_some() || s.sentinel;
    }
    screen
        .iter()
        .filter(|s| s.selected)
        .map(|s| s.case)
        .collect()
}
fn screen_context(
    trace: &[Decision],
    candidate: &AgeGuardPolicy<'_>,
) -> TransferResult<(bool, bool, Option<u32>)> {
    let mut authentic_first = false;
    let mut actual_second = false;
    let mut coarse_age = None;
    for (i, d) in trace.iter().enumerate() {
        let input = PolicyInput::new(&d.observation, &trace[..i])?;
        authentic_first |= backend2::first(candidate.first, input).is_some();
        let base = candidate.first.propose_history(input);
        let inc = candidate.incumbent.propose_history(input);
        if base != inc {
            actual_second = true;
            if let Some(key) = guard_key(candidate.first, input) {
                if candidate
                    .plan
                    .guards
                    .iter()
                    .any(|g| g.incumbent == key.incumbent)
                {
                    coarse_age = Some(d.observation.pending_ms);
                }
            }
        }
    }
    Ok((authentic_first, actual_second, coarse_age))
}
#[derive(Debug, Serialize)]
struct PairEvidence {
    case: u16,
    configuration_sha256: String,
    screened_opportunity: Option<Hit>,
    actual_candidate_opportunity: Option<Hit>,
    incumbent_episode_id: String,
    candidate_episode_id: String,
    incumbent_terminal: Outcome,
    candidate_terminal: Outcome,
    incumbent_interventions: u16,
    candidate_interventions: u16,
    incumbent_cost: Cost,
    candidate_cost: Cost,
    savings_vs_incumbent: [i32; 3],
    matched_cost_regression: bool,
}
#[derive(Debug, Serialize)]
struct DomainReport {
    domain: &'static str,
    manifest_sha256: String,
    screened_starts: usize,
    actual_first_prefix_starts: usize,
    actual_second_proposal_starts: usize,
    trained_coarse_key_starts: usize,
    observed_opportunities: usize,
    selected_sentinels: usize,
    sentinel_overlap: usize,
    selected_starts: usize,
    selected_manifest_sha256: String,
    selection_sha256: String,
    full_screen: Arm,
    screen_cases: Vec<ScreenCase>,
    evaluated: Trial,
    paired_evidence: Vec<PairEvidence>,
    causal_matches: usize,
    causal_mismatches: usize,
    sentinel_trace_mismatches: usize,
    triggered_resolution_wins: usize,
    triggered_restorations: usize,
    triggered_novel_resolutions: usize,
    triggered_cost_wins: usize,
}
fn study_domain(
    d: Domain,
    a: &Allocation,
    table: &TablePolicy,
    first: &TablePolicy,
    incumbent: &TablePolicy,
    candidate: &AgeGuardPolicy<'_>,
) -> TransferResult<DomainReport> {
    let s = Split::ChallengeCoverage;
    if a.domain != label(d)
        || a.ordinals != (0..COVERAGE_CASES).collect::<Vec<_>>()
        || a.manifest_sha256 != manifest(d, s, &a.ordinals)?
    {
        return Err("coverage frozen allocation mismatch".into());
    }
    let receipts = crate::skill_transfer::fixtures::parallel::ordered_map(&a.ordinals, |&i| {
        run_episode(d, s, i, incumbent)
    })?;
    let (mut full_screen, corpus) =
        Arm::from_owned_episodes(receipts, d, s, &incumbent.revision(), &a.ordinals)?;
    if full_screen.totals.interventions != 0 {
        return Err("coverage intervention in complete incumbent screen".into());
    }
    let mut screen_cases = vec![];
    for ((&i, e), score) in a
        .ordinals
        .iter()
        .zip(&corpus.episodes)
        .zip(&full_screen.cases)
    {
        let opportunity = first_hit(&e.decisions, candidate, true)?;
        let (authentic_first_seen, incumbent_second_seen, trained_coarse_key_age) =
            screen_context(&e.decisions, candidate)?;
        screen_cases.push(ScreenCase {
            case: i,
            template: i % 16,
            clock_profile: i / 16,
            authentic_first_seen,
            incumbent_second_seen,
            trained_coarse_key_age,
            case_id: score.case_id.clone(),
            configuration_sha256: score.configuration_sha256.clone(),
            incumbent_episode_id: e.episode_id.clone(),
            opportunity,
            selected: false,
            sentinel: false,
        });
    }
    let selected = select(&mut screen_cases);
    let observed_opportunities = screen_cases
        .iter()
        .filter(|x| x.opportunity.is_some())
        .count();
    let selected_sentinels = screen_cases
        .iter()
        .filter(|x| x.sentinel && x.opportunity.is_none())
        .count();
    let sentinel_overlap = screen_cases
        .iter()
        .filter(|x| x.sentinel && x.opportunity.is_some())
        .count();
    let actual_first_prefix_starts = screen_cases
        .iter()
        .filter(|x| x.authentic_first_seen)
        .count();
    let actual_second_proposal_starts = screen_cases
        .iter()
        .filter(|x| x.incumbent_second_seen)
        .count();
    let trained_coarse_key_starts = screen_cases
        .iter()
        .filter(|x| x.trained_coarse_key_age.is_some())
        .count();
    let selection_sha256 = canonical_digest(
        "reflexcore.transfer.coverage-selection.v1",
        &(
            PROTOCOL,
            candidate.revision(),
            &a.manifest_sha256,
            &full_screen.corpus_sha256,
            &screen_cases,
        ),
    )?;
    let selected_manifest_sha256 = manifest(d, s, &selected)?;
    // Freeze selection before opening any candidate/table/first outcome.
    // Reuse only actual immutable full-screen receipts for selected v16
    // controls; never rerun/relabel them or infer a terminal from the screen.
    let incumbent_episodes = selected
        .iter()
        .map(|&i| {
            let index = a
                .ordinals
                .binary_search(&i)
                .map_err(|_| "coverage selected unknown ordinal")?;
            let e = &corpus.episodes[index];
            if !matches_fixture_case(e, d, s, i, &incumbent.revision())
                || e.episode_id != screen_cases[index].incumbent_episode_id
            {
                return Err("coverage selected incumbent receipt mismatch".into());
            }
            Ok(e.clone())
        })
        .collect::<TransferResult<Vec<_>>>()?;
    let mut arms = vec![];
    for p in [table, first] {
        arms.push(Arm::collect_ordinals(d, s, &selected, p)?);
    }
    arms.push(Arm::from_episodes(
        incumbent_episodes.clone(),
        d,
        s,
        &incumbent.revision(),
        &selected,
    )?);
    let episodes = crate::skill_transfer::fixtures::parallel::ordered_map(&selected, |&i| {
        run_episode(d, s, i, candidate)
    })?;
    let mut causal_matches = 0;
    let mut causal_mismatches = 0;
    let mut sentinel_trace_mismatches = 0;
    let mut triggered_resolution_wins = 0;
    let mut triggered_restorations = 0;
    let mut triggered_novel_resolutions = 0;
    let mut triggered_cost_wins = 0;
    let mut paired_evidence = Vec::with_capacity(selected.len());
    for (index, (&i, e)) in selected.iter().zip(&episodes).enumerate() {
        let screen_index = a
            .ordinals
            .binary_search(&i)
            .map_err(|_| "coverage selected unknown ordinal")?;
        let meta = &screen_cases[screen_index];
        let b = &incumbent_episodes[index];
        let actual_hit = first_hit(&e.decisions, candidate, false)?;
        let saved = savings(&b.decisions, &e.decisions);
        paired_evidence.push(PairEvidence {
            case: i,
            configuration_sha256: meta.configuration_sha256.clone(),
            screened_opportunity: meta.opportunity.clone(),
            actual_candidate_opportunity: actual_hit.clone(),
            incumbent_episode_id: b.episode_id.clone(),
            candidate_episode_id: e.episode_id.clone(),
            incumbent_terminal: b.terminal,
            candidate_terminal: e.terminal,
            incumbent_interventions: b.interventions,
            candidate_interventions: e.interventions,
            incumbent_cost: cost_trace(&b.decisions),
            candidate_cost: cost_trace(&e.decisions),
            savings_vs_incumbent: saved,
            matched_cost_regression: eligible(e)
                && eligible(b)
                && e.terminal == b.terminal
                && saved.iter().any(|&v| v < 0),
        });
        if let Some(expected) = &meta.opportunity {
            if actual_hit.as_ref() != Some(expected) {
                causal_mismatches += 1;
                continue;
            }
            causal_matches += 1;
            if eligible(e) && !eligible(b) {
                triggered_resolution_wins += 1;
                if arms[..2].iter().any(|a| {
                    a.cases[index].autonomous_resolution() && a.cases[index].outcome == e.terminal
                }) {
                    triggered_restorations += 1;
                } else if arms[..2]
                    .iter()
                    .all(|a| !a.cases[index].autonomous_resolution())
                {
                    triggered_novel_resolutions += 1;
                }
            }
            if eligible(e) && eligible(b) && e.terminal == b.terminal {
                let v = savings(&b.decisions, &e.decisions);
                if v.iter().all(|&x| x >= 0) && v.iter().any(|&x| x > 0) {
                    triggered_cost_wins += 1;
                }
            }
        } else if actual_hit.is_some() || !same(b, e) {
            sentinel_trace_mismatches += 1;
        }
    }
    arms.push(Arm::from_episodes(
        episodes,
        d,
        s,
        &candidate.revision(),
        &selected,
    )?);
    // The usual trial fails closed on unexplained no-veto changes. Retain
    // conditional trigger/mismatch accounting and full actual receipts.
    let evaluated = trial(d, s, selected.clone(), arms, first, candidate)?;
    full_screen.release_traces();
    Ok(DomainReport {
        domain: label(d),
        manifest_sha256: a.manifest_sha256.clone(),
        screened_starts: a.ordinals.len(),
        actual_first_prefix_starts,
        actual_second_proposal_starts,
        trained_coarse_key_starts,
        observed_opportunities,
        selected_sentinels,
        sentinel_overlap,
        selected_starts: selected.len(),
        selected_manifest_sha256,
        selection_sha256,
        full_screen,
        screen_cases,
        evaluated,
        paired_evidence,
        causal_matches,
        causal_mismatches,
        sentinel_trace_mismatches,
        triggered_resolution_wins,
        triggered_restorations,
        triggered_novel_resolutions,
        triggered_cost_wins,
    })
}
// Post-evaluation diagnosis only; not fed back into a guard. The digest
// includes ALL completed typed decisions and the current observation.
#[derive(Debug, Serialize)]
struct AliasWitness {
    domain: &'static str,
    case: u16,
    configuration_sha256: String,
    incumbent_terminal: Outcome,
    candidate_terminal: Outcome,
    savings_vs_incumbent: [i32; 3],
}
#[derive(Debug, Serialize)]
struct PrefixConflict {
    prefix_sha256: String,
    pending_ms: u32,
    benefits: Vec<AliasWitness>,
    regressions: Vec<AliasWitness>,
}
fn prefix_conflicts(domains: &[DomainReport]) -> Vec<PrefixConflict> {
    let mut groups: BTreeMap<String, PrefixConflict> = BTreeMap::new();
    for d in domains {
        for p in &d.paired_evidence {
            let Some(hit) = p.screened_opportunity.as_ref() else {
                continue;
            };
            if p.actual_candidate_opportunity.as_ref() != Some(hit)
                || p.incumbent_interventions != 0
                || p.candidate_interventions != 0
            {
                continue;
            }
            let inc_resolved =
                matches!(p.incumbent_terminal, Outcome::Confirmed | Outcome::Mismatch);
            let new_resolved =
                matches!(p.candidate_terminal, Outcome::Confirmed | Outcome::Mismatch);
            let benefit = new_resolved
                && (!inc_resolved
                    || (p.incumbent_terminal == p.candidate_terminal
                        && p.savings_vs_incumbent.iter().all(|&x| x >= 0)
                        && p.savings_vs_incumbent.iter().any(|&x| x > 0)));
            let regression = p.matched_cost_regression
                || (inc_resolved && p.incumbent_terminal != p.candidate_terminal);
            if !(benefit || regression) {
                continue;
            }
            let group = groups
                .entry(hit.prefix_sha256.clone())
                .or_insert_with(|| PrefixConflict {
                    prefix_sha256: hit.prefix_sha256.clone(),
                    pending_ms: hit.pending_ms,
                    benefits: vec![],
                    regressions: vec![],
                });
            let witness = AliasWitness {
                domain: d.domain,
                case: p.case,
                configuration_sha256: p.configuration_sha256.clone(),
                incumbent_terminal: p.incumbent_terminal,
                candidate_terminal: p.candidate_terminal,
                savings_vs_incumbent: p.savings_vs_incumbent,
            };
            if regression {
                group.regressions.push(witness);
            } else {
                group.benefits.push(witness);
            }
        }
    }
    groups
        .into_values()
        .filter(|g| !g.benefits.is_empty() && !g.regressions.is_empty())
        .collect()
}
#[derive(Debug, Serialize)]
pub(super) struct Report {
    schema: &'static str,
    protocol: &'static str,
    frozen_policy_sha256: String,
    scope: &'static str,
    verdict: &'static str,
    screened_starts: usize,
    actual_first_prefix_starts: usize,
    actual_second_proposal_starts: usize,
    trained_coarse_key_starts: usize,
    observed_opportunities: usize,
    opportunity_domains: usize,
    selected_sentinels: usize,
    sentinel_overlap: usize,
    selected_cases: usize,
    actual_comparator_starts_reused: usize,
    new_selected_starts: usize,
    total_starts: usize,
    causal_matches: usize,
    causal_mismatches: usize,
    sentinel_trace_mismatches: usize,
    triggered_resolution_wins: usize,
    triggered_restorations: usize,
    triggered_novel_resolutions: usize,
    triggered_cost_wins: usize,
    exact_prefix_conflicts: Vec<PrefixConflict>,
    domains: Vec<DomainReport>,
}
impl Report {
    pub(super) fn starts(&self) -> usize {
        self.total_starts
    }
}
pub(super) fn study(
    allocation: &[Allocation],
    table: &TablePolicy,
    first: &TablePolicy,
    incumbent: &TablePolicy,
    candidate: &AgeGuardPolicy<'_>,
) -> TransferResult<Report> {
    const FROZEN_GUARD_SHA: &str =
        "de0d2930256776ae38eb452ae16ed546b9028429acbc7d154b59f2266904c11d";
    if candidate.revision() != FROZEN_GUARD_SHA {
        return Err("coverage requires the exact previously frozen age guard".into());
    }
    if allocation.len() != DOMAINS.len() {
        return Err("coverage allocation missing domain".into());
    }
    let domains = DOMAINS
        .iter()
        .zip(allocation)
        .map(|(&d, a)| study_domain(d, a, table, first, incumbent, candidate))
        .collect::<TransferResult<Vec<_>>>()?;
    let screened_starts = domains.iter().map(|a| a.screened_starts).sum::<usize>();
    let actual_first_prefix_starts = domains
        .iter()
        .map(|d| d.actual_first_prefix_starts)
        .sum::<usize>();
    let actual_second_proposal_starts = domains
        .iter()
        .map(|d| d.actual_second_proposal_starts)
        .sum::<usize>();
    let trained_coarse_key_starts = domains
        .iter()
        .map(|d| d.trained_coarse_key_starts)
        .sum::<usize>();
    let sentinel_overlap = domains.iter().map(|d| d.sentinel_overlap).sum::<usize>();
    let observed_opportunities = domains
        .iter()
        .map(|a| a.observed_opportunities)
        .sum::<usize>();
    let opportunity_domains = domains
        .iter()
        .filter(|r| r.observed_opportunities > 0)
        .count();
    let selected_sentinels = domains.iter().map(|a| a.selected_sentinels).sum::<usize>();
    let selected_cases = domains.iter().map(|a| a.selected_starts).sum::<usize>();
    let causal_matches = domains.iter().map(|a| a.causal_matches).sum::<usize>();
    let causal_mismatches = domains.iter().map(|a| a.causal_mismatches).sum::<usize>();
    let sentinel_trace_mismatches = domains
        .iter()
        .map(|a| a.sentinel_trace_mismatches)
        .sum::<usize>();
    let triggered_resolution_wins = domains
        .iter()
        .map(|a| a.triggered_resolution_wins)
        .sum::<usize>();
    let triggered_restorations = domains
        .iter()
        .map(|a| a.triggered_restorations)
        .sum::<usize>();
    let triggered_novel_resolutions = domains
        .iter()
        .map(|a| a.triggered_novel_resolutions)
        .sum::<usize>();
    let triggered_cost_wins = domains.iter().map(|a| a.triggered_cost_wins).sum::<usize>();
    let safe = causal_mismatches == 0
        && sentinel_trace_mismatches == 0
        && domains.iter().all(|d| safe_trial(&d.evaluated));
    let verdict = if !safe {
        "conditioned_safety_gate_failed"
    } else if observed_opportunities < 2 || opportunity_domains < 2 {
        "insufficient_observed_coverage"
    } else if triggered_resolution_wins >= 2
        && domains
            .iter()
            .filter(|d| d.triggered_resolution_wins > 0)
            .count()
            >= 2
    {
        "conditional_incumbent_relative_recovery_signal"
    } else {
        "not_proven"
    };
    let exact_prefix_conflicts = prefix_conflicts(&domains);
    Ok(Report {
        schema:"reflexcore.transfer.age-guard-conditional-coverage.v1",
        protocol:PROTOCOL,
        frozen_policy_sha256:candidate.revision(),
        scope:"complete crossed clock census; conditional trigger-selected comparisons and fixed sentinel ordinals, not population generalization",
        verdict,screened_starts,actual_first_prefix_starts,actual_second_proposal_starts,trained_coarse_key_starts,
        observed_opportunities,opportunity_domains,selected_sentinels,sentinel_overlap,selected_cases,
        actual_comparator_starts_reused:selected_cases,new_selected_starts:selected_cases*3,
        total_starts:screened_starts+selected_cases*3,causal_matches,causal_mismatches,sentinel_trace_mismatches,
        triggered_resolution_wins,triggered_restorations,triggered_novel_resolutions,triggered_cost_wins,exact_prefix_conflicts,domains,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selector_keeps_every_hit_and_predetermined_sentinel_once() {
        let key = GuardKey {
            incumbent: {
                // Use an actual typed key from a valid serialized observation
                // partition; this test exercises selection only, not inference.
                serde_json::from_value(serde_json::json!({"class":42,"reads":4,"baseline":0,"first":{"from":0,"to":1,"response":0}})).unwrap()
            },
            current_age_bin: 8,
        };
        let mut rows = (0..COVERAGE_CASES)
            .map(|i| ScreenCase {
                case: i,
                template: i % 16,
                clock_profile: i / 16,
                authentic_first_seen: false,
                incumbent_second_seen: false,
                trained_coarse_key_age: None,
                case_id: i.to_string(),
                configuration_sha256: i.to_string(),
                incumbent_episode_id: i.to_string(),
                opportunity: [37, 40, 41].contains(&i).then(|| Hit {
                    index: 3,
                    pending_ms: 810,
                    key,
                    prefix_sha256: "test".into(),
                }),
                selected: false,
                sentinel: false,
            })
            .collect::<Vec<_>>();
        let ord = select(&mut rows);
        assert_eq!(ord, vec![0, 37, 40, 41, 106, 143]);
        assert_eq!(
            rows.iter()
                .filter(|r| r.sentinel && r.opportunity.is_some())
                .count(),
            1
        );
        assert_eq!(
            rows.iter()
                .filter(|r| r.selected && r.opportunity.is_some())
                .count(),
            3
        );
    }
}
