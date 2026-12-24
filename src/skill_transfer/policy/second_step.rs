//! Inactive two-correction observation policy. The first is exactly the
//! frozen v14 policy; the second is permitted only on its actual completed
//! prefix. No case identity, hidden outcome or mutable session state.
use super::*;

pub(super) const BACKEND: &str = "recovery.second-correction";
const SCHEMA: &str = "reflexcore.transfer.second-correction.v1";
const MAX_ROWS: usize = 64;
const MAX_PREFIX: usize = 16;
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(in crate::skill_transfer) enum Mode {
    FirstResponse,
    Erased,
    FirstResponseLatency,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub(in crate::skill_transfer) struct First {
    from: u8,
    to: u8,
    response: u8,
    // Absent from all v16 keys; only the additional research mode can
    // condition on observed elapsed time of the first actual action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    latency: Option<u8>,
}
fn intent_id(i: Intent) -> u8 {
    match i {
        Intent::Wait => 0,
        Intent::Reobserve => 1,
        Intent::AlternateCheck => 2,
        Intent::Stop => 3,
    }
}
fn intent(id: u8) -> Option<Intent> {
    INTENTS.get(usize::from(id)).copied()
}
fn latency(ms: u32) -> u8 {
    match ms {
        0..=249 => 0,
        250..=349 => 1,
        350..=499 => 2,
        _ => 3,
    }
}
fn response(o: &Observation) -> u8 {
    let state = match o.state {
        EffectState::Pending => 0,
        EffectState::Confirmed => 1,
        EffectState::Contradicted => 2,
        EffectState::Unknown => 3,
    };
    let freshness = match o.freshness {
        Freshness::Fresh => 0,
        Freshness::Stale => 1,
        Freshness::Unavailable => 2,
    };
    state * 3 + freshness
}
/// A valid second site has exactly one genuine first deviation from the
/// plain table, and every prior actual intent agrees with frozen v14. An
/// external divergence or an already performed second step disarms it.
pub(in crate::skill_transfer) fn first(
    parent: &TablePolicy,
    input: PolicyInput<'_>,
) -> Option<First> {
    if input.prefix().len() >= MAX_PREFIX {
        return None;
    }
    // PolicyInput has already validated each observation, sequence, and
    // nonterminal link. Authenticate the v14 prefix with one linear pass;
    // no unchecked input or persistent history cache is introduced.
    let contextual_only =
        !parent.contextual.is_empty() && parent.preferences.is_empty() && parent.probe.is_none();
    let mut primary = history_gate::primary_code(
        input
            .prefix()
            .first()
            .map(|d| &d.observation)
            .unwrap_or(input.observation()),
    );
    let mut first = None;
    for (i, d) in input.prefix().iter().enumerate() {
        let base = parent.base_propose(&d.observation);
        let expected = if contextual_only {
            parent.contextual_choice(&d.observation, base, first.is_some(), primary)
        } else {
            // Preserve behavior of other internal research parents; the
            // loaded second-correction backend permits only v14.
            parent.one_shot(PolicyInput::new(&d.observation, &input.prefix()[..i]).ok()?)
        };
        if expected != d.intent {
            return None;
        }
        if base != d.intent {
            if first.is_some() || d.intent == Intent::Stop || base == Intent::Stop {
                return None;
            }
            first = Some(First {
                from: intent_id(base),
                to: intent_id(d.intent),
                response: response(&d.next),
                latency: Some(latency(d.next.pending_ms - d.observation.pending_ms)),
            });
        }
        if d.intent == Intent::Reobserve {
            primary = history_gate::primary_code(&d.next);
        }
    }
    first
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub(in crate::skill_transfer) struct Key {
    class: u16,
    reads: u8,
    baseline: u8,
    first: Option<First>,
}
impl Key {
    pub(in crate::skill_transfer) fn coarse(mut self) -> Self {
        if let Some(ref mut f) = self.first {
            f.latency = None;
        }
        self
    }
}
pub(in crate::skill_transfer) fn key(
    parent: &TablePolicy,
    input: PolicyInput<'_>,
    mode: Mode,
) -> Option<Key> {
    key_with_baseline(parent, input, mode, parent.one_shot(input))
}
fn key_with_baseline(
    parent: &TablePolicy,
    input: PolicyInput<'_>,
    mode: Mode,
    baseline: Intent,
) -> Option<Key> {
    if baseline == Intent::Stop
        || !input.observation().permits(baseline)
        || input.observation().remaining_reads == 0
    {
        return None;
    }
    let mut f = first(parent, input)?;
    if mode != Mode::FirstResponseLatency {
        f.latency = None;
    }
    Some(Key {
        class: contextual::class(input.observation()),
        reads: input.observation().remaining_reads,
        baseline: intent_id(baseline),
        first: (mode != Mode::Erased).then_some(f),
    })
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::skill_transfer) struct Row {
    pub key: Key,
    pub alternative: Intent,
    pub support: Vec<contextual::Support>,
}
pub(in crate::skill_transfer) fn qualifies(r: &Row) -> Option<contextual::Qualification> {
    if r.support
        .iter()
        .any(|s| s.worst_savings.is_some_and(|v| v.iter().any(|&v| v < 0)))
    {
        return None;
    }
    contextual::qualifies(&r.support, true)
}
#[derive(Debug)]
pub(super) struct Rules {
    mode: Mode,
    rows: Vec<Row>,
}
impl Rules {
    pub(super) fn choose(
        &self,
        parent: &TablePolicy,
        input: PolicyInput<'_>,
        baseline: Intent,
    ) -> Intent {
        let observation = input.observation();
        let class = contextual::class(observation);
        if !self.rows.iter().any(|r| {
            r.key.class == class
                && r.key.reads == observation.remaining_reads
                && r.key.baseline == intent_id(baseline)
                && observation.permits(r.alternative)
        }) {
            return baseline;
        }
        let Some(k) = key_with_baseline(parent, input, self.mode, baseline) else {
            return baseline;
        };
        self.rows
            .binary_search_by_key(&k, |r| r.key)
            .ok()
            .or_else(|| {
                if self.mode == Mode::FirstResponseLatency {
                    self.rows.binary_search_by_key(&k.coarse(), |r| r.key).ok()
                } else {
                    None
                }
            })
            .map(|i| self.rows[i].alternative)
            .filter(|&i| i != baseline && input.observation().permits(i))
            .unwrap_or(baseline)
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Artifact {
    schema: String,
    mode: Mode,
    parent_artifact_json: String,
    parent_parent_sha256: String,
    parent_corpus_sha256: String,
    evidence_sha256: String,
    rows: Vec<Row>,
}
pub(in crate::skill_transfer) fn build(
    parent: &CapsuleV1,
    evidence: &str,
    mode: Mode,
    rows: Vec<Row>,
) -> TransferResult<CapsuleV1> {
    if parent.backend != history_gate::BACKEND || parent.backend_version != 1 {
        return Err("second correction requires frozen v14 first policy".into());
    }
    let a = Artifact {
        schema: SCHEMA.into(),
        mode,
        parent_artifact_json: String::from_utf8(parent.artifact.clone())
            .map_err(|_| "invalid first policy UTF8")?,
        parent_parent_sha256: parent
            .parent_sha256
            .clone()
            .ok_or("missing first policy parent")?,
        parent_corpus_sha256: parent.corpus_sha256.clone(),
        evidence_sha256: evidence.into(),
        rows,
    };
    let c = CapsuleV1::new(
        BACKEND,
        1,
        Some(parent.digest()?),
        evidence.into(),
        serde_json::to_vec(&a).map_err(|e| e.to_string())?,
    )?;
    load(&c)?;
    Ok(c)
}
pub(super) fn load(c: &CapsuleV1) -> TransferResult<TablePolicy> {
    let revision = c.digest()?;
    if c.backend != BACKEND || c.backend_version != 1 {
        return Err("unsupported second correction".into());
    }
    let a: Artifact = serde_json::from_slice(&c.artifact).map_err(|e| e.to_string())?;
    if a.schema != SCHEMA
        || a.evidence_sha256 != c.corpus_sha256
        || a.rows.len() > MAX_ROWS
        || serde_json::to_vec(&a).map_err(|e| e.to_string())? != c.artifact
    {
        return Err("invalid second correction artifact".into());
    }
    let old = CapsuleV1::new(
        history_gate::BACKEND,
        1,
        Some(a.parent_parent_sha256),
        a.parent_corpus_sha256,
        a.parent_artifact_json.into_bytes(),
    )?;
    let mut parent = history_gate::load(&old)?;
    if c.parent_sha256.as_deref() != Some(parent.revision.as_str()) {
        return Err("second correction parent mismatch".into());
    }
    if !parent.history_gate.as_ref().is_some_and(|g| g.is_v14()) {
        return Err("second correction requires primary-history first policy".into());
    }
    let mut last = None;
    let mut coarse_groups = BTreeMap::new();
    for r in &a.rows {
        let k = r.key;
        let mut o =
            contextual::observation_for_class(k.class).ok_or("invalid second correction class")?;
        o.remaining_reads = k.reads;
        let baseline = intent(k.baseline).ok_or("invalid second correction baseline")?;
        let first_valid = match (a.mode, k.first) {
            (Mode::Erased, None) => true,
            (mode @ (Mode::FirstResponse | Mode::FirstResponseLatency), Some(f)) => {
                (if mode == Mode::FirstResponse {
                    f.latency.is_none()
                } else {
                    f.latency.is_none_or(|v| v < 4)
                }) && f.from < 3
                    && f.to < 3
                    && f.from != f.to
                    && f.response < 12
                    && !matches!(f.response, 3 | 6)
                    && parent.contextual.iter().any(|r| {
                        intent_id(r.baseline) == f.from && intent_id(r.alternative) == f.to
                    })
            }
            _ => false,
        };
        let coarse = k.coarse();
        let fine = k != coarse;
        let conflict = coarse_groups
            .insert(coarse, fine)
            .is_some_and(|old| old != fine);
        if conflict
            || last.is_some_and(|x| x >= k)
            || !first_valid
            || o.validate().is_err()
            || contextual::class(&o) != k.class
            || k.reads == 0
            || baseline == Intent::Stop
            || r.alternative == Intent::Stop
            || r.alternative == baseline
            || parent.base_propose(&o) != baseline
            || !o.permits(baseline)
            || !o.permits(r.alternative)
            || qualifies(r).is_none()
        {
            return Err("unsupported or unordered second correction row".into());
        }
        last = Some(k);
    }
    parent.second_step = Some(Rules {
        mode: a.mode,
        rows: a.rows,
    });
    parent.revision = revision;
    Ok(parent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skill_transfer::contract::Decision;
    #[test]
    fn second_requires_actual_first_and_cannot_arm_a_third() {
        let initial = Observation {
            state: EffectState::Pending,
            freshness: Freshness::Fresh,
            pending_ms: 0,
            remaining_reads: 5,
            alternate_available: true,
        };
        let after = Observation {
            pending_ms: 340,
            remaining_reads: 4,
            ..initial
        };
        let later = Observation {
            pending_ms: 640,
            remaining_reads: 3,
            ..initial
        };
        let mut p = TablePolicy {
            counts: BTreeMap::new(),
            eligible_ids: BTreeSet::new(),
            revision: sha256(b"guard-fixture"),
            preferences: vec![],
            contextual: vec![contextual::Row {
                class: contextual::class(&initial),
                remaining_reads: Some(5),
                baseline: Intent::Wait,
                alternative: Intent::Reobserve,
                support: vec![],
            }],
            history_gate: None,
            second_step: None,
            probe: None,
        };
        let first_action = Decision {
            sequence: 1,
            observation: initial,
            intent: Intent::Reobserve,
            next: after,
            finding: Outcome::Unknown,
        };
        let prefix = [first_action.clone()];
        let input = PolicyInput::new(&after, &prefix).unwrap();
        let k = key(&p, input, Mode::FirstResponse).unwrap();
        p.second_step = Some(Rules {
            mode: Mode::FirstResponse,
            rows: vec![Row {
                key: k,
                alternative: Intent::AlternateCheck,
                support: vec![],
            }],
        });
        assert_eq!(
            p.propose_history(PolicyInput::new(&initial, &[]).unwrap()),
            Intent::Reobserve
        );
        assert_eq!(p.propose_history(input), Intent::AlternateCheck);
        let second = Decision {
            sequence: 2,
            observation: after,
            intent: Intent::AlternateCheck,
            next: later,
            finding: Outcome::Unknown,
        };
        let spent = [first_action.clone(), second];
        let input = PolicyInput::new(&later, &spent).unwrap();
        assert!(first(&p, input).is_none());
        assert_eq!(p.propose_history(input), p.one_shot(input));
        // Same post-observation, but first action was legal and foreign.
        let foreign = [Decision {
            intent: Intent::AlternateCheck,
            ..first_action.clone()
        }];
        let input = PolicyInput::new(&after, &foreign).unwrap();
        assert!(first(&p, input).is_none());
        assert_eq!(p.propose_history(input), p.one_shot(input));
        // Skipping the first prescribed action is not a genuine deviation.
        let waited = Observation {
            freshness: Freshness::Stale,
            pending_ms: 260,
            ..initial
        };
        let skipped = [Decision {
            intent: Intent::Wait,
            next: waited,
            ..first_action
        }];
        assert!(first(&p, PolicyInput::new(&waited, &skipped).unwrap()).is_none());
    }
    #[test]
    fn latency_feature_uses_only_completed_first_action() {
        let initial = Observation {
            state: EffectState::Pending,
            freshness: Freshness::Fresh,
            pending_ms: 0,
            remaining_reads: 5,
            alternate_available: true,
        };
        let fast = Observation {
            pending_ms: 200,
            remaining_reads: 4,
            ..initial
        };
        let slow = Observation {
            pending_ms: 300,
            remaining_reads: 4,
            ..initial
        };
        let current = Observation {
            pending_ms: 500,
            freshness: Freshness::Stale,
            ..fast
        };
        let p = TablePolicy {
            counts: BTreeMap::new(),
            eligible_ids: BTreeSet::new(),
            revision: sha256(b"latency-test"),
            preferences: vec![],
            contextual: vec![contextual::Row {
                class: contextual::class(&initial),
                remaining_reads: Some(5),
                baseline: Intent::Wait,
                alternative: Intent::Reobserve,
                support: vec![],
            }],
            history_gate: None,
            second_step: None,
            probe: None,
        };
        let prefix = |after| {
            [
                Decision {
                    sequence: 1,
                    observation: initial,
                    intent: Intent::Reobserve,
                    next: after,
                    finding: Outcome::Unknown,
                },
                Decision {
                    sequence: 2,
                    observation: after,
                    intent: Intent::Wait,
                    next: current,
                    finding: Outcome::Unknown,
                },
            ]
        };
        let (a, b) = (prefix(fast), prefix(slow));
        let (a, b) = (
            PolicyInput::new(&current, &a).unwrap(),
            PolicyInput::new(&current, &b).unwrap(),
        );
        assert_eq!(
            key(&p, a, Mode::FirstResponse),
            key(&p, b, Mode::FirstResponse)
        );
        let slow_key = key(&p, b, Mode::FirstResponseLatency).unwrap();
        assert_ne!(key(&p, a, Mode::FirstResponseLatency), Some(slow_key));
        let baseline = p.one_shot(a);
        let rules = Rules {
            mode: Mode::FirstResponseLatency,
            rows: vec![Row {
                key: slow_key,
                alternative: Intent::AlternateCheck,
                support: vec![],
            }],
        };
        assert_eq!(rules.choose(&p, a, baseline), baseline);
        assert_eq!(rules.choose(&p, b, p.one_shot(b)), Intent::AlternateCheck);
        let coarse = Rules {
            mode: Mode::FirstResponseLatency,
            rows: vec![Row {
                key: slow_key.coarse(),
                alternative: Intent::AlternateCheck,
                support: vec![],
            }],
        };
        assert_eq!(coarse.choose(&p, a, baseline), Intent::AlternateCheck);
    }
    #[test]
    fn linear_guard_matches_original_on_arbitrary_legal_prefixes() {
        fn old_shot(parent: &TablePolicy, input: PolicyInput<'_>) -> Intent {
            let baseline = parent.propose(input.observation());
            if input
                .prefix()
                .iter()
                .any(|d| d.intent != parent.base_propose(&d.observation))
            {
                return baseline;
            }
            parent
                .contextual
                .iter()
                .enumerate()
                .find(|(i, r)| {
                    !parent
                        .history_gate
                        .as_ref()
                        .is_some_and(|g| g.veto(*i, input))
                        && r.class == contextual::class(input.observation())
                        && r.remaining_reads
                            .is_none_or(|n| n == input.observation().remaining_reads)
                        && r.baseline == baseline
                        && input.observation().permits(r.alternative)
                })
                .map_or(baseline, |(_, r)| r.alternative)
        }
        fn old_first(parent: &TablePolicy, input: PolicyInput<'_>) -> Option<First> {
            if input.prefix().len() >= MAX_PREFIX {
                return None;
            }
            let mut first = None;
            for (i, d) in input.prefix().iter().enumerate() {
                let prior = PolicyInput::new(&d.observation, &input.prefix()[..i]).ok()?;
                if old_shot(parent, prior) != d.intent {
                    return None;
                }
                let base = parent.base_propose(&d.observation);
                if base != d.intent {
                    if first.is_some() || d.intent == Intent::Stop || base == Intent::Stop {
                        return None;
                    }
                    first = Some(First {
                        from: intent_id(base),
                        to: intent_id(d.intent),
                        response: response(&d.next),
                        latency: Some(latency(d.next.pending_ms - d.observation.pending_ms)),
                    });
                }
            }
            first
        }
        let initial = Observation {
            state: EffectState::Pending,
            freshness: Freshness::Fresh,
            pending_ms: 0,
            remaining_reads: 20,
            alternate_available: true,
        };
        let stale = Observation {
            freshness: Freshness::Stale,
            pending_ms: 260,
            ..initial
        };
        let mut p = TablePolicy {
            counts: BTreeMap::new(),
            eligible_ids: BTreeSet::new(),
            revision: sha256(b"linear-guard-test"),
            preferences: vec![],
            contextual: vec![
                contextual::Row {
                    class: contextual::class(&initial),
                    remaining_reads: Some(20),
                    baseline: Intent::Wait,
                    alternative: Intent::Reobserve,
                    support: vec![],
                },
                contextual::Row {
                    class: contextual::class(&stale),
                    remaining_reads: None,
                    baseline: Intent::Reobserve,
                    alternative: Intent::AlternateCheck,
                    support: vec![],
                },
            ],
            history_gate: None,
            second_step: None,
            probe: None,
        };
        for mode in [
            history_gate::Mode::PrimaryHistory,
            history_gate::Mode::Erased,
            history_gate::Mode::PrimaryPermission,
            history_gate::Mode::ErasedPermission,
        ] {
            // Construct a test-only gate with one key (and an empty set on
            // alternating exercises through the helper below).
            for allow in [true, false] {
                p.history_gate = Some(history_gate::test_gate(mode, allow));
                for seed in 0..96u32 {
                    let mut obs = initial;
                    let mut prefix = vec![];
                    let mut rng = seed + 1;
                    for i in 0..=MAX_PREFIX {
                        let input = PolicyInput::new(&obs, &prefix).unwrap();
                        assert_eq!(
                            p.one_shot(input),
                            old_shot(&p, input),
                            "seed {seed}, step {i}"
                        );
                        assert_eq!(
                            first(&p, input),
                            old_first(&p, input),
                            "seed {seed}, step {i}"
                        );
                        if i == MAX_PREFIX {
                            break;
                        }
                        rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
                        let legal = [Intent::Wait, Intent::Reobserve, Intent::AlternateCheck]
                            .into_iter()
                            .filter(|x| obs.permits(*x))
                            .collect::<Vec<_>>();
                        let intent = if seed % 3 == 0 {
                            p.one_shot(input)
                        } else {
                            legal[(rng as usize) % legal.len()]
                        };
                        if intent == Intent::Stop {
                            break;
                        }
                        let mut next = obs;
                        next.pending_ms += [100, 249, 250, 349, 350, 499, 500][(rng as usize) % 7];
                        if intent == Intent::Wait {
                            next.freshness = Freshness::Stale;
                        } else {
                            next.remaining_reads -= 1;
                            next.state = if rng % 5 == 0 {
                                EffectState::Unknown
                            } else {
                                EffectState::Pending
                            };
                            next.freshness =
                                [Freshness::Fresh, Freshness::Stale, Freshness::Unavailable]
                                    [((rng >> 7) as usize) % 3];
                        }
                        prefix.push(Decision {
                            sequence: (i + 1) as u16,
                            observation: obs,
                            intent,
                            next,
                            finding: Outcome::Unknown,
                        });
                        obs = next;
                    }
                }
            }
        }
    }
}
