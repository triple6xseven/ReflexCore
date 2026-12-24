//! Learn when NOT to take an already-qualified incumbent action, based only
//! on the last actual primary observation rather than current alternate
//! observation. All possible first retained incumbent rows were physically
//! measured in v11/v13. No new action, acquisition, or admission authority.
use super::*;
use crate::skill_transfer::policy::history_gate as history_backend;
const PROTOCOL_HISTORY:&str="v11 Journal16..31 + v13 Source/Target48..63 except5; all matching old-row visits including shadowed and adverse; skip to the next measured incumbent row or measured baseline; primary state/freshness from initial or latest completed Reobserve, never Wait/Alternate; erased control groups same visits by row only; per config worst support, two strict distinct gains, losses/censor/negative matched costs veto; one deviation total; replay full TRAIN before evaluation";
#[derive(Clone, Copy)]
struct Hit<'a> {
    row: usize,
    index: usize,
    primary: u8,
    episode: &'a EpisodeV1,
}
fn hits<'a>(c: &'a Case, rows: &[backend::Row]) -> TransferResult<Vec<Hit<'a>>> {
    let mut out = vec![];
    for (index, d) in c.baseline.decisions.iter().enumerate() {
        for (row, r) in rows.iter().enumerate().filter(|(_, r)| matching_row(r, d)) {
            let branch = c
                .branches
                .iter()
                .find(|f| f.spec.index == index && f.spec.alternative == r.alternative)
                .ok_or("history gate missing measured incumbent fork")?;
            let input = PolicyInput::new(&d.observation, &c.baseline.decisions[..index])?;
            out.push(Hit {
                row,
                index,
                primary: history_backend::primary_key(input),
                episode: &branch.episode,
            });
        }
    }
    if out.windows(2).any(|p| p[0].index >= p[1].index) {
        return Err("history gate overlapping incumbent hit".into());
    }
    Ok(out)
}
#[derive(Debug, Serialize)]
struct GateAudit {
    gate: history_backend::Gate,
    qualification: Option<backend::Qualification>,
    selected: bool,
}
#[derive(Debug, Serialize)]
struct Witness {
    row: usize,
    case_a: String,
    case_b: String,
    primary_a: u8,
    primary_b: u8,
    observation: Observation,
}
fn infer<'a>(
    cases: impl Iterator<Item = &'a Case>,
    rows: &[backend::Row],
    mode: history_backend::Mode,
) -> TransferResult<(Vec<GateAudit>, Vec<history_backend::Gate>, Vec<Witness>)> {
    let mut groups: BTreeMap<(usize, Option<u8>), BTreeMap<String, Accumulator>> = BTreeMap::new();
    let mut visits = vec![];
    let mut known = BTreeMap::new();
    for c in cases {
        for e in std::iter::once(&c.baseline).chain(c.branches.iter().map(|b| &b.episode)) {
            if eligible(e)
                && known
                    .insert(c.configuration_sha256.clone(), e.terminal)
                    .is_some_and(|prior| prior != e.terminal)
            {
                return Err("conflicting verified history terminal across config".into());
            }
        }
        let hs = hits(c, rows)?;
        for (i, h) in hs.iter().enumerate() {
            let next = hs.get(i + 1).map_or(&c.baseline, |n| n.episode);
            let primary = if mode == history_backend::Mode::PrimaryHistory {
                Some(h.primary)
            } else {
                None
            };
            // Accumulator drops matched cost summary when a config also
            // recovers a resolution. Preserve any adverse matched visit as
            // a sticky veto before aggregation; it must never be hidden.
            let cost_veto = eligible(h.episode)
                && eligible(next)
                && h.episode.terminal == next.terminal
                && savings(&h.episode.decisions, &next.decisions)
                    .iter()
                    .any(|&v| v < 0);
            groups
                .entry((h.row, primary))
                .or_default()
                .entry(c.configuration_sha256.clone())
                .or_default()
                .observe(h.episode, next, cost_veto)?;
            visits.push((
                c.case_id.clone(),
                h.row,
                h.primary,
                c.baseline.decisions[h.index].observation,
            ));
        }
    }
    let mut audits = vec![];
    let mut selected = vec![];
    for ((row, primary), support) in groups {
        let gate = history_backend::Gate {
            row,
            primary,
            support: support.into_iter().map(|(id, a)| a.finish(id)).collect(),
            permission_witnesses: vec![],
        };
        let qualification = history_backend::qualifies(&gate);
        if qualification.is_some() {
            selected.push(gate.clone());
        }
        audits.push(GateAudit {
            gate,
            qualification,
            selected: qualification.is_some(),
        });
    }
    let mut witnesses = vec![];
    if mode == history_backend::Mode::PrimaryHistory {
        let veto = |row, key| {
            selected
                .iter()
                .any(|g| g.row == row && g.primary == Some(key))
        };
        for (i, a) in visits.iter().enumerate() {
            for b in visits.iter().skip(i + 1) {
                if a.0 != b.0
                    && a.1 == b.1
                    && a.3 == b.3
                    && a.2 != b.2
                    && veto(a.1, a.2) != veto(b.1, b.2)
                {
                    witnesses.push(Witness {
                        row: a.1,
                        case_a: a.0.clone(),
                        case_b: b.0.clone(),
                        primary_a: a.2,
                        primary_b: b.2,
                        observation: a.3,
                    });
                    break;
                }
            }
            if witnesses.len() >= 16 {
                break;
            }
        }
    }
    Ok((audits, selected, witnesses))
}
#[derive(Debug, Serialize)]
struct Train {
    #[serde(skip)]
    receipts: Option<CorpusV1>,
    domain: &'static str,
    arm: Arm,
    vs_original: Paired,
    vs_parent: Paired,
    cost_vs_original: MatchedEfficiency,
}
fn label(d: Domain) -> &'static str {
    match d {
        Domain::Journal => "journal",
        Domain::Source => "source",
        Domain::Target => "target",
    }
}
fn replay(
    domain: Domain,
    cases: &[Case],
    parent: &Arm,
    original: &Arm,
    rows: &[backend::Row],
    gates: &[history_backend::Gate],
    mode: history_backend::Mode,
    policy: &dyn Policy,
) -> TransferResult<Train> {
    if cases.len() != original.cases.len() {
        return Err("history TRAIN control length mismatch".into());
    }
    let mut episodes = vec![];
    for (c, o) in cases.iter().zip(&original.cases) {
        let hs = hits(c, rows)?;
        if !same(hs.first().map_or(&c.baseline, |h| h.episode), o) {
            return Err("incumbent history lookup differs from actual TRAIN".into());
        }
        let expected = hs
            .iter()
            .find(|h| {
                !gates.iter().any(|g| {
                    g.row == h.row
                        && g.primary
                            == if mode == history_backend::Mode::PrimaryHistory {
                                Some(h.primary)
                            } else {
                                None
                            }
                })
            })
            .map_or(&c.baseline, |h| h.episode);
        let actual = run_episode(domain, Split::Train, c.case, policy)?;
        if actual.decisions != expected.decisions
            || actual.terminal != expected.terminal
            || actual.interventions != expected.interventions
        {
            return Err("history gate replay differs from measured one-shot branch".into());
        }
        episodes.push(actual);
    }
    let ordinals = cases.iter().map(|c| c.case).collect::<Vec<_>>();
    let (mut arm, corpus) = Arm::from_owned_episodes(
        episodes,
        domain,
        Split::Train,
        &policy.revision(),
        &ordinals,
    )?;
    let vs_original = paired(&arm, original)?;
    let vs_parent = paired(&arm, parent)?;
    let cost_vs_original = efficiency(&arm, original)?;
    arm.release_traces();
    Ok(Train {
        receipts: (mode == history_backend::Mode::PrimaryHistory).then_some(corpus),
        domain: label(domain),
        vs_original,
        vs_parent,
        cost_vs_original,
        arm,
    })
}
#[derive(Debug, Serialize)]
struct Variant {
    mode: history_backend::Mode,
    capsule: CapsuleV1,
    gates: Vec<history_backend::Gate>,
    audits: Vec<GateAudit>,
    train: Vec<Train>,
    exact_current_observation_witnesses: Vec<Witness>,
}
fn variant(
    parent: &Prepared,
    inventory: &CompactJson<'_, Vec<&Case>>,
    mode: history_backend::Mode,
) -> TransferResult<Variant> {
    let (audits, gates, witnesses) = infer(inventory.value().iter().copied(), &parent.rows, mode)?;
    let parent_digest = parent.capsule.digest()?;
    let evidence = canonical_tuple_digest(
        "reflexcore.transfer.primary-history-evidence.v1",
        &[
            TupleField::Value(CompactJson::new(&PROTOCOL_HISTORY)?.part()),
            TupleField::Value(CompactJson::new(&parent_digest)?.part()),
            TupleField::Value(CompactJson::new(&parent.evidence_sha256)?.part()),
            TupleField::Value(CompactJson::new(&mode)?.part()),
            TupleField::Value(inventory.part()),
            TupleField::Value(CompactJson::new(&audits)?.part()),
        ],
    )?;
    let capsule = history_backend::build(&parent.capsule, &evidence, mode, gates.clone())?;
    Ok(Variant {
        mode,
        capsule,
        gates,
        audits,
        train: vec![],
        exact_current_observation_witnesses: witnesses,
    })
}
fn replay_variant(
    parent: &Prepared,
    calibration: &[multidomain::Calibration],
    variant: &mut Variant,
) -> TransferResult<()> {
    let capsule = &variant.capsule;
    let gates = &variant.gates;
    let mode = variant.mode;
    let policy = load(&capsule)?;
    let mut train = vec![replay(
        Domain::Journal,
        &parent.cases,
        &parent.parent_train,
        &parent.candidate_train,
        &parent.rows,
        &gates,
        mode,
        &policy,
    )?];
    for c in calibration {
        train.push(replay(
            c.domain,
            &c.cases,
            &c.parent,
            &c.original,
            &parent.rows,
            &gates,
            mode,
            &policy,
        )?);
    }
    variant.train = train;
    Ok(())
}
pub(super) struct PreparedHistory {
    history: Variant,
    erased: Variant,
    original_sha256: String,
}
impl PreparedHistory {
    pub(super) fn capsule(&self) -> &CapsuleV1 {
        &self.history.capsule
    }
    pub(super) fn measured(&self, d: Domain) -> TransferResult<(&Arm, &CorpusV1)> {
        let t = self
            .history
            .train
            .iter()
            .find(|t| t.domain == label(d))
            .ok_or("missing actual history TRAIN control")?;
        Ok((
            &t.arm,
            t.receipts
                .as_ref()
                .ok_or("history TRAIN receipts unavailable")?,
        ))
    }
    pub(super) fn release_receipts(&mut self) {
        for t in &mut self.history.train {
            t.receipts = None;
        }
    }
}
pub(super) fn prepare(
    parent: &CapsuleV1,
    p: &Prepared,
    calibration: &[multidomain::Calibration],
) -> TransferResult<PreparedHistory> {
    if p.capsule.parent_sha256.as_deref() != Some(parent.digest()?.as_str())
        || calibration.len() != 2
        || p.rows.len() > MAX_ROWS
    {
        return Err("invalid primary-history TRAIN allocation".into());
    }
    let (mut history, mut erased) = {
        let cases = p
            .cases
            .iter()
            .chain(calibration.iter().flat_map(|c| c.cases.iter()))
            .collect::<Vec<_>>();
        let inventory = CompactJson::new(&cases)?;
        (
            variant(p, &inventory, history_backend::Mode::PrimaryHistory)?,
            variant(p, &inventory, history_backend::Mode::Erased)?,
        )
    };
    replay_variant(p, calibration, &mut history)?;
    replay_variant(p, calibration, &mut erased)?;
    Ok(PreparedHistory {
        history,
        erased,
        original_sha256: p.capsule.digest()?,
    })
}
#[derive(Debug, Serialize)]
struct Fresh {
    domain: &'static str,
    panel: Panel,
    vs_parent: Paired,
    vs_original: Paired,
    vs_erased: Paired,
    cost_vs_original: MatchedEfficiency,
    cost_vs_erased: MatchedEfficiency,
}
fn fresh(domain: Domain, policies: &[&(dyn Policy + Sync)]) -> TransferResult<Fresh> {
    let (train, start, end) = if domain == Domain::Journal {
        (32, 176, 208)
    } else {
        (64, 208, 224)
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
        domain: label(domain),
        vs_parent: paired(&panel.arms[3], &panel.arms[0])?,
        vs_original: paired(&panel.arms[3], &panel.arms[1])?,
        vs_erased: paired(&panel.arms[3], &panel.arms[2])?,
        cost_vs_original: efficiency(&panel.arms[3], &panel.arms[1])?,
        cost_vs_erased: efficiency(&panel.arms[3], &panel.arms[2])?,
        panel,
    };
    report.panel.release_traces();
    Ok(report)
}
// Independent configurations from the same calibration families. The
// fixture labels this schedule Train, but this explicitly reserved allocation
// is evaluation-only: no row selection, fit or new logical support. Compare
// the unchanged frozen policy after the distinct-family panel; do not expose
// these results to the learner or describe them as novel-family transfer.
fn calibration_family_validation(
    domain: Domain,
    policies: &[&(dyn Policy + Sync)],
) -> TransferResult<Fresh> {
    let (begin, end, prior_holdout) = if domain == Domain::Journal {
        (32, 48, 208)
    } else {
        (64, 80, 224)
    };
    let ordinals: Vec<u16> = (begin..end).filter(|i| i % 8 != 5).collect();
    let prior: BTreeSet<_> = (0..begin)
        .map(|i| fixture_config_id(domain, Split::Train, i))
        .chain((0..prior_holdout).map(|i| fixture_config_id(domain, Split::Holdout, i)))
        .collect();
    let configs: BTreeSet<_> = ordinals
        .iter()
        .map(|&i| fixture_config_id(domain, Split::Train, i))
        .collect();
    if configs.len() != ordinals.len() || !configs.is_disjoint(&prior) {
        return Err("same-family history validation overlaps prior effective config".into());
    }
    let manifest_sha256 = canonical_digest(
        "reflexcore.transfer.primary-history-reserved-validation.v1",
        &ordinals
            .iter()
            .map(|&i| {
                (
                    i,
                    fixture_case_id(domain, Split::Train, i),
                    fixture_config_id(domain, Split::Train, i),
                )
            })
            .collect::<Vec<_>>(),
    )?;
    let arms = policies
        .iter()
        .map(|p| Arm::collect_ordinals(domain, Split::Train, &ordinals, *p))
        .collect::<TransferResult<Vec<_>>>()?;
    for i in 0..ordinals.len() {
        let mut terminal = None;
        for arm in &arms {
            let c = &arm.cases[i];
            if c.autonomous_resolution()
                && terminal.replace(c.outcome).is_some_and(|o| o != c.outcome)
            {
                return Err("conflicting validation terminal".into());
            }
        }
    }
    let panel = Panel {
        ordinals,
        manifest_sha256,
        arms,
    };
    let mut report = Fresh {
        domain: label(domain),
        vs_parent: paired(&panel.arms[3], &panel.arms[0])?,
        vs_original: paired(&panel.arms[3], &panel.arms[1])?,
        vs_erased: paired(&panel.arms[3], &panel.arms[2])?,
        cost_vs_original: efficiency(&panel.arms[3], &panel.arms[1])?,
        cost_vs_erased: efficiency(&panel.arms[3], &panel.arms[2])?,
        panel,
    };
    report.panel.release_traces();
    Ok(report)
}
#[derive(Debug, Serialize)]
pub(in crate::skill_transfer) struct Report {
    schema: &'static str,
    scope: &'static str,
    protocol: &'static str,
    verdict: &'static str,
    active_in_core: bool,
    auto_approved: bool,
    additional_acquisition_starts: usize,
    additional_train_starts: usize,
    heldout_starts: usize,
    train_qualified: bool,
    same_family_validation_starts: usize,
    same_family_resolution_signal: bool,
    same_family_incumbent_relative_recovery_only: bool,
    same_family_validation: Vec<Fresh>,
    history: Variant,
    erased: Variant,
    fresh: Vec<Fresh>,
}
pub(super) fn study(
    p: PreparedHistory,
    parent: &CapsuleV1,
    original: &CapsuleV1,
) -> TransferResult<Report> {
    if original.digest()? != p.original_sha256
        || original.parent_sha256.as_deref() != Some(parent.digest()?.as_str())
    {
        return Err("primary-history frozen parent mismatch".into());
    }
    let (base, old, erased, history) = (
        load(parent)?,
        load(original)?,
        load(&p.erased.capsule)?,
        load(&p.history.capsule)?,
    );
    let policies: [&(dyn Policy + Sync); 4] = [&base, &old, &erased, &history];
    let train_qualified = !p.history.gates.is_empty()
        && p.history.train.iter().all(|t| {
            safe(&t.vs_original) && safe(&t.vs_parent) && t.cost_vs_original.pareto_regressions == 0
        });
    let fresh = if train_qualified {
        vec![
            fresh(Domain::Journal, &policies)?,
            fresh(Domain::Source, &policies)?,
            fresh(Domain::Target, &policies)?,
        ]
    } else {
        vec![]
    };
    let safe_all = fresh.iter().all(|f| {
        safe(&f.vs_parent)
            && safe(&f.vs_original)
            && safe(&f.vs_erased)
            && f.panel.arms[3].totals.interventions == 0
    });
    let changed = fresh
        .iter()
        .map(|f| f.vs_erased.different_intent_same_observation)
        .sum::<usize>();
    let wins_old = fresh
        .iter()
        .map(|f| f.vs_original.resolution_wins)
        .sum::<usize>();
    let wins_erased = fresh
        .iter()
        .map(|f| f.vs_erased.resolution_wins)
        .sum::<usize>();
    let cost_safe = fresh.iter().all(|f| {
        [&f.cost_vs_original, &f.cost_vs_erased]
            .iter()
            .all(|c| c.pareto_regressions == 0 && c.all_start_savings.iter().all(|&v| v >= 0))
    });
    let cost_wins_old = fresh
        .iter()
        .map(|f| f.cost_vs_original.pareto_wins)
        .sum::<usize>();
    let cost_wins_erased = fresh
        .iter()
        .map(|f| f.cost_vs_erased.pareto_wins)
        .sum::<usize>();
    let verdict = if !train_qualified {
        "train_gate_failed"
    } else if safe_all && changed > 0 && wins_old >= 2 && wins_erased >= 2 {
        "fixture_history_resolution_signal"
    } else if safe_all && changed > 0 && cost_safe && cost_wins_old >= 2 && cost_wins_erased >= 2 {
        "fixture_history_cost_signal"
    } else {
        "not_proven"
    };
    let additional_train_starts = p
        .history
        .train
        .iter()
        .chain(&p.erased.train)
        .map(|a| a.arm.totals.starts)
        .sum();
    let heldout_starts = fresh.iter().map(|f| f.panel.ordinals.len() * 4).sum();
    let same_family_validation = if train_qualified {
        vec![
            calibration_family_validation(Domain::Journal, &policies)?,
            calibration_family_validation(Domain::Source, &policies)?,
            calibration_family_validation(Domain::Target, &policies)?,
        ]
    } else {
        vec![]
    };
    let same_family_validation_starts = same_family_validation
        .iter()
        .map(|f| f.panel.ordinals.len() * 4)
        .sum();
    let same_family_resolution_signal = train_qualified
        && same_family_validation.iter().all(|f| {
            safe(&f.vs_parent)
                && safe(&f.vs_original)
                && safe(&f.vs_erased)
                && f.panel.arms[3].totals.interventions == 0
        })
        && same_family_validation
            .iter()
            .map(|f| f.vs_original.resolution_wins)
            .sum::<usize>()
            >= 2
        && same_family_validation
            .iter()
            .map(|f| f.vs_erased.resolution_wins)
            .sum::<usize>()
            >= 2
        && same_family_validation
            .iter()
            .map(|f| f.vs_erased.different_intent_same_observation)
            .sum::<usize>()
            > 0;
    // Descriptive improvement relative to both learned controls does not
    // erase existing losses against the original table parent.
    let same_family_incumbent_relative_recovery_only = train_qualified
        && same_family_validation.iter().all(|f| {
            safe(&f.vs_original) && safe(&f.vs_erased) && f.panel.arms[3].totals.interventions == 0
        })
        && same_family_validation
            .iter()
            .map(|f| f.vs_original.resolution_wins)
            .sum::<usize>()
            >= 2
        && same_family_validation
            .iter()
            .map(|f| f.vs_erased.resolution_wins)
            .sum::<usize>()
            >= 2
        && same_family_validation
            .iter()
            .map(|f| f.vs_erased.different_intent_same_observation)
            .sum::<usize>()
            > 0;
    Ok(Report{schema:"reflexcore.transfer.primary-history-study.v1",scope:"same measured incumbent alternatives; no new observation action, hidden domain identifier, active probe, game or activation; arms parent/incumbent/erased/primary-history",protocol:PROTOCOL_HISTORY,verdict,active_in_core:false,auto_approved:false,additional_acquisition_starts:0,additional_train_starts,heldout_starts,train_qualified,same_family_validation_starts,same_family_resolution_signal,same_family_incumbent_relative_recovery_only,same_family_validation,history:p.history,erased:p.erased,fresh})
}
