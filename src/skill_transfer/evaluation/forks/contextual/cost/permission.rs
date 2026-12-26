//! Positive admission of a measured one-shot preference. Old veto evidence
//! is intentionally not reusable as permission: it has the opposite sign.
use super::*;
use crate::skill_transfer::policy::history_gate as gate;

const PROTOCOL: &str = "positive permission v1: frozen table versus original-row one-shot fork; all matching TRAIN sites incl shadowed, complete legal siblings at those sites; no partial inventory; sticky adverse/censored/sibling veto, >=2 strict distinct configs across >=2 domains; group row and primary history or erased, no domain feature; unmatched defaults table; exact first permitted branch replay; prior v14 panels never used for fit; independent frozen evaluation";

#[derive(Debug, Serialize)]
struct Inventory {
    #[serde(skip)]
    domain: Domain,
    label: &'static str,
    cases: Vec<Case>,
    baseline_starts: usize,
    sibling_starts: usize,
}
fn label(d: Domain) -> &'static str {
    match d {
        Domain::Journal => "journal",
        Domain::Source => "source",
        Domain::Target => "target",
    }
}
fn calibration_start(d: Domain) -> u16 {
    if d == Domain::Journal {
        48
    } else {
        80
    }
}
fn heldout_start(d: Domain) -> u16 {
    if d == Domain::Journal {
        208
    } else {
        224
    }
}
fn prior(d: Domain, end_train: u16) -> BTreeSet<String> {
    (0..end_train)
        .map(|i| fixture_config_id(d, Split::Train, i))
        .chain((0..heldout_start(d)).map(|i| fixture_config_id(d, Split::Holdout, i)))
        .collect()
}
fn reserved(begin: u16) -> Vec<u16> {
    (begin..begin + 16).filter(|i| i % 8 != 5).collect()
}
fn verify_allocation(
    d: Domain,
    ord: &[u16],
    split: Split,
    prior: &BTreeSet<String>,
) -> TransferResult<BTreeSet<String>> {
    let keys: BTreeSet<_> = ord
        .iter()
        .map(|&i| fixture_config_id(d, split, i))
        .collect();
    if keys.len() != ord.len() || !keys.is_disjoint(prior) {
        return Err("positive permission allocation overlaps prior effective configs".into());
    }
    Ok(keys)
}
fn collect(
    d: Domain,
    old: &[Case],
    parent: &dyn Policy,
    rows: &[backend::Row],
) -> TransferResult<Inventory> {
    let begin = calibration_start(d);
    let added = reserved(begin);
    let mut used = prior(d, begin);
    used.extend(verify_allocation(d, &added, Split::Train, &used)?);
    let validation = reserved(begin + 16);
    used.extend(verify_allocation(d, &validation, Split::Train, &used)?);
    let h = heldout_start(d);
    let ord: Vec<_> = (h..h + if d == Domain::Journal { 32 } else { 16 })
        .filter(|i| d == Domain::Journal || i % 8 != 5)
        .collect();
    verify_allocation(d, &ord, Split::Holdout, &used)?;
    let mut cases = vec![];
    let mut starts = 0;
    for (case, existing) in old
        .iter()
        .map(|c| (c.case, Some(c)))
        .chain(added.iter().map(|&i| (i, None)))
    {
        let base = match existing {
            Some(c) => c.baseline.clone(),
            None => run_episode(d, Split::Train, case, parent)?,
        };
        validate_base_for_domain(d, parent, case, &base)?;
        if base.decisions.len() > MAX_SITES {
            return Err("permission baseline exceeds bound".into());
        }
        let plan = plan_sites(&base, MAX_SITES)
            .into_iter()
            .filter(|s| {
                rows.iter()
                    .any(|r| matching_row(r, &base.decisions[s.index]))
            })
            .collect::<Vec<_>>();
        let mut branches = vec![];
        for spec in plan {
            let branch = if let Some(b) =
                existing.and_then(|c| c.branches.iter().find(|b| b.spec == spec))
            {
                BranchReceipt {
                    spec,
                    episode: b.episode.clone(),
                }
            } else {
                starts += 1;
                run_fork_for_domain(d, parent, case, &base, spec)?
            };
            validate_branch_for_domain(d, parent, case, &base, spec, &branch)?;
            branches.push(branch);
        }
        if branches.len() > MAX_SITES * 2 {
            return Err("permission branch bound".into());
        }
        cases.push(Case {
            case,
            case_id: fixture_case_id(d, Split::Train, case),
            configuration_sha256: fixture_config_id(d, Split::Train, case),
            baseline: base,
            branches,
        });
    }
    Ok(Inventory {
        domain: d,
        label: label(d),
        cases,
        baseline_starts: added.len(),
        sibling_starts: starts,
    })
}
#[derive(Debug, Serialize)]
struct Audit {
    gate: gate::Gate,
    strict_domains: Vec<&'static str>,
    selected: bool,
}
fn infer(
    inventories: &[Inventory],
    rows: &[backend::Row],
    mode: gate::Mode,
) -> TransferResult<(Vec<Audit>, Vec<gate::Gate>)> {
    let mut groups: BTreeMap<(usize, Option<u8>), BTreeMap<String, (&'static str, Accumulator)>> =
        BTreeMap::new();
    let mut known = BTreeMap::new();
    for inventory in inventories {
        for c in &inventory.cases {
            for e in std::iter::once(&c.baseline).chain(c.branches.iter().map(|b| &b.episode)) {
                if eligible(e)
                    && known
                        .insert(c.configuration_sha256.clone(), e.terminal)
                        .is_some_and(|o| o != e.terminal)
                {
                    return Err("conflicting independent permission terminal".into());
                }
            }
            for (index, d) in c.baseline.decisions.iter().enumerate() {
                for (row, r) in rows.iter().enumerate().filter(|(_, r)| matching_row(r, d)) {
                    let branch = c
                        .branches
                        .iter()
                        .find(|b| b.spec.index == index && b.spec.alternative == r.alternative)
                        .ok_or("missing permission branch")?;
                    let input = PolicyInput::new(&d.observation, &c.baseline.decisions[..index])?;
                    let primary = mode.uses_history().then(|| gate::primary_key(input));
                    let siblings = c
                        .branches
                        .iter()
                        .filter(|b| b.spec.index == index && b.spec != branch.spec);
                    let adverse = eligible(&c.baseline)
                        && eligible(&branch.episode)
                        && savings(&c.baseline.decisions, &branch.episode.decisions)
                            .iter()
                            .any(|&v| v < 0);
                    let veto = adverse
                        || siblings
                            .into_iter()
                            .any(|b| dominates(&b.episode, &branch.episode));
                    groups
                        .entry((row, primary))
                        .or_default()
                        .entry(c.configuration_sha256.clone())
                        .or_insert_with(|| (inventory.label, Accumulator::default()))
                        .1
                        .observe(&c.baseline, &branch.episode, veto)?;
                }
            }
        }
    }
    let mut audit = vec![];
    let mut selected = vec![];
    for ((row, primary), group) in groups {
        let mut labels = BTreeMap::new();
        let mut support = vec![];
        for (id, (d, a)) in group {
            labels.insert(id.clone(), d);
            support.push(a.finish(id));
        }
        let mut g = gate::Gate {
            row,
            primary,
            support,
            permission_witnesses: vec![],
        };
        if let Some(q) = gate::qualifies(&g) {
            g.permission_witnesses = g
                .support
                .iter()
                .filter(|s| gate::strict_support(s, q))
                .map(|s| gate::PermissionWitness {
                    configuration_sha256: s.configuration_sha256.clone(),
                    domain: labels[&s.configuration_sha256].into(),
                })
                .collect();
        }
        let domains = g
            .permission_witnesses
            .iter()
            .map(|w| labels[&w.configuration_sha256])
            .collect::<BTreeSet<_>>();
        let allowed = gate::qualifies_permission(&g);
        if allowed {
            selected.push(g.clone());
        }
        audit.push(Audit {
            gate: g,
            strict_domains: domains.into_iter().collect(),
            selected: allowed,
        });
    }
    Ok((audit, selected))
}
#[derive(Debug, Serialize)]
struct Variant {
    capsule: CapsuleV1,
    gates: Vec<gate::Gate>,
    audits: Vec<Audit>,
}
fn variant(
    p: &Prepared,
    inventory: &CompactJson<'_, [Inventory]>,
    mode: gate::Mode,
) -> TransferResult<Variant> {
    let (audits, gates) = infer(inventory.value(), &p.rows, mode)?;
    let parent_digest = p.capsule.digest()?;
    let digest = canonical_tuple_digest(
        "reflexcore.transfer.positive-permission-evidence.v1",
        &[
            TupleField::Value(CompactJson::new(&PROTOCOL)?.part()),
            TupleField::Value(CompactJson::new(&parent_digest)?.part()),
            TupleField::Value(CompactJson::new(&mode)?.part()),
            TupleField::Value(inventory.part()),
            TupleField::Value(CompactJson::new(&audits)?.part()),
        ],
    )?;
    let capsule = gate::build(&p.capsule, &digest, mode, gates.clone())?;
    Ok(Variant {
        capsule,
        gates,
        audits,
    })
}
fn expected<'a>(
    c: &'a Case,
    rows: &[backend::Row],
    gates: &[gate::Gate],
    mode: gate::Mode,
) -> TransferResult<&'a EpisodeV1> {
    for (index, d) in c.baseline.decisions.iter().enumerate() {
        let input = PolicyInput::new(&d.observation, &c.baseline.decisions[..index])?;
        let primary = mode.uses_history().then(|| gate::primary_key(input));
        for (row, r) in rows.iter().enumerate().filter(|(_, r)| matching_row(r, d)) {
            if gates.iter().any(|g| g.row == row && g.primary == primary) {
                return c
                    .branches
                    .iter()
                    .find(|b| b.spec.index == index && b.spec.alternative == r.alternative)
                    .map(|b| &b.episode)
                    .ok_or_else(|| "selected unmeasured permission branch".into());
            }
        }
    }
    Ok(&c.baseline)
}
#[derive(Debug, Serialize)]
struct Comparison {
    #[serde(skip)]
    first_receipts: Option<CorpusV1>,
    #[serde(skip)]
    physical_replays: usize,
    #[serde(skip)]
    reused_controls: usize,
    domain: &'static str,
    panel: Panel,
    vs_parent: Paired,
    vs_original: Paired,
    vs_history: Paired,
    vs_erased: Paired,
    cost_vs_parent: MatchedEfficiency,
    cost_vs_history: MatchedEfficiency,
}
pub(super) fn verify_outcomes<'a>(
    verified: impl Iterator<Item = (&'a str, Outcome)>,
) -> TransferResult<()> {
    let mut known = BTreeMap::new();
    for (configuration, outcome) in verified {
        if known
            .insert(configuration, outcome)
            .is_some_and(|prior| prior != outcome)
        {
            return Err("conflicting independently verified permission outcomes".into());
        }
    }
    Ok(())
}
fn compare(d: Domain, panel: Panel) -> TransferResult<Comparison> {
    let a = &panel.arms;
    // Include every actual control and duplicate effective configuration,
    // not just baseline/fork acquisition. A confirmed vs mismatched result
    // is an integrity failure even if both count as resolved in a score.
    verify_outcomes(
        a.iter()
            .flat_map(|arm| arm.cases.iter())
            .filter(|c| c.autonomous_resolution())
            .map(|c| (c.configuration_sha256.as_str(), c.outcome)),
    )?;
    Ok(Comparison {
        first_receipts: None,
        physical_replays: 0,
        reused_controls: 0,
        domain: label(d),
        vs_parent: paired(&a[4], &a[0])?,
        vs_original: paired(&a[4], &a[1])?,
        vs_history: paired(&a[4], &a[2])?,
        vs_erased: paired(&a[4], &a[3])?,
        cost_vs_parent: efficiency(&a[4], &a[0])?,
        cost_vs_history: efficiency(&a[4], &a[2])?,
        panel,
    })
}
// Reuse only actual, immutable in-process receipts for the same frozen
// TRAIN allocation, revision, corpus digest and case identities. Imported or
// reconstructed episodes cannot enter through this private path.
fn validate_reused_control(
    d: Domain,
    ord: &[u16],
    revision: &str,
    arm: &Arm,
    corpus: &CorpusV1,
) -> TransferResult<()> {
    if corpus.episodes.len() != ord.len()
        || arm.cases.len() != ord.len()
        || arm.policy_sha256 != revision
        || corpus.digest()? != arm.corpus_sha256
    {
        return Err("permission reused control allocation or digest mismatch".into());
    }
    if ord
        .iter()
        .zip(&corpus.episodes)
        .zip(&arm.cases)
        .any(|((&i, e), c)| {
            usize::from(i) != c.case
                || c.case_id != fixture_case_id(d, Split::Train, i)
                || c.configuration_sha256 != fixture_config_id(d, Split::Train, i)
                || c.episode_id != e.episode_id
                || !matches_fixture_case(e, d, Split::Train, i, revision)
                || c.outcome != e.terminal
                || c.interventions != e.interventions
                || c.decisions != e.decisions.len()
        })
    {
        return Err("permission reused control immutable case mismatch".into());
    }
    Ok(())
}
fn train(
    inv: &Inventory,
    p: &Prepared,
    policies: &[&(dyn Policy + Sync)],
    positive: &Variant,
    erased: &Variant,
    original_control: (&Arm, &CorpusV1),
    first_control: (&Arm, &CorpusV1),
) -> TransferResult<Comparison> {
    let ord = inv.cases.iter().map(|c| c.case).collect::<Vec<_>>();
    let d = inv.domain;
    let old_len = inv
        .cases
        .len()
        .checked_sub(inv.baseline_starts)
        .ok_or("permission old allocation underflow")?;
    validate_reused_control(
        d,
        &ord[..old_len],
        &policies[1].revision(),
        original_control.0,
        original_control.1,
    )?;
    validate_reused_control(
        d,
        &ord[..old_len],
        &policies[2].revision(),
        first_control.0,
        first_control.1,
    )?;
    let mut arms = vec![];
    let mut first_receipts = None;
    let mut physical_replays = 0;
    let mut reused_controls = 0;
    for (i, policy) in policies.iter().enumerate() {
        let mut episodes = vec![];
        for (index, c) in inv.cases.iter().enumerate() {
            let actual = match i {
                0 => c.baseline.clone(),
                1 if index < old_len => {
                    reused_controls += 1;
                    original_control.1.episodes[index].clone()
                }
                2 if index < old_len => {
                    reused_controls += 1;
                    first_control.1.episodes[index].clone()
                }
                _ => {
                    physical_replays += 1;
                    run_episode(d, Split::Train, c.case, *policy)?
                }
            };
            if i >= 3 {
                let (v, mode) = if i == 3 {
                    (erased, gate::Mode::ErasedPermission)
                } else {
                    (positive, gate::Mode::PrimaryPermission)
                };
                let e = expected(c, &p.rows, &v.gates, mode)?;
                if actual.decisions != e.decisions
                    || actual.terminal != e.terminal
                    || actual.interventions != e.interventions
                {
                    return Err(
                        "positive full TRAIN replay differs from measured first permitted branch"
                            .into(),
                    );
                }
            }
            episodes.push(actual);
        }
        let (arm, corpus) =
            Arm::from_owned_episodes(episodes, d, Split::Train, &policy.revision(), &ord)?;
        arms.push(arm);
        if i == 2 {
            first_receipts = Some(corpus);
        }
    }
    let mut comparison = compare(
        d,
        Panel {
            manifest_sha256: canonical_digest(
                "reflexcore.transfer.permission-train.v1",
                &inv.cases,
            )?,
            ordinals: ord,
            arms,
        },
    )?;
    comparison.first_receipts = first_receipts;
    comparison.physical_replays = physical_replays;
    comparison.reused_controls = reused_controls;
    Ok(comparison)
}
fn fresh(
    d: Domain,
    policies: &[&(dyn Policy + Sync)],
    same_family: bool,
) -> TransferResult<Comparison> {
    let begin = calibration_start(d) + 16;
    let prior = prior(d, begin);
    if same_family {
        let ord = reserved(begin);
        verify_allocation(d, &ord, Split::Train, &prior)?;
        let arms = policies
            .iter()
            .map(|p| Arm::collect_ordinals(d, Split::Train, &ord, *p))
            .collect::<TransferResult<Vec<_>>>()?;
        compare(
            d,
            Panel {
                manifest_sha256: canonical_digest(
                    "reflexcore.transfer.permission-reserved.v1",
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
        )
    } else {
        let mut prior = prior;
        prior.extend(
            reserved(begin)
                .iter()
                .map(|&i| fixture_config_id(d, Split::Train, i)),
        );
        let h = heldout_start(d);
        compare(
            d,
            panel(
                d,
                (h..h + if d == Domain::Journal { 32 } else { 16 })
                    .filter(|i| d == Domain::Journal || i % 8 != 5)
                    .collect(),
                policies,
                &prior,
            )?,
        )
    }
}
fn no_losses(d: &Comparison) -> bool {
    safe(&d.vs_parent)
        && safe(&d.vs_original)
        && safe(&d.vs_history)
        && d.panel.arms[4].totals.interventions == 0
}
#[derive(Debug, Serialize)]
pub(in crate::skill_transfer) struct Report {
    schema: &'static str,
    protocol: &'static str,
    active_in_core: bool,
    auto_approved: bool,
    verdict: &'static str,
    new_baseline_starts: usize,
    new_branch_starts: usize,
    train_replay_starts: usize,
    reused_train_control_starts: usize,
    heldout_starts: usize,
    same_family_starts: usize,
    train_qualified: bool,
    distinct_train_configurations: usize,
    reused_baseline_starts: usize,
    reused_branch_starts: usize,
    same_family_parent_safe: bool,
    same_family_incumbent_safe: bool,
    inventory: Vec<Inventory>,
    positive: Variant,
    erased: Variant,
    train: Vec<Comparison>,
    heldout: Vec<Comparison>,
    same_family: Vec<Comparison>,
}
impl Report {
    pub(super) fn release_receipts(&mut self) {
        for c in &mut self.train {
            c.first_receipts = None;
        }
    }
    pub(super) fn table_cases(&self, domain: Domain) -> TransferResult<&[Case]> {
        Ok(&self
            .inventory
            .iter()
            .find(|i| i.domain == domain)
            .ok_or("missing table training cohort")?
            .cases)
    }
    pub(super) fn positive_capsule(&self) -> &CapsuleV1 {
        &self.positive.capsule
    }
    pub(super) fn measured_first_training(
        &self,
        domain: Domain,
    ) -> TransferResult<(&[u16], &[EpisodeV1])> {
        let t = self
            .train
            .iter()
            .find(|t| t.domain == label(domain))
            .ok_or("missing first policy receipts")?;
        Ok((
            &t.panel.ordinals,
            &t.first_receipts
                .as_ref()
                .ok_or("missing actual first policy corpus")?
                .episodes,
        ))
    }
}
pub(super) fn study(
    parent: &CapsuleV1,
    p: &Prepared,
    calibration: &[multidomain::Calibration],
    history: &super::history::PreparedHistory,
) -> TransferResult<Report> {
    let base = load(parent)?;
    let original = load(&p.capsule)?;
    let historic = load(history.capsule())?;
    let mut inventory = vec![collect(Domain::Journal, &p.cases, &base, &p.rows)?];
    for c in calibration {
        inventory.push(collect(c.domain, &c.cases, &base, &p.rows)?);
    }
    let (positive, erased) = {
        let shared = CompactJson::new(inventory.as_slice())?;
        (
            variant(p, &shared, gate::Mode::PrimaryPermission)?,
            variant(p, &shared, gate::Mode::ErasedPermission)?,
        )
    };
    let new = load(&positive.capsule)?;
    let control = load(&erased.capsule)?;
    let policies: [&(dyn Policy + Sync); 5] = [&base, &original, &historic, &control, &new];
    let mut train = inventory
        .iter()
        .map(|i| {
            let original = if i.domain == Domain::Journal {
                (
                    &p.candidate_train,
                    p.candidate_receipts
                        .as_ref()
                        .ok_or("missing actual contextual control receipts")?,
                )
            } else {
                let c = calibration
                    .iter()
                    .find(|c| c.domain == i.domain)
                    .ok_or("missing original control cohort")?;
                (
                    &c.original,
                    c.original_receipts
                        .as_ref()
                        .ok_or("missing actual original control receipts")?,
                )
            };
            train(
                i,
                p,
                &policies,
                &positive,
                &erased,
                original,
                history.measured(i.domain)?,
            )
        })
        .collect::<TransferResult<Vec<_>>>()?;
    let train_qualified = !positive.gates.is_empty()
        && train
            .iter()
            .all(|d| no_losses(d) && d.cost_vs_parent.pareto_regressions == 0)
        && train
            .iter()
            .map(|d| d.cost_vs_parent.pareto_wins + d.vs_parent.resolution_wins)
            .sum::<usize>()
            >= 2;
    let domains = [Domain::Journal, Domain::Source, Domain::Target];
    let (mut heldout, mut same_family) = if train_qualified {
        (
            domains
                .iter()
                .map(|&d| fresh(d, &policies, false))
                .collect::<TransferResult<Vec<_>>>()?,
            domains
                .iter()
                .map(|&d| fresh(d, &policies, true))
                .collect::<TransferResult<Vec<_>>>()?,
        )
    } else {
        (vec![], vec![])
    };
    let verdict = if !train_qualified {
        "train_gate_failed"
    } else if heldout
        .iter()
        .chain(&same_family)
        .all(|d| no_losses(d) && safe(&d.vs_erased))
        && heldout
            .iter()
            .map(|d| d.vs_erased.resolution_wins)
            .sum::<usize>()
            >= 2
        && heldout
            .iter()
            .map(|d| d.vs_erased.different_intent_same_observation)
            .sum::<usize>()
            > 0
        && heldout
            .iter()
            .map(|d| d.vs_history.resolution_wins)
            .sum::<usize>()
            >= 2
        && heldout
            .iter()
            .map(|d| d.vs_parent.resolution_wins)
            .sum::<usize>()
            >= 2
    {
        "fixture_permission_resolution_signal"
    } else {
        "not_proven"
    };
    let distinct_train_configurations = inventory
        .iter()
        .flat_map(|i| i.cases.iter().map(|c| &c.configuration_sha256))
        .collect::<BTreeSet<_>>()
        .len();
    let reused_baseline_starts = inventory
        .iter()
        .map(|i| i.cases.len() - i.baseline_starts)
        .sum();
    let reused_branch_starts = inventory
        .iter()
        .map(|i| i.cases.iter().map(|c| c.branches.len()).sum::<usize>() - i.sibling_starts)
        .sum();
    let same_family_parent_safe = !same_family.is_empty()
        && same_family
            .iter()
            .all(|d| safe(&d.vs_parent) && d.cost_vs_parent.pareto_regressions == 0);
    let same_family_incumbent_safe = !same_family.is_empty() && same_family.iter().all(no_losses);
    for c in train.iter_mut().chain(&mut heldout).chain(&mut same_family) {
        c.panel.release_traces();
    }
    Ok(Report {
        schema: "reflexcore.transfer.positive-permission-study.v1",
        protocol: PROTOCOL,
        active_in_core: false,
        auto_approved: false,
        verdict,
        new_baseline_starts: inventory.iter().map(|i| i.baseline_starts).sum(),
        new_branch_starts: inventory.iter().map(|i| i.sibling_starts).sum(),
        train_replay_starts: train.iter().map(|d| d.physical_replays).sum(),
        reused_train_control_starts: train.iter().map(|d| d.reused_controls).sum(),
        heldout_starts: heldout.iter().map(|d| d.panel.ordinals.len() * 5).sum(),
        same_family_starts: same_family.iter().map(|d| d.panel.ordinals.len() * 5).sum(),
        train_qualified,
        distinct_train_configurations,
        reused_baseline_starts,
        reused_branch_starts,
        same_family_parent_safe,
        same_family_incumbent_safe,
        inventory,
        positive,
        erased,
        train,
        heldout,
        same_family,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reused_control_requires_actual_ordered_receipts_and_revision() {
        let d = Domain::Source;
        let ord = [0, 1];
        let policy = TeacherPolicy;
        let revision = policy.revision();
        let episodes = ord
            .iter()
            .map(|&i| run_episode(d, Split::Train, i, &policy).unwrap())
            .collect();
        let (arm, corpus) =
            Arm::from_owned_episodes(episodes, d, Split::Train, &revision, &ord).unwrap();
        validate_reused_control(d, &ord, &revision, &arm, &corpus).unwrap();
        assert!(validate_reused_control(d, &[1, 0], &revision, &arm, &corpus).is_err());
        assert!(validate_reused_control(d, &[0], &revision, &arm, &corpus).is_err());
        assert!(validate_reused_control(d, &ord, "different-revision", &arm, &corpus).is_err());
        assert!(validate_reused_control(Domain::Target, &ord, &revision, &arm, &corpus).is_err());
        let mut tampered = arm;
        tampered.corpus_sha256 = "0".repeat(64);
        assert!(validate_reused_control(d, &ord, &revision, &tampered, &corpus).is_err());
    }
    #[test]
    fn verified_control_disagreement_is_not_a_resolution_tie() {
        assert!(verify_outcomes(
            [
                ("config", Outcome::Confirmed),
                ("config", Outcome::Mismatch)
            ]
            .into_iter()
        )
        .is_err());
        assert!(verify_outcomes(
            [
                ("config", Outcome::Confirmed),
                ("config", Outcome::Confirmed),
                ("other", Outcome::Mismatch)
            ]
            .into_iter()
        )
        .is_ok());
    }
}
