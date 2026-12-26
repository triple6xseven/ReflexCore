//! Versioned, generic *reported* causal receipt protocol for the portable
//! pending-effect observation skill. Imported JSON is never an authenticated
//! verifier, training corpus, completed task, or permission to send input.
//! Independent acquisition/admission must be a separate trusted boundary.
use super::super::contract::{
    valid_hash, Binding, Contract, Decision, Intent, Observation, Outcome, TransferResult,
};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const SCHEMA: &str = "reflexcore.transfer.causal-envelope.v2";
pub(super) const MAX_BYTES: usize = 256 * 1024;
const MAX_ATTEMPTS: usize = 16;
const MAX_EVENTS: usize = 512;
const MAX_DECISIONS: usize = 128;
const MAX_TIME: u64 = 600_000;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Scope {
    attempt_id: String,
    effect_id: String,
    generation: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Verifier {
    id: String,
    version: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Channel {
    Primary,
    Alternate,
    Passive,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    scope: Scope,
    observation_id: String,
    channel: Channel,
    // Source capture order, not transport/Studio receive time. Passive time
    // advances cannot claim a new capture or independent verifier.
    sample_sequence: Option<u64>,
    verifier: Option<Verifier>,
    observation: Observation,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Disposition {
    Executed,
    Refused,
    Unknown,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Body {
    Submitted {
        decision_id: String,
        before_observation_id: String,
        intent: Intent,
    },
    Execution {
        decision_id: String,
        execution_id: String,
        disposition: Disposition,
        effective_intent: Option<Intent>,
    },
    ReadRequested {
        decision_id: String,
        execution_id: String,
        request_id: String,
        after_sample_sequence: u64,
    },
    Readback {
        decision_id: String,
        execution_id: String,
        request_id: String,
        receipt: Receipt,
        finding: Outcome,
    },
    PassiveObserved {
        decision_id: String,
        execution_id: String,
        receipt: Receipt,
        finding: Outcome,
    },
    ObservationGap,
    FinalReported,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Event {
    scope: Scope,
    seq: usize,
    received_ms: u64,
    body: Body,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum End {
    Confirmed,
    Mismatch,
    Cancelled,
    Blocked,
    Unavailable,
    Unknown,
    ReportedFinal,
}
impl End {
    fn name(self) -> &'static str {
        match self {
            Self::Confirmed => "confirmed_claim",
            Self::Mismatch => "mismatch_claim",
            Self::Cancelled => "cancelled",
            Self::Blocked => "blocked",
            Self::Unavailable => "unavailable",
            Self::Unknown => "unknown",
            Self::ReportedFinal => "reported_final",
        }
    }
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Terminal {
    kind: End,
    received_ms: u64,
    witness_observation_id: Option<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Attempt {
    scope: Scope,
    origin_dispatch_id: String,
    policy_sha256: String,
    initial: Option<Receipt>,
    #[serde(deserialize_with = "bounded_events")]
    events: Vec<Event>,
    terminal: Terminal,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ManifestEntry {
    attempt_id: String,
    declared_events: usize,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    schema: String,
    run_id: String,
    contract: Contract,
    binding: Binding,
    // Predeclared inventory can account for omitted reports; consistency
    // cannot establish that the external manifest lists every actual start.
    #[serde(deserialize_with = "bounded_manifest")]
    manifest: Vec<ManifestEntry>,
    #[serde(deserialize_with = "bounded_attempts")]
    attempts: Vec<Attempt>,
}

fn bounded_events<'de, D: Deserializer<'de>>(input: D) -> Result<Vec<Event>, D::Error> {
    super::super::wire::bounded_seq(input, MAX_EVENTS, "causal event count outside bounds")
}
fn bounded_manifest<'de, D: Deserializer<'de>>(input: D) -> Result<Vec<ManifestEntry>, D::Error> {
    super::super::wire::bounded_seq(input, MAX_ATTEMPTS, "causal manifest outside bounds")
}
fn bounded_attempts<'de, D: Deserializer<'de>>(input: D) -> Result<Vec<Attempt>, D::Error> {
    super::super::wire::bounded_seq(input, MAX_ATTEMPTS, "causal attempts outside bounds")
}

#[derive(Debug, Default, Serialize)]
pub struct Inspection {
    schema: &'static str,
    trust: &'static str,
    replay_protection: &'static str,
    declared_attempts: usize,
    reported_attempts: usize,
    missing_attempts: usize,
    declared_events: usize,
    reported_events: usize,
    missing_events: usize,
    submitted_decisions: usize,
    executed_decisions: usize,
    refused_decisions: usize,
    unknown_execution_decisions: usize,
    intervened_decisions: usize,
    structurally_linked_decisions: usize,
    unresolved_submissions: usize,
    readback_requests: usize,
    readback_claims: usize,
    passive_observations: usize,
    gap_attempts: usize,
    provisional_final_events: usize,
    structurally_resolved_attempts: usize,
    linked_decisions_in_resolved_claim_attempts: usize,
    terminal_counts: BTreeMap<&'static str, usize>,
    trainable_decisions: usize,
    active_in_core: bool,
    auto_approved: bool,
}
fn id(s: &str) -> bool {
    super::opaque_id(s)
}
fn insert(ids: &mut BTreeSet<String>, value: &str) -> TransferResult<()> {
    if !id(value) || !ids.insert(value.to_owned()) {
        return Err("invalid or reused causal identity".into());
    }
    Ok(())
}
fn check_receipt(
    r: &Receipt,
    scope: &Scope,
    binding: &Binding,
    channel: Channel,
    ids: &mut BTreeSet<String>,
) -> TransferResult<()> {
    if &r.scope != scope || r.channel != channel {
        return Err("foreign causal observation or channel".into());
    }
    r.observation.validate()?;
    insert(ids, &r.observation_id)?;
    match channel{
        Channel::Passive if r.sample_sequence.is_none()&&r.verifier.is_none()=>Ok(()),
        Channel::Primary|Channel::Alternate if r.sample_sequence.is_some_and(|s|s>0)
            && r.verifier.as_ref().is_some_and(|v|v.id==binding.verifier&&v.version==binding.verifier_version)=>Ok(()),
        _=>Err("causal observation lacks the declared capture/verifier role or claims passive verification".into()),
    }
}
#[derive(Clone, Debug)]
enum Stage {
    Submitted,
    Executed(String),
    Requested {
        execution: String,
        request: String,
        watermark: u64,
    },
}
struct Pending {
    id: String,
    intent: Intent,
    stage: Stage,
}
fn current_pending<'a>(
    p: &'a mut Option<Pending>,
    decision: &str,
) -> TransferResult<&'a mut Pending> {
    p.as_mut()
        .filter(|x| x.id == decision)
        .ok_or_else(|| "foreign or absent pending causal decision".into())
}
fn complete(
    current: &mut Receipt,
    receipt: &Receipt,
    pending: &Pending,
    finding: Outcome,
    decisions: &mut Vec<Decision>,
) -> TransferResult<bool> {
    let d = Decision {
        sequence: (decisions.len() + 1) as u16,
        observation: current.observation,
        intent: pending.intent,
        next: receipt.observation,
        finding,
    };
    d.validate()?;
    if d.next.alternate_available != d.observation.alternate_available {
        return Err("causal observation changed capability within generation".into());
    }
    let terminal = d.is_terminal();
    decisions.push(d);
    *current = receipt.clone();
    Ok(terminal)
}
fn end_for(outcome: Outcome) -> End {
    match outcome {
        Outcome::Confirmed => End::Confirmed,
        Outcome::Mismatch => End::Mismatch,
        Outcome::Cancelled => End::Cancelled,
        Outcome::Unavailable => End::Unavailable,
        Outcome::Unknown => End::Unknown,
    }
}
fn inspect_attempt(
    a: &Attempt,
    binding: &Binding,
    ids: &mut BTreeSet<String>,
    r: &mut Inspection,
) -> TransferResult<()> {
    for value in [
        &a.scope.effect_id,
        &a.scope.generation,
        &a.origin_dispatch_id,
    ] {
        insert(ids, value)?;
    }
    if !valid_hash(&a.policy_sha256) {
        return Err("invalid causal policy revision".into());
    }
    let mut current = a.initial.clone();
    let mut watermark = 0;
    if let Some(c) = &current {
        check_receipt(c, &a.scope, binding, Channel::Primary, ids)?;
        if !c.observation.permits(Intent::Stop) {
            return Err("causal attempt begins with an already resolved observation".into());
        }
        watermark = c.sample_sequence.expect("validated capture");
    }
    let mut pending = None;
    let mut decisions = Vec::new();
    let mut submitted = 0usize;
    let mut previous_ms = 0;
    let mut verified: Option<(End, String)> = None;
    let mut closed: Option<End> = None;
    let mut gap = false;
    let mut provisional = false;
    for (index, e) in a.events.iter().enumerate() {
        if &e.scope != &a.scope
            || e.seq != index + 1
            || e.received_ms < previous_ms
            || e.received_ms > MAX_TIME
            || closed.is_some()
            || gap
        {
            return Err("foreign, out-of-order or post-terminal causal event".into());
        }
        previous_ms = e.received_ms;
        // Final-only and capture-gap reports may exist before any captured
        // observation. They add diagnostic coverage, never a transition.
        match &e.body {
            Body::ObservationGap => {
                gap = true;
                r.gap_attempts += 1;
                continue;
            }
            Body::FinalReported => {
                provisional = true;
                r.provisional_final_events += 1;
                continue;
            }
            _ => {}
        }
        let c = current
            .as_mut()
            .ok_or("missing current causal observation")?;
        match &e.body {
            Body::Submitted {
                decision_id,
                before_observation_id,
                intent,
            } => {
                if pending.is_some()
                    || c.observation_id != *before_observation_id
                    || !c.observation.permits(*intent)
                    || c.observation.remaining_reads == 0 && *intent != Intent::Stop
                    || submitted >= MAX_DECISIONS
                {
                    return Err("invalid causal decision or stale pre-observation".into());
                }
                insert(ids, decision_id)?;
                submitted += 1;
                r.submitted_decisions += 1;
                pending = Some(Pending {
                    id: decision_id.clone(),
                    intent: *intent,
                    stage: Stage::Submitted,
                });
            }
            Body::Execution {
                decision_id,
                execution_id,
                disposition,
                effective_intent,
            } => {
                let p = current_pending(&mut pending, decision_id)?;
                if !matches!(p.stage, Stage::Submitted) {
                    return Err("duplicate or misplaced causal execution".into());
                }
                insert(ids, execution_id)?;
                match disposition {
                    Disposition::Executed => {
                        let actual = effective_intent
                            .ok_or("executed causal decision lacks effective intent")?;
                        if !c.observation.permits(actual) {
                            return Err("unpermitted effective causal intent".into());
                        }
                        r.executed_decisions += 1;
                        if actual != p.intent {
                            r.intervened_decisions += 1;
                            closed = Some(End::Blocked);
                        } else {
                            p.stage = Stage::Executed(execution_id.clone());
                        }
                    }
                    Disposition::Refused => {
                        if effective_intent.is_some() {
                            return Err(
                                "refused causal execution claims an effective intent".into()
                            );
                        }
                        r.refused_decisions += 1;
                        closed = Some(End::Blocked);
                    }
                    Disposition::Unknown => {
                        if effective_intent.is_some() {
                            return Err(
                                "unknown causal execution claims an effective intent".into()
                            );
                        }
                        r.unknown_execution_decisions += 1;
                        closed = Some(End::Unknown);
                    }
                }
            }
            Body::ReadRequested {
                decision_id,
                execution_id,
                request_id,
                after_sample_sequence,
            } => {
                let p = current_pending(&mut pending, decision_id)?;
                if !matches!(&p.stage,Stage::Executed(id) if id==execution_id)
                    || !matches!(p.intent, Intent::Reobserve | Intent::AlternateCheck)
                    || *after_sample_sequence < watermark
                {
                    return Err("invalid causal verification request or capture watermark".into());
                }
                insert(ids, request_id)?;
                p.stage = Stage::Requested {
                    execution: execution_id.clone(),
                    request: request_id.clone(),
                    watermark: *after_sample_sequence,
                };
                r.readback_requests += 1;
            }
            Body::Readback {
                decision_id,
                execution_id,
                request_id,
                receipt,
                finding,
            } => {
                let p = current_pending(&mut pending, decision_id)?;
                if !matches!(&p.stage,Stage::Requested{execution,request,watermark:after}
                    if execution==execution_id && request==request_id && *after>=watermark
                    && receipt.sample_sequence.is_some_and(|s|s>*after))
                    || !matches!(p.intent, Intent::Reobserve | Intent::AlternateCheck)
                {
                    return Err("causal readback is stale or unmatched to request".into());
                }
                let channel = if p.intent == Intent::Reobserve {
                    Channel::Primary
                } else {
                    Channel::Alternate
                };
                check_receipt(receipt, &a.scope, binding, channel, ids)?;
                watermark = receipt.sample_sequence.expect("validated capture");
                if complete(c, receipt, p, *finding, &mut decisions)? {
                    closed = Some(end_for(*finding));
                    if matches!(finding, Outcome::Confirmed | Outcome::Mismatch) {
                        verified = Some((end_for(*finding), receipt.observation_id.clone()));
                    }
                }
                pending = None;
                r.readback_claims += 1;
            }
            Body::PassiveObserved {
                decision_id,
                execution_id,
                receipt,
                finding,
            } => {
                let p = current_pending(&mut pending, decision_id)?;
                if !matches!(&p.stage,Stage::Executed(id) if id==execution_id)
                    || !matches!(p.intent, Intent::Wait | Intent::Stop)
                    || matches!(finding, Outcome::Confirmed | Outcome::Mismatch)
                {
                    return Err("passive event cannot claim independent readback".into());
                }
                check_receipt(receipt, &a.scope, binding, Channel::Passive, ids)?;
                if complete(c, receipt, p, *finding, &mut decisions)? {
                    closed = Some(end_for(*finding));
                }
                pending = None;
                r.passive_observations += 1;
            }
            Body::ObservationGap | Body::FinalReported => {
                return Err("unexpected diagnostic event state".into())
            }
        }
    }
    let term = &a.terminal;
    if term.received_ms < previous_ms || term.received_ms > MAX_TIME {
        return Err("invalid causal terminal time".into());
    }
    if let Some((end, witness)) = &verified {
        if term.kind != *end
            || term.witness_observation_id.as_deref() != Some(witness.as_str())
            || pending.is_some()
        {
            return Err("causal resolution does not match the final linked readback".into());
        }
        r.structurally_resolved_attempts += 1;
        r.linked_decisions_in_resolved_claim_attempts += decisions.len();
    } else {
        if term.witness_observation_id.is_some()
            || matches!(term.kind, End::Confirmed | End::Mismatch)
            || closed.is_some_and(|end| end != term.kind)
            || gap && !matches!(term.kind, End::Unknown | End::Cancelled | End::Unavailable)
            || term.kind == End::ReportedFinal && !provisional
        {
            return Err("causal terminal claims an unsupported resolution or closure".into());
        }
    }
    r.structurally_linked_decisions += decisions.len();
    r.unresolved_submissions += submitted - decisions.len();
    *r.terminal_counts.entry(term.kind.name()).or_insert(0) += 1;
    Ok(())
}

pub(super) fn inspect(bytes: &[u8]) -> TransferResult<Inspection> {
    if bytes.len() > MAX_BYTES {
        return Err("causal envelope exceeds byte bound".into());
    }
    let e: Envelope =
        serde_json::from_slice(bytes).map_err(|_| "invalid causal envelope format".to_owned())?;
    if e.schema != SCHEMA
        || !(1..=MAX_ATTEMPTS).contains(&e.manifest.len())
        || e.attempts.len() > e.manifest.len()
    {
        return Err("causal manifest outside bounds".into());
    }
    e.contract.validate()?;
    e.binding.validate()?;
    if e.binding.adapter == e.binding.verifier {
        return Err("causal adapter and declared verifier roles must differ".into());
    }
    let mut ids = BTreeSet::new();
    insert(&mut ids, &e.run_id)?;
    let mut expected = BTreeMap::new();
    let mut declared = 0usize;
    for (i, m) in e.manifest.iter().enumerate() {
        insert(&mut ids, &m.attempt_id)?;
        declared = declared
            .checked_add(m.declared_events)
            .ok_or("causal event count overflow")?;
        if declared > MAX_EVENTS {
            return Err("causal manifest event limit exceeded".into());
        }
        expected.insert(m.attempt_id.as_str(), (i, m.declared_events));
    }
    let mut previous = None;
    let mut r = Inspection {
        schema: "reflexcore.transfer.causal-inspection.v2",
        trust: "structural_report_only",
        replay_protection: "within_envelope_only",
        declared_attempts: e.manifest.len(),
        reported_attempts: e.attempts.len(),
        missing_attempts: e.manifest.len() - e.attempts.len(),
        declared_events: declared,
        ..Inspection::default()
    };
    for a in &e.attempts {
        let &(i, n) = expected
            .get(a.scope.attempt_id.as_str())
            .ok_or("causal attempt absent from manifest")?;
        if previous.is_some_and(|p| p >= i) || a.events.len() != n {
            return Err("causal attempt order or declared event count mismatch".into());
        }
        previous = Some(i);
        r.reported_events += a.events.len();
        inspect_attempt(a, &e.binding, &mut ids, &mut r)?;
    }
    r.missing_events = r.declared_events - r.reported_events;
    // Not even a fully linked imported claim can become a training example:
    // hashes/IDs and the declared verifier name do not authenticate origin.
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skill_transfer::{
        contract::{sha256, EffectState, Freshness, PolicyInput},
        fixtures::{run_episode, Domain, Split, TeacherPolicy},
        policy::Policy,
    };
    fn mint(n: &mut u128) -> String {
        let s = format!("{:032x}", *n);
        *n += 1;
        s
    }
    fn record_episode(e: &super::super::super::contract::EpisodeV1, n: &mut u128) -> Attempt {
        let scope = Scope {
            attempt_id: mint(n),
            effect_id: mint(n),
            generation: mint(n),
        };
        let origin_dispatch_id = mint(n);
        let verifier = Verifier {
            id: e.binding.verifier.clone(),
            version: e.binding.verifier_version,
        };
        let mut sample_seq = 1;
        let mut initial = Receipt {
            scope: scope.clone(),
            observation_id: mint(n),
            channel: Channel::Primary,
            sample_sequence: Some(sample_seq),
            verifier: Some(verifier.clone()),
            observation: e.decisions[0].observation,
        };
        let start = initial.clone();
        let mut events = vec![];
        let mut push = |body: Body, received_ms: u64| {
            events.push(Event {
                scope: scope.clone(),
                seq: events.len() + 1,
                received_ms,
                body,
            })
        };
        let mut witness = None;
        for d in &e.decisions {
            let decision_id = mint(n);
            let execution_id = mint(n);
            push(
                Body::Submitted {
                    decision_id: decision_id.clone(),
                    before_observation_id: initial.observation_id.clone(),
                    intent: d.intent,
                },
                u64::from(d.observation.pending_ms),
            );
            push(
                Body::Execution {
                    decision_id: decision_id.clone(),
                    execution_id: execution_id.clone(),
                    disposition: Disposition::Executed,
                    effective_intent: Some(d.intent),
                },
                u64::from(d.observation.pending_ms),
            );
            if matches!(d.intent, Intent::Reobserve | Intent::AlternateCheck) {
                let request_id = mint(n);
                push(
                    Body::ReadRequested {
                        decision_id: decision_id.clone(),
                        execution_id: execution_id.clone(),
                        request_id: request_id.clone(),
                        after_sample_sequence: sample_seq,
                    },
                    u64::from(d.observation.pending_ms),
                );
                // Cancellation can occur before a physical read. Preserve
                // the outstanding request rather than invent a witness.
                if d.finding == Outcome::Cancelled {
                    break;
                }
                sample_seq += 1;
                initial = Receipt {
                    scope: scope.clone(),
                    observation_id: mint(n),
                    channel: if d.intent == Intent::Reobserve {
                        Channel::Primary
                    } else {
                        Channel::Alternate
                    },
                    sample_sequence: Some(sample_seq),
                    verifier: Some(verifier.clone()),
                    observation: d.next,
                };
                push(
                    Body::Readback {
                        decision_id,
                        execution_id,
                        request_id,
                        receipt: initial.clone(),
                        finding: d.finding,
                    },
                    u64::from(d.next.pending_ms),
                );
                if matches!(d.finding, Outcome::Confirmed | Outcome::Mismatch) {
                    witness = Some(initial.observation_id.clone());
                }
            } else {
                initial = Receipt {
                    scope: scope.clone(),
                    observation_id: mint(n),
                    channel: Channel::Passive,
                    sample_sequence: None,
                    verifier: None,
                    observation: d.next,
                };
                push(
                    Body::PassiveObserved {
                        decision_id,
                        execution_id,
                        receipt: initial.clone(),
                        finding: d.finding,
                    },
                    u64::from(d.next.pending_ms),
                );
            }
        }
        Attempt {
            scope,
            origin_dispatch_id,
            policy_sha256: e.policy_sha256.clone(),
            initial: Some(start),
            events,
            terminal: Terminal {
                kind: end_for(e.terminal),
                received_ms: u64::from(e.decisions.last().unwrap().next.pending_ms),
                witness_observation_id: witness,
            },
        }
    }
    struct Script;
    impl Policy for Script {
        fn propose(&self, _: &Observation) -> Intent {
            Intent::Stop
        }
        fn propose_history(&self, input: PolicyInput<'_>) -> Intent {
            [Intent::Reobserve, Intent::Wait, Intent::AlternateCheck]
                .get(input.prefix().len())
                .copied()
                .unwrap_or(Intent::Stop)
        }
        fn revision(&self) -> String {
            sha256(b"owned causal protocol training fixture test")
        }
    }
    fn envelope(domain: Domain, cases: &[u16], policy: &dyn Policy) -> Envelope {
        let mut n = 1u128;
        let run_id = mint(&mut n);
        let episodes: Vec<_> = cases
            .iter()
            .map(|&i| run_episode(domain, Split::Train, i, policy).unwrap())
            .collect();
        let binding = episodes[0].binding.clone();
        let attempts: Vec<_> = episodes.iter().map(|e| record_episode(e, &mut n)).collect();
        Envelope {
            schema: SCHEMA.into(),
            run_id,
            contract: Contract::pending(),
            binding,
            manifest: attempts
                .iter()
                .map(|a| ManifestEntry {
                    attempt_id: a.scope.attempt_id.clone(),
                    declared_events: a.events.len(),
                })
                .collect(),
            attempts,
        }
    }
    fn inspect_value(e: &Envelope) -> TransferResult<Inspection> {
        inspect(&serde_json::to_vec(e).unwrap())
    }
    #[test]
    fn actual_owned_memory_and_disk_readbacks_link_but_import_never_trains() {
        // Target 2/4 run an identical scripted recovery in real owned-file
        // fixtures; the independent readback is match vs wrong bytes.
        let e = envelope(Domain::Target, &[2, 4], &Script);
        let r = inspect_value(&e).unwrap();
        assert_eq!(r.declared_attempts, 2);
        assert_eq!(r.structurally_resolved_attempts, 2);
        assert_eq!(r.terminal_counts["confirmed_claim"], 1);
        assert_eq!(r.terminal_counts["mismatch_claim"], 1);
        assert_eq!(r.structurally_linked_decisions, 6);
        assert_eq!(r.readback_claims, 4);
        assert_eq!(r.passive_observations, 2);
        assert_eq!(r.trainable_decisions, 0);
        assert!(!r.active_in_core);
        assert!(!r.auto_approved);
        let e = envelope(Domain::Source, &[0], &TeacherPolicy);
        let r = inspect_value(&e).unwrap();
        assert_eq!(r.structurally_resolved_attempts, 1);
        assert_eq!(r.trainable_decisions, 0);
    }
    #[test]
    fn excludes_cross_scope_stale_duplicate_and_wrong_witness() {
        let baseline = envelope(Domain::Target, &[2, 4], &Script);
        let original = serde_json::to_value(&baseline).unwrap();
        let reject = |mut v: serde_json::Value, path: &str, value: serde_json::Value| {
            *v.pointer_mut(path).unwrap() = value;
            assert!(inspect(&serde_json::to_vec(&v).unwrap()).is_err(), "{path}");
        };
        use serde_json::json;
        reject(
            original.clone(),
            "/attempts/0/events/3/body/receipt/sample_sequence",
            json!(1),
        );
        reject(
            original.clone(),
            "/attempts/0/events/3/body/receipt/scope/generation",
            original["attempts"][1]["scope"]["generation"].clone(),
        );
        reject(
            original.clone(),
            "/attempts/0/events/3/body/request_id",
            original["attempts"][1]["events"][2]["body"]["request_id"].clone(),
        );
        reject(
            original.clone(),
            "/attempts/0/events/3/body/receipt/observation_id",
            original["attempts"][0]["initial"]["observation_id"].clone(),
        );
        reject(
            original.clone(),
            "/attempts/0/events/3/body/receipt/verifier/version",
            json!(999),
        );
        reject(
            original.clone(),
            "/attempts/0/events/2/body/after_sample_sequence",
            json!(2),
        );
        reject(
            original.clone(),
            "/attempts/0/events/0/body/before_observation_id",
            original["attempts"][1]["initial"]["observation_id"].clone(),
        );
        reject(original.clone(), "/attempts/0/events/3/seq", json!(3));
        reject(
            original.clone(),
            "/attempts/0/terminal/kind",
            json!("mismatch"),
        );
        reject(
            original.clone(),
            "/attempts/0/terminal/witness_observation_id",
            original["attempts"][1]["terminal"]["witness_observation_id"].clone(),
        );
        reject(
            original.clone(),
            "/attempts/0/events/3/body/receipt/channel",
            json!("alternate"),
        );
        let mut resolved = original.clone();
        resolved["attempts"][0]["initial"]["observation"]["state"] = json!("confirmed");
        resolved["attempts"][0]["initial"]["observation"]["freshness"] = json!("fresh");
        assert!(inspect(&serde_json::to_vec(&resolved).unwrap()).is_err());
        // Even a perfectly fresh readback with the same initial value can
        // link as unknown; a transport timestamp alone cannot make it fresh.
        assert!(inspect_value(&baseline).is_ok());
    }
    #[test]
    fn request_fence_accounts_for_captures_not_yet_delivered_to_receiver() {
        let mut e = envelope(Domain::Target, &[2], &Script);
        if let Body::ReadRequested {
            after_sample_sequence,
            ..
        } = &mut e.attempts[0].events[2].body
        {
            *after_sample_sequence = 2;
        }
        // Capture 2 may arrive after the request but was already acquired.
        assert!(inspect_value(&e).is_err());
        if let Body::Readback { receipt, .. } = &mut e.attempts[0].events[3].body {
            receipt.sample_sequence = Some(3);
        }
        // Subsequent requests must reflect the updated source fence.
        let len = e.attempts[0].events.len();
        if let Body::ReadRequested {
            after_sample_sequence,
            ..
        } = &mut e.attempts[0].events[len - 2].body
        {
            *after_sample_sequence = 3;
        }
        if let Body::Readback { receipt, .. } = &mut e.attempts[0].events[len - 1].body {
            receipt.sample_sequence = Some(4);
        }
        assert_eq!(inspect_value(&e).unwrap().structurally_resolved_attempts, 1);
    }
    #[test]
    fn missing_inventory_cancel_gap_refused_and_provisional_never_invent_resolution() {
        let mut e = envelope(Domain::Target, &[2, 4], &Script);
        let missing = e.attempts.pop().unwrap();
        let r = inspect_value(&e).unwrap();
        assert_eq!(r.missing_attempts, 1);
        assert_eq!(r.missing_events, missing.events.len());
        let a = &mut e.attempts[0];
        a.events.truncate(3);
        a.terminal = Terminal {
            kind: End::Cancelled,
            received_ms: 999,
            witness_observation_id: None,
        };
        e.manifest[0].declared_events = 3;
        let r = inspect_value(&e).unwrap();
        assert_eq!(r.unresolved_submissions, 1);
        assert_eq!(r.structurally_resolved_attempts, 0);
        let a = &mut e.attempts[0];
        a.events[2].body = Body::ObservationGap;
        a.terminal.kind = End::Unknown;
        let r = inspect_value(&e).unwrap();
        assert_eq!(r.gap_attempts, 1);
        assert_eq!(r.unresolved_submissions, 1);
        let a = &mut e.attempts[0];
        let late = missing.events[3].clone();
        a.events.push(late);
        e.manifest[0].declared_events = 4;
        assert!(inspect_value(&e).is_err(), "no witness after gap");
        let a = &mut e.attempts[0];
        a.events.truncate(2);
        e.manifest[0].declared_events = 2;
        if let Body::Execution {
            disposition,
            effective_intent,
            ..
        } = &mut a.events[1].body
        {
            *disposition = Disposition::Refused;
            *effective_intent = None;
        }
        a.terminal.kind = End::Blocked;
        let r = inspect_value(&e).unwrap();
        assert_eq!(r.refused_decisions, 1);
        assert_eq!(r.structurally_linked_decisions, 0);
        let a = &mut e.attempts[0];
        if let Body::Execution {
            disposition,
            effective_intent,
            ..
        } = &mut a.events[1].body
        {
            *disposition = Disposition::Executed;
            *effective_intent = Some(Intent::Wait);
        }
        let r = inspect_value(&e).unwrap();
        assert_eq!(r.intervened_decisions, 1);
        assert_eq!(r.structurally_resolved_attempts, 0);
        let a = &mut e.attempts[0];
        a.initial = None;
        a.events.truncate(1);
        a.events[0].body = Body::FinalReported;
        a.terminal.kind = End::ReportedFinal;
        e.manifest[0].declared_events = 1;
        let r = inspect_value(&e).unwrap();
        assert_eq!(r.provisional_final_events, 1);
        assert_eq!(r.trainable_decisions, 0);
        e.attempts[0].terminal.kind = End::Confirmed;
        assert!(inspect_value(&e).is_err());
    }
    #[test]
    fn typed_diagnostic_arrays_have_the_existing_count_limits() {
        let e = envelope(Domain::Target, &[2], &Script);
        let v = serde_json::to_value(&e).unwrap();
        for (field, limit, message) in [("manifest", MAX_ATTEMPTS, "causal manifest outside bounds"), ("attempts", MAX_ATTEMPTS, "causal attempts outside bounds")] {
            let mut value = v.clone();
            value[field] = serde_json::Value::Array(vec![value[field][0].clone(); limit]);
            value[field].as_array_mut().unwrap().push(serde_json::json!({"invalid":"extra"}));
            let error = serde_json::from_slice::<Envelope>(&serde_json::to_vec(&value).unwrap()).unwrap_err();
            assert!(error.to_string().contains(message));
        }
        let mut value = v;
        let event = value["attempts"][0]["events"][0].clone();
        value["attempts"][0]["events"] = serde_json::Value::Array(vec![event; MAX_EVENTS]);
        value["attempts"][0]["events"].as_array_mut().unwrap().push(serde_json::json!({"invalid":"extra"}));
        let error = serde_json::from_slice::<Envelope>(&serde_json::to_vec(&value).unwrap()).unwrap_err();
        assert!(error.to_string().contains("causal event count outside bounds"));
    }

    #[test]
    fn strict_schema_bounds_and_no_raw_identity_echo() {
        let e = envelope(Domain::Target, &[2], &Script);
        let mut v = serde_json::to_value(&e).unwrap();
        v["attempts"][0]["events"][0]["body"]["coordinates"] = serde_json::json!([1, 2]);
        assert!(inspect(&serde_json::to_vec(&v).unwrap()).is_err());
        let mut v = serde_json::to_value(&e).unwrap();
        v["manifest"][0]["declared_events"] = serde_json::json!(MAX_EVENTS + 1);
        assert!(inspect(&serde_json::to_vec(&v).unwrap()).is_err());
        let mut v = serde_json::to_value(&e).unwrap();
        v["attempts"][0]["initial"]["observation"]["freshness"] = serde_json::json!("unavailable");
        v["binding"]["verifier"] = v["binding"]["adapter"].clone();
        assert!(inspect(&serde_json::to_vec(&v).unwrap()).is_err());
        let text = serde_json::to_string(&e)
            .unwrap()
            .replace("\"schema\":", "\"schema\":\"other\",\"schema\":");
        assert!(inspect(text.as_bytes()).is_err());
        assert!(inspect(&vec![b' '; MAX_BYTES + 1]).is_err());
        let report = serde_json::to_string(&inspect_value(&e).unwrap()).unwrap();
        assert!(!report.contains(&e.run_id));
        assert!(!report.contains(&e.attempts[0].scope.effect_id));
        // No real imported report is convertible into legacy corpus by this API.
        assert!(!report.contains("episode_id"));
        assert!(!report.contains("artifact"));
        // Explicitly test validation of the initial state by deriving it from
        // a real pending fixture, not asserting a synthetic final receipt.
        assert_eq!(
            e.attempts[0].initial.as_ref().unwrap().observation.state,
            EffectState::Pending
        );
        assert_eq!(
            e.attempts[0]
                .initial
                .as_ref()
                .unwrap()
                .observation
                .freshness,
            Freshness::Stale
        );
    }
}
