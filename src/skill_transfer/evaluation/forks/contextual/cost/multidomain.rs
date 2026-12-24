//! Independent cross-environment calibration of the same immutable row set.
//! No prior held-out outcome is used to select a mask or generate a row.
use super::*;

const PROTOCOL_MULTI: &str = "same frozen exhaustive subset rule; add Source/Target TRAIN48..63 except identical no-effect family5; full incumbent and parent actual resets plus every incumbent-matching legal one-shot fork; veto any lost verified outcome against either comparator; allow independently verified recovery from unresolved incumbent without efficiency credit, other unresolved trace must be identical; no new rows or fit; rank distinct recoveries before matched cost, require >=2 recoveries or strict cost wins; only evaluate fresh panels if justified candidate exists";
#[derive(Debug, Serialize)]
pub(super) struct Calibration {
    #[serde(skip)]
    pub(super) domain: Domain,
    domain_label: &'static str,
    pub(super) cases: Vec<Case>,
    pub(super) parent: Arm,
    pub(super) original: Arm,
    #[serde(skip)]
    pub(super) original_receipts: Option<CorpusV1>,
    branch_starts: usize,
}
fn calibrate(
    domain: Domain,
    p: &dyn Policy,
    o: &dyn Policy,
    rows: &[backend::Row],
) -> TransferResult<Calibration> {
    let ordinals: Vec<u16> = (48..64).filter(|i| i % 8 != 5).collect();
    let prior: BTreeSet<_> = (0..48)
        .map(|i| fixture_config_id(domain, Split::Train, i))
        .chain((0..192).map(|i| fixture_config_id(domain, Split::Holdout, i)))
        .collect();
    let configs: BTreeSet<_> = ordinals
        .iter()
        .map(|&i| fixture_config_id(domain, Split::Train, i))
        .collect();
    if configs.len() != ordinals.len() || !configs.is_disjoint(&prior) {
        return Err("cross-domain calibration overlaps prior configuration".into());
    }
    let mut cases = vec![];
    let mut base_episodes = vec![];
    let mut original_episodes = vec![];
    let mut branch_starts = 0;
    for &case in &ordinals {
        let base = run_episode(domain, Split::Train, case, p)?;
        validate_base_for_domain(domain, p, case, &base)?;
        if base.decisions.len() > MAX_SITES {
            return Err("calibration baseline exceeds bound".into());
        }
        let plan = plan_sites(&base, MAX_SITES)
            .into_iter()
            .filter(|s| {
                rows.iter().any(|r| {
                    matching_row(r, &base.decisions[s.index]) && r.alternative == s.alternative
                })
            })
            .collect::<Vec<_>>();
        if plan.len() > MAX_SITES {
            return Err("calibration overlapping row plan".into());
        }
        let branches = plan
            .into_iter()
            .map(|s| run_fork_for_domain(domain, p, case, &base, s))
            .collect::<TransferResult<Vec<_>>>()?;
        branch_starts += branches.len();
        original_episodes.push(run_episode(domain, Split::Train, case, o)?);
        base_episodes.push(base.clone());
        cases.push(Case {
            case,
            case_id: fixture_case_id(domain, Split::Train, case),
            configuration_sha256: fixture_config_id(domain, Split::Train, case),
            baseline: base,
            branches,
        });
    }
    let parent = Arm::from_ordinals(
        &CorpusV1::new(base_episodes)?,
        domain,
        Split::Train,
        &p.revision(),
        &ordinals,
    )?;
    let (original, original_receipts) = Arm::from_owned_episodes(
        original_episodes,
        domain,
        Split::Train,
        &o.revision(),
        &ordinals,
    )?;
    Ok(Calibration {
        domain,
        domain_label: match domain {
            Domain::Source => "source",
            Domain::Target => "target",
            Domain::Journal => "journal",
        },
        cases,
        parent,
        original,
        original_receipts: Some(original_receipts),
        branch_starts,
    })
}
#[derive(Debug, Serialize)]
struct Fresh {
    panel: Panel,
    candidate_vs_parent: Paired,
    candidate_vs_original: Paired,
    cost_vs_original: MatchedEfficiency,
}
fn fresh(domain: Domain, policies: &[&(dyn Policy + Sync)]) -> TransferResult<Fresh> {
    let (train, start, end) = if domain == Domain::Journal {
        (32, 144, 176)
    } else {
        (64, 192, 208)
    };
    let prior: BTreeSet<_> = (0..train)
        .map(|i| fixture_config_id(domain, Split::Train, i))
        .chain((0..start).map(|i| fixture_config_id(domain, Split::Holdout, i)))
        .collect();
    let panel = panel(
        domain,
        (start..end)
            .filter(|i| domain == Domain::Journal || i % 8 != 5)
            .collect(),
        policies,
        &prior,
    )?;
    let mut report = Fresh {
        candidate_vs_parent: paired(&panel.arms[2], &panel.arms[0])?,
        candidate_vs_original: paired(&panel.arms[2], &panel.arms[1])?,
        cost_vs_original: efficiency(&panel.arms[2], &panel.arms[1])?,
        panel,
    };
    report.panel.release_traces();
    Ok(report)
}
#[derive(Debug, Serialize)]
struct Candidate {
    capsule: CapsuleV1,
    train: Vec<Arm>,
    train_cost_vs_original: Vec<MatchedEfficiency>,
    fresh: Vec<Fresh>,
    heldout_starts: usize,
    replay_starts: usize,
    verdict: &'static str,
}
#[derive(Debug, Serialize)]
pub(in crate::skill_transfer) struct Report {
    schema: &'static str,
    protocol: &'static str,
    verdict: &'static str,
    active_in_core: bool,
    auto_approved: bool,
    selection: Selection,
    calibration: Vec<Calibration>,
    additional_calibration_starts: usize,
    candidate: Option<Candidate>,
    primary_history: super::history::Report,
    positive_permission: super::permission::Report,
    second_correction: super::second::Report,
    challenge_transfer: super::second::challenge::Report,
}
pub(in crate::skill_transfer) fn study(parent: &CapsuleV1, p: &Prepared) -> TransferResult<Report> {
    if p.rows.len() > MAX_ROWS
        || p.capsule.parent_sha256.as_deref() != Some(parent.digest()?.as_str())
    {
        return Err("multidomain parent mismatch".into());
    }
    let frozen = load(parent)?;
    let original = load(&p.capsule)?;
    let mut calibration = vec![
        calibrate(Domain::Source, &frozen, &original, &p.rows)?,
        calibrate(Domain::Target, &frozen, &original, &p.rows)?,
    ];
    let mut history_prepared = super::history::prepare(parent, p, &calibration)?;
    let additional_calibration_starts = calibration
        .iter()
        .map(|c| 2 * c.cases.len() + c.branch_starts)
        .sum();
    let mut groups = BTreeMap::new();
    let mut opts = append_options(&p.cases, &p.candidate_train, &p.rows, &mut groups)?;
    for c in &calibration {
        opts.extend(append_options(&c.cases, &c.original, &p.rows, &mut groups)?);
    }
    let selection = select_options(&p.rows, &opts, groups.len(), true)?;
    // Never open a new panel to hunt for a better-looking outcome when the
    // additional actual TRAIN constraints already veto any savings.
    let candidate = if selection.selected_rows == selection.full_rows {
        None
    } else {
        let rows = p
            .rows
            .iter()
            .enumerate()
            .filter(|(i, _)| selection.selected_mask & (1 << i) != 0)
            .map(|(_, r)| r.clone())
            .collect();
        let evidence = canonical_digest(
            "reflexcore.transfer.multidomain-cost-subset.v1",
            &(
                PROTOCOL,
                PROTOCOL_MULTI,
                p.capsule.digest()?,
                &p.evidence_sha256,
                &calibration,
                &selection,
            ),
        )?;
        let capsule = backend::build(parent, &evidence, rows)?;
        let policy = load(&capsule)?;
        let mut train = vec![];
        let mut train_cost = vec![];
        let mut offset = 0;
        for (domain, cases, control) in
            std::iter::once((Domain::Journal, p.cases.as_slice(), &p.candidate_train)).chain(
                calibration
                    .iter()
                    .map(|c| (c.domain, c.cases.as_slice(), &c.original)),
            )
        {
            let mut episodes = vec![];
            for (c, o) in cases.iter().zip(&opts[offset..offset + cases.len()]) {
                let expected = o.predicted(selection.selected_mask);
                let actual = run_episode(domain, Split::Train, c.case, &policy)?;
                if expected.decisions != actual.decisions
                    || expected.terminal != actual.terminal
                    || expected.interventions != actual.interventions
                {
                    return Err("multidomain cost replay differs from measured fork".into());
                }
                episodes.push(actual);
            }
            offset += cases.len();
            let ordinals = cases.iter().map(|c| c.case).collect::<Vec<_>>();
            let arm = Arm::from_ordinals(
                &CorpusV1::new(episodes)?,
                domain,
                Split::Train,
                &policy.revision(),
                &ordinals,
            )?;
            train_cost.push(efficiency(&arm, control)?);
            train.push(arm);
        }
        let policies: [&(dyn Policy + Sync); 3] = [&frozen, &original, &policy];
        let fresh = vec![
            fresh(Domain::Journal, &policies)?,
            fresh(Domain::Source, &policies)?,
            fresh(Domain::Target, &policies)?,
        ];
        let quality = fresh.iter().all(|d| {
            safe(&d.candidate_vs_parent)
                && safe(&d.candidate_vs_original)
                && d.panel.arms[2].totals.interventions == 0
        });
        let cost = &fresh[0].cost_vs_original;
        let passed = quality
            && fresh.iter().all(|d| {
                d.cost_vs_original.pareto_regressions == 0
                    && d.cost_vs_original.all_start_savings.iter().all(|&v| v >= 0)
            })
            && fresh[0].candidate_vs_parent.resolution_wins >= 2
            && cost.pareto_wins >= 2
            && cost.pareto_regressions == 0
            && cost.all_start_savings.iter().all(|&v| v >= 0)
            && cost.all_start_savings.iter().any(|&v| v > 0);
        let heldout_starts = 3 * fresh.iter().map(|d| d.panel.ordinals.len()).sum::<usize>();
        let replay_starts = train.iter().map(|a| a.totals.starts).sum();
        let verdict = if passed {
            "fixture_cost_quality_signal"
        } else if quality
            && fresh[0].candidate_vs_parent.resolution_wins >= 2
            && fresh
                .iter()
                .map(|d| d.candidate_vs_original.resolution_wins)
                .sum::<usize>()
                >= 2
        {
            "fixture_retention_recovery_signal_only"
        } else {
            "not_proven"
        };
        Some(Candidate {
            capsule,
            train,
            train_cost_vs_original: train_cost,
            fresh,
            heldout_starts,
            replay_starts,
            verdict,
        })
    };
    let verdict = candidate.as_ref().map_or(
        if selection.feasible_masks == 0 {
            "no_subset_preserves_both_controls"
        } else {
            "no_cost_safe_subset_on_multi_domain_train"
        },
        |c| c.verdict,
    );
    let mut positive_permission =
        super::permission::study(parent, p, &calibration, &history_prepared)?;
    for c in &mut calibration {
        c.original_receipts = None;
        c.parent.release_traces();
        c.original.release_traces();
    }
    history_prepared.release_receipts();
    let mut second_correction =
        super::second::study(parent, history_prepared.capsule(), &positive_permission)?;
    positive_permission.release_receipts();
    let challenge_transfer =
        super::second::challenge_study(parent, history_prepared.capsule(), &second_correction)?;
    second_correction.release_scratch();
    let primary_history = super::history::study(history_prepared, parent, &p.capsule)?;
    Ok(Report {
        schema: "reflexcore.transfer.contextual-multidomain-cost.v1",
        protocol: PROTOCOL_MULTI,
        verdict,
        active_in_core: false,
        auto_approved: false,
        selection,
        calibration,
        additional_calibration_starts,
        candidate,
        primary_history,
        positive_permission,
        second_correction,
        challenge_transfer,
    })
}
