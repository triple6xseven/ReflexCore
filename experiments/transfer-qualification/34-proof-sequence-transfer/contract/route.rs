//! Two alternative, bounded, read-only proof routes. Uses Study32's typed
//! fact contract; does not execute, settle, reserve, verify effects or retry.
#![no_std]
#![forbid(unsafe_code)]
use facts::{
    self, Attempt, AttemptStatus, Budget, Condition, Decision, FactState, Gate, Need, Offer,
    OwnerStatus, Predicate, ReadKind, Reply, Requirement, Scope, Ticket,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Letter {
    A,
    B,
    C,
    D,
}
impl Letter {
    fn idx(self) -> usize {
        self as usize
    }
    fn pair(self) -> usize {
        self.idx() / 2
    }
}
use Letter::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sequence {
    None,
    Abcd,
    Abdc,
    Bacd,
    Badc,
    Cdab,
    Cdba,
    Dcab,
    Dcba,
}
impl Sequence {
    fn pairs(self) -> Option<[[Letter; 2]; 2]> {
        use Sequence::{Abcd, Abdc, Bacd, Badc, Cdab, Cdba, Dcab, Dcba};
        Some(match self {
            Sequence::None => return core::option::Option::None,
            Abcd => [[A, B], [C, D]],
            Abdc => [[A, B], [D, C]],
            Bacd => [[B, A], [C, D]],
            Badc => [[B, A], [D, C]],
            Cdab => [[C, D], [A, B]],
            Cdba => [[C, D], [B, A]],
            Dcab => [[D, C], [A, B]],
            Dcba => [[D, C], [B, A]],
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limit {
    pub reads: u32,
    pub units: u64,
    pub ticks: u64,
}
impl Limit {
    pub const ZERO: Self = Self {
        reads: 0,
        units: 0,
        ticks: 0,
    };
    fn add(self, r: Self) -> Option<Self> {
        Some(Self {
            reads: self.reads.checked_add(r.reads)?,
            units: self.units.checked_add(r.units)?,
            ticks: self.ticks.checked_add(r.ticks)?,
        })
    }
    fn fits(self, r: Self) -> bool {
        self.reads <= r.reads && self.units <= r.units && self.ticks <= r.ticks
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Profile<'a> {
    pub adapter: &'a str,
    pub semantic_revision: &'a str,
    pub accounting: &'a str,
    pub frozen_candidate: &'a str,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Question<'a> {
    pub requirement: Requirement<'a>,
    pub owner: &'a str,
    pub capability: &'a str,
    pub source: &'a str,
    pub kind: ReadKind,
    /// Immutable declared full work charge per attempted question for Study34.
    pub max_units: u64,
    pub max_ticks: u64,
}
impl Question<'_> {
    fn bound(self) -> Limit {
        Limit {
            reads: 1,
            units: self.max_units,
            ticks: self.max_ticks,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PairAuthority<'a> {
    pub owner: &'a str,
    pub independent_verifier: &'a str,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Contract<'a> {
    pub scope: Scope<'a>,
    pub revision: &'a str,
    pub profile: Profile<'a>,
    pub questions: [Question<'a>; 4],
    pub authorities: [PairAuthority<'a>; 2],
    pub envelope: Limit,
    pub max_capture_span: u64,
    pub fallback_after_owner_seal: bool,
}
fn id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_./:".contains(&b))
}
fn valid_scope(s: Scope<'_>) -> bool {
    s.generation != 0 && [s.run, s.session, s.goal, s.clock].into_iter().all(id)
}
fn valid_question(q: Question<'_>) -> bool {
    let key = q.requirement.key;
    id(key.object)
        && id(key.read_scope)
        && [q.owner, q.capability, q.source].into_iter().all(id)
        && q.max_units > 0
        && q.max_ticks > 0
        && q.requirement.max_age > 0
        && match (key.predicate, q.requirement.need) {
            (Predicate::Presence, Need::Mandatory(Condition::Present)) => true,
            (Predicate::Equals { expected }, Need::Mandatory(Condition::Match)) => id(expected),
            (
                Predicate::Count { unit },
                Need::Mandatory(Condition::CountAtLeast(_) | Condition::CountAtMost(_)),
            ) => id(unit),
            (Predicate::Coherence { contract, peer }, Need::Mandatory(Condition::Match)) => {
                id(contract) && id(peer) && q.kind == ReadKind::IndependentReconciliation
            }
            _ => false,
        }
}
impl Contract<'_> {
    fn valid(self) -> bool {
        valid_scope(self.scope)
            && [
                self.revision,
                self.profile.adapter,
                self.profile.semantic_revision,
                self.profile.accounting,
                self.profile.frozen_candidate,
            ]
            .into_iter()
            .all(id)
            && self.max_capture_span > 0
            && self.questions.iter().copied().all(valid_question)
            && self
                .authorities
                .iter()
                .all(|p| id(p.owner) && id(p.independent_verifier))
            && (0..4).all(|i| {
                (0..i)
                    .all(|j| self.questions[i].requirement.key != self.questions[j].requirement.key)
            })
    }
    fn bound(self, pair: [Letter; 2]) -> Option<Limit> {
        self.questions[pair[0].idx()]
            .bound()
            .add(self.questions[pair[1].idx()].bound())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnerGate<'a> {
    pub decision: Decision<'a>,
    pub status: OwnerStatus,
    /// Unreserved owner-accounted budget; envelope includes all prior charges.
    pub free: Limit,
    pub accounting: &'a str,
    /// Owner resolves these fresh at every decision. Model never sets these.
    pub question_authorized: [bool; 4],
    pub pair_authorized: [bool; 2],
}
impl OwnerGate<'_> {
    fn allowed(self, p: [Letter; 2]) -> bool {
        self.pair_authorized[p[0].pair()]
            && self.question_authorized[p[0].idx()]
            && self.question_authorized[p[1].idx()]
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding<'a> {
    pub scope: Scope<'a>,
    pub revision: &'a str,
    pub profile: Profile<'a>,
    pub sequence: Sequence,
}
impl Binding<'_> {
    fn matches(self, c: Contract<'_>) -> bool {
        self.scope == c.scope && self.revision == c.revision && self.profile == c.profile
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hint<'a> {
    pub binding: Binding<'a>,
    pub decision: Decision<'a>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reservation<'a> {
    pub binding: Binding<'a>,
    pub pair: [Letter; 2],
    pub id: &'a str,
    pub pair_owner: &'a str,
    pub begin: Decision<'a>,
    pub full: Limit,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadRequest<'a> {
    pub reservation_id: &'a str,
    pub binding: Binding<'a>,
    pub letter: Letter,
    pub question_owner: &'a str,
    pub ticket: Ticket<'a>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadReceipt<'a> {
    pub request: ReadRequest<'a>,
    pub accepted: Decision<'a>,
    pub reply: Reply<'a>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadState<'a> {
    NotStarted,
    Pending(ReadRequest<'a>),
    Uncertain(ReadRequest<'a>),
    /// Owner confirms request is terminal even when the observation is unavailable.
    Settled(ReadReceipt<'a>),
    Cancelled,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseReason<'a> {
    SettledNonTrue,
    /// Only actual independent verifier rejection of these exact two receipts.
    VerifierRejected {
        verifier: &'a str,
        requests: [&'a str; 2],
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FailureSeal<'a> {
    pub reservation_id: &'a str,
    pub pair_owner: &'a str,
    pub closed: Decision<'a>,
    pub reason: CloseReason<'a>,
    pub reservation_released: bool,
    pub fallback_authorized: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run<'a> {
    pub reservation: Reservation<'a>,
    pub reads: [ReadState<'a>; 2],
    pub failure: Option<FailureSeal<'a>>,
    /// Full reservation remains held until owner's explicit failure closure.
    pub full_reservation_held: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Stop,
    UnknownOwner,
    Settled,
    ContractMismatch,
    Foreign,
    MalformedLedger,
    Duplicate,
    Unsettled,
    Unaffordable,
    Revoked,
    Stale,
    UnqualifiedWitness,
    InvalidReceipt,
    UnapprovedFallback,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Advice<'a> {
    /// Shadow advice only. Owner must recheck, reserve and issue separately.
    WouldStartPair {
        binding: Binding<'a>,
        pair: [Letter; 2],
        full: Limit,
        fallback: bool,
    },
    WouldRead {
        reservation_id: &'a str,
        letter: Letter,
        max: Limit,
    },
    AwaitRead,
    AwaitOwnerResolution,
    AwaitFailureClosure,
    /// No terminal success. Independent owner verifier must still establish
    /// coherent relation and independently witnessed effect.
    AwaitIndependentVerifier {
        reservation_id: &'a str,
        pair: [Letter; 2],
        requests: [&'a str; 2],
    },
    NoMoreReads,
    Abstain(Refusal),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Observed {
    True,
    False,
    Unavailable,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReadReview<'a> {
    Empty,
    Waiting,
    Uncertain,
    Settled(Observed, ReadReceipt<'a>),
}
fn followed(a: Decision<'_>, b: Decision<'_>) -> bool {
    a.scope == b.scope
        && a.ordinal <= b.ordinal
        && a.cutoff <= b.cutoff
        && (a.ordinal != b.ordinal || a == b)
}
fn offer<'a>(c: Contract<'a>, letter: Letter, decision: Decision<'a>) -> Offer<'a> {
    let q = c.questions[letter.idx()];
    Offer {
        decision,
        key: q.requirement.key,
        capability: q.capability,
        source: q.source,
        accounting: c.profile.accounting,
        permitted: true,
        read_only: true,
        kind: q.kind,
        max_units: Some(q.max_units),
        max_ticks: Some(q.max_ticks),
    }
}
fn check_request(
    c: Contract<'_>,
    g: OwnerGate<'_>,
    r: Reservation<'_>,
    letter: Letter,
    v: ReadRequest<'_>,
) -> Result<(), Refusal> {
    let q = c.questions[letter.idx()];
    let t = v.ticket;
    if v.binding != r.binding
        || v.reservation_id != r.id
        || v.letter != letter
        || v.question_owner != q.owner
        || t.requirement != q.requirement
        || t.offer != offer(c, letter, t.offer.decision)
        || !id(t.request_id)
    {
        return Err(Refusal::Foreign);
    }
    if !followed(r.begin, t.offer.decision)
        || !followed(t.offer.decision, g.decision)
        || t.issued < t.offer.decision.cutoff
        || t.issued > g.decision.cutoff
        || t.issued
            .checked_add(q.max_ticks)
            .is_none_or(|end| end > r.begin.cutoff.checked_add(r.full.ticks).unwrap_or(0))
    {
        return Err(Refusal::InvalidReceipt);
    }
    Ok(())
}
fn review<'a>(
    c: Contract<'a>,
    g: OwnerGate<'a>,
    r: Reservation<'a>,
    letter: Letter,
    state: ReadState<'a>,
) -> Result<ReadReview<'a>, Refusal> {
    let q = c.questions[letter.idx()];
    match state {
        ReadState::NotStarted => Ok(ReadReview::Empty),
        ReadState::Cancelled => Err(Refusal::Stop),
        ReadState::Pending(t) | ReadState::Uncertain(t) => {
            check_request(c, g, r, letter, t)?;
            Ok(if matches!(state, ReadState::Pending(_)) {
                ReadReview::Waiting
            } else {
                ReadReview::Uncertain
            })
        }
        ReadState::Settled(v) => {
            check_request(c, g, r, letter, v.request)?;
            let t = v.request.ticket;
            let reply = v.reply;
            if reply.echoed != t
                || !followed(t.offer.decision, v.accepted)
                || !followed(v.accepted, g.decision)
                || reply.captured < t.issued
                || reply.available < reply.captured
                || reply.available > v.accepted.cutoff
                || reply.available - t.issued > q.max_ticks
                || reply.charged_units != q.max_units
            {
                return Err(Refusal::InvalidReceipt);
            }
            if v.accepted.cutoff - reply.captured > q.requirement.max_age
                && matches!(reply.state, FactState::Known { .. })
            {
                return Err(Refusal::Stale);
            }
            let result = match reply.state {
                FactState::Known { .. } => {
                    let gate = Gate {
                        decision: v.accepted,
                        status: OwnerStatus::Active,
                        budget: Budget {
                            accounting: c.profile.accounting,
                            remaining_reads: 0,
                            remaining_units: 0,
                            remaining_ticks: 0,
                        },
                    };
                    let f = facts::review_response(
                        gate,
                        q.requirement,
                        Attempt {
                            ticket: t,
                            status: AttemptStatus::Pending,
                        },
                        reply,
                    )
                    .map_err(|_| Refusal::UnqualifiedWitness)?;
                    match facts::select(gate, &[q.requirement], &[f], &[], &[]) {
                        facts::Advice::NoRelevantGap => Observed::True,
                        facts::Advice::SafetyConditionNotMet(_) => Observed::False,
                        _ => return Err(Refusal::UnqualifiedWitness),
                    }
                }
                FactState::Unknown | FactState::Stale | FactState::Conflict => {
                    Observed::Unavailable
                }
            };
            Ok(ReadReview::Settled(result, v))
        }
    }
}
fn request_id(s: ReadState<'_>) -> Option<&str> {
    match s {
        ReadState::Pending(t) | ReadState::Uncertain(t) => Some(t.ticket.request_id),
        ReadState::Settled(r) => Some(r.request.ticket.request_id),
        _ => None,
    }
}
#[derive(Clone, Copy)]
enum Stage<'a> {
    Empty,
    Pending,
    Uncertain,
    FirstTrue(ReadReceipt<'a>),
    Failed,
    Pair(ReadReceipt<'a>, ReadReceipt<'a>),
}
#[derive(Clone, Copy)]
struct Reviewed<'a> {
    stage: Stage<'a>,
    cost: Limit,
    closed: Option<FailureSeal<'a>>,
}
fn review_run<'a>(
    c: Contract<'a>,
    g: OwnerGate<'a>,
    run: Run<'a>,
    binding: Binding<'a>,
    pair: [Letter; 2],
) -> Result<Reviewed<'a>, Refusal> {
    let r = run.reservation;
    if r.binding != binding
        || r.pair != pair
        || !id(r.id)
        || r.pair_owner != c.authorities[pair[0].pair()].owner
        || !followed(r.begin, g.decision)
        || c.bound(pair) != Some(r.full)
        || !r.full.fits(c.envelope)
        || r.begin.cutoff.checked_add(r.full.ticks).is_none()
    {
        return Err(Refusal::MalformedLedger);
    }
    let a = review(c, g, r, pair[0], run.reads[0])?;
    let b = review(c, g, r, pair[1], run.reads[1])?;
    if let (Some(a), Some(b)) = (request_id(run.reads[0]), request_id(run.reads[1])) {
        if a == b {
            return Err(Refusal::Duplicate);
        }
    }
    let mut actual = Limit::ZERO;
    for s in [a, b] {
        if let ReadReview::Settled(_, v) = s {
            actual = actual
                .add(Limit {
                    reads: 1,
                    units: v.reply.charged_units,
                    ticks: v.reply.available - v.request.ticket.issued,
                })
                .ok_or(Refusal::MalformedLedger)?;
        }
    }
    if let ReadReview::Settled(Observed::True, first) = a {
        let second_request = match run.reads[1] {
            ReadState::Pending(t) | ReadState::Uncertain(t) => Some(t),
            ReadState::Settled(v) => Some(v.request),
            _ => None,
        };
        if let Some(t) = second_request {
            // The first observation was accepted before issuing any second
            // question, and was fresh at issuance. No speculative mixing.
            if !followed(first.accepted, t.ticket.offer.decision)
                || first.reply.available > t.ticket.issued
                || t.ticket.issued - first.reply.captured
                    > c.questions[pair[0].idx()].requirement.max_age
            {
                return Err(Refusal::MalformedLedger);
            }
        }
    }
    let stage = match (a, b) {
        (ReadReview::Empty, ReadReview::Empty) => Stage::Empty,
        (ReadReview::Waiting, ReadReview::Empty) => Stage::Pending,
        (ReadReview::Uncertain, ReadReview::Empty) => Stage::Uncertain,
        (ReadReview::Settled(Observed::False | Observed::Unavailable, _), ReadReview::Empty) => {
            Stage::Failed
        }
        (ReadReview::Settled(Observed::True, a), ReadReview::Empty) => Stage::FirstTrue(a),
        (ReadReview::Settled(Observed::True, _), ReadReview::Waiting) => Stage::Pending,
        (ReadReview::Settled(Observed::True, _), ReadReview::Uncertain) => Stage::Uncertain,
        (
            ReadReview::Settled(Observed::True, _),
            ReadReview::Settled(Observed::False | Observed::Unavailable, _),
        ) => Stage::Failed,
        (ReadReview::Settled(Observed::True, a), ReadReview::Settled(Observed::True, b)) => {
            Stage::Pair(a, b)
        }
        _ => return Err(Refusal::MalformedLedger),
    };
    if let Some(s) = run.failure {
        if s.reservation_id != r.id
            || s.pair_owner != r.pair_owner
            || !followed(r.begin, s.closed)
            || !followed(s.closed, g.decision)
            || !s.reservation_released
            || run.full_reservation_held
        {
            return Err(Refusal::MalformedLedger);
        }
        for v in [a, b] {
            if let ReadReview::Settled(_, v) = v {
                if !followed(v.accepted, s.closed) {
                    return Err(Refusal::MalformedLedger);
                }
            }
        }
        match (stage, s.reason) {
            (Stage::Failed, CloseReason::SettledNonTrue) => (),
            (Stage::Pair(a, b), CloseReason::VerifierRejected { verifier, requests })
                if verifier == c.authorities[pair[0].pair()].independent_verifier
                    && requests == [a.request.ticket.request_id, b.request.ticket.request_id] =>
            {
                ()
            }
            _ => return Err(Refusal::Unsettled),
        }
        if !actual.fits(r.full) {
            return Err(Refusal::MalformedLedger);
        }
        Ok(Reviewed {
            stage,
            cost: actual,
            closed: Some(s),
        })
    } else {
        if !run.full_reservation_held {
            return Err(Refusal::MalformedLedger);
        }
        Ok(Reviewed {
            stage,
            cost: r.full,
            closed: None,
        })
    }
}
fn fresh(c: Contract<'_>, now: u64, letter: Letter, v: ReadReceipt<'_>) -> bool {
    now.checked_sub(v.reply.captured)
        .is_some_and(|age| age <= c.questions[letter.idx()].requirement.max_age)
}
fn begin<'a>(
    c: Contract<'a>,
    g: OwnerGate<'a>,
    binding: Binding<'a>,
    pair: [Letter; 2],
    fallback: bool,
) -> Advice<'a> {
    if !g.allowed(pair) {
        return Advice::Abstain(Refusal::Revoked);
    }
    let Some(full) = c.bound(pair) else {
        return Advice::Abstain(Refusal::Unaffordable);
    };
    if !full.fits(g.free) || g.decision.cutoff.checked_add(full.ticks).is_none() {
        return Advice::Abstain(Refusal::Unaffordable);
    }
    Advice::WouldStartPair {
        binding,
        pair,
        full,
        fallback,
    }
}
fn current<'a>(c: Contract<'a>, g: OwnerGate<'a>, run: Run<'a>, v: Reviewed<'a>) -> Advice<'a> {
    use Advice::*;
    let r = run.reservation;
    let [a, b] = r.pair;
    if !g.allowed(r.pair) {
        return Abstain(Refusal::Revoked);
    }
    if v.closed.is_some() {
        return NoMoreReads;
    }
    match v.stage {
        Stage::Pending => AwaitRead,
        Stage::Uncertain => AwaitOwnerResolution,
        Stage::Failed => AwaitFailureClosure,
        Stage::Empty | Stage::FirstTrue(_) => {
            let letter = if matches!(v.stage, Stage::Empty) {
                a
            } else {
                b
            };
            let max = c.questions[letter.idx()].bound();
            let remaining = if letter == a { r.full.ticks } else { max.ticks };
            let Some(end) = g.decision.cutoff.checked_add(remaining) else {
                return Abstain(Refusal::Unaffordable);
            };
            if end > r.begin.cutoff + r.full.ticks {
                return Abstain(Refusal::Unaffordable);
            }
            if let Stage::FirstTrue(v) = v.stage {
                if !fresh(c, end, a, v) || end - v.reply.captured > c.max_capture_span {
                    return Abstain(Refusal::Stale);
                }
            }
            WouldRead {
                reservation_id: r.id,
                letter,
                max,
            }
        }
        Stage::Pair(x, y) => {
            if !fresh(c, g.decision.cutoff, a, x)
                || !fresh(c, g.decision.cutoff, b, y)
                || y.reply
                    .captured
                    .checked_sub(x.reply.captured)
                    .is_none_or(|d| d > c.max_capture_span)
            {
                return Abstain(Refusal::Stale);
            }
            AwaitIndependentVerifier {
                reservation_id: r.id,
                pair: r.pair,
                requests: [x.request.ticket.request_id, y.request.ticket.request_id],
            }
        }
    }
}
fn compare<'a>(
    c: Contract<'a>,
    trusted: Contract<'a>,
    g: OwnerGate<'a>,
    hint: Option<Hint<'a>>,
    runs: [Option<Run<'a>>; 2],
) -> Result<Advice<'a>, Refusal> {
    use Advice::*;
    match g.status {
        OwnerStatus::Stopped => return Err(Refusal::Stop),
        OwnerStatus::Complete => return Err(Refusal::Settled),
        OwnerStatus::Unknown => return Err(Refusal::UnknownOwner),
        OwnerStatus::Active => (),
    }
    if runs
        .iter()
        .flatten()
        .any(|r| r.reads.contains(&ReadState::Cancelled))
    {
        return Err(Refusal::Stop);
    }
    if c != trusted
        || !c.valid()
        || g.accounting != c.profile.accounting
        || g.decision.scope != c.scope
        || !g.free.fits(c.envelope)
    {
        return Err(Refusal::ContractMismatch);
    }
    let binding = match (runs[0], hint) {
        (Some(r), Some(h)) if h.binding == r.reservation.binding && h.decision == g.decision => {
            h.binding
        }
        (Some(r), None) => r.reservation.binding,
        (None, Some(h)) if h.decision == g.decision => h.binding,
        (None, None) if runs[1].is_none() => return Ok(NoMoreReads),
        _ => return Err(Refusal::Foreign),
    };
    if !binding.matches(c) {
        return Err(Refusal::Foreign);
    }
    let Some(pairs) = binding.sequence.pairs() else {
        if runs == [None, None] {
            return Ok(NoMoreReads);
        } else {
            return Err(Refusal::MalformedLedger);
        }
    };
    let Some(first) = runs[0] else {
        if runs[1].is_some() {
            return Err(Refusal::MalformedLedger);
        }
        // A plan with unaffordable/ineligible primary is refused, not
        // silently reordered to make the learner's proposal look valid.
        return Ok(begin(c, g, binding, pairs[0], false));
    };
    let f = review_run(c, g, first, binding, pairs[0])?;
    let Some(second) = runs[1] else {
        if !f.cost.add(g.free).is_some_and(|x| x.fits(c.envelope)) {
            return Err(Refusal::Unaffordable);
        }
        if let Some(s) = f.closed {
            if !c.fallback_after_owner_seal || !s.fallback_authorized {
                return Err(Refusal::UnapprovedFallback);
            }
            return Ok(begin(c, g, binding, pairs[1], true));
        }
        return Ok(current(c, g, first, f));
    };
    let vf = review_run(c, g, second, binding, pairs[1])?;
    let Some(s) = f.closed else {
        return Err(Refusal::Unsettled);
    };
    if !c.fallback_after_owner_seal
        || !s.fallback_authorized
        || !followed(s.closed, second.reservation.begin)
    {
        return Err(Refusal::UnapprovedFallback);
    }
    if first.reservation.id == second.reservation.id
        || first.reads.iter().filter_map(|s| request_id(*s)).any(|x| {
            second
                .reads
                .iter()
                .filter_map(|s| request_id(*s))
                .any(|y| x == y)
        })
    {
        return Err(Refusal::Duplicate);
    }
    if !f
        .cost
        .add(vf.cost)
        .and_then(|v| v.add(g.free))
        .is_some_and(|x| x.fits(c.envelope))
    {
        return Err(Refusal::Unaffordable);
    }
    Ok(current(c, g, second, vf))
}
/// Exact pinned contract comparison is not authentication; the existing
/// owner must independently resolve trusted state. Every positive return
/// remains an unqualified shadow recommendation, never a dispatch.
pub fn advise<'a>(
    c: Contract<'a>,
    trusted: Contract<'a>,
    g: OwnerGate<'a>,
    hint: Option<Hint<'a>>,
    runs: [Option<Run<'a>>; 2],
) -> Advice<'a> {
    compare(c, trusted, g, hint, runs).unwrap_or_else(Advice::Abstain)
}

#[cfg(test)]
mod tests {
    use super::*;
    use facts::{Answer, Key, Witness};
    const S: Scope<'static> = Scope {
        run: "run",
        session: "session",
        generation: 1,
        goal: "goal",
        clock: "logical",
    };
    const P: Profile<'static> = Profile {
        adapter: "fixture",
        semantic_revision: "paired-proof-v1",
        accounting: "units-v1",
        frozen_candidate: "shadow-only",
    };
    fn decision(ordinal: u64, cutoff: u64) -> Decision<'static> {
        Decision {
            scope: S,
            ordinal,
            cutoff,
        }
    }
    fn contract(units: u64) -> Contract<'static> {
        let objects = ["a", "b", "c", "d"];
        let scopes = ["scope-a", "scope-b", "scope-c", "scope-d"];
        let owners = ["owner-a", "owner-b", "owner-c", "owner-d"];
        let sources = ["source-a", "source-b", "source-c", "source-d"];
        let questions = core::array::from_fn(|i| Question {
            requirement: Requirement {
                key: Key {
                    object: objects[i],
                    read_scope: scopes[i],
                    predicate: Predicate::Presence,
                },
                need: Need::Mandatory(Condition::Present),
                rank: 0,
                max_age: 30,
            },
            owner: owners[i],
            source: sources[i],
            capability: "read",
            kind: ReadKind::ExactObservation,
            max_units: [1, 2, 2, 3][i],
            max_ticks: 10,
        });
        Contract {
            scope: S,
            revision: "proof-v1",
            profile: P,
            questions,
            authorities: [
                PairAuthority {
                    owner: "owner-ab",
                    independent_verifier: "verify-ab",
                },
                PairAuthority {
                    owner: "owner-cd",
                    independent_verifier: "verify-cd",
                },
            ],
            envelope: Limit {
                reads: 4,
                units,
                ticks: 40,
            },
            max_capture_span: 30,
            fallback_after_owner_seal: true,
        }
    }
    fn gate(c: Contract<'static>) -> OwnerGate<'static> {
        OwnerGate {
            decision: decision(1, 100),
            status: OwnerStatus::Active,
            free: c.envelope,
            accounting: P.accounting,
            question_authorized: [true; 4],
            pair_authorized: [true; 2],
        }
    }
    fn binding(seq: Sequence) -> Binding<'static> {
        Binding {
            scope: S,
            revision: "proof-v1",
            profile: P,
            sequence: seq,
        }
    }
    fn hint(g: OwnerGate<'static>, seq: Sequence) -> Hint<'static> {
        Hint {
            binding: binding(seq),
            decision: g.decision,
        }
    }
    fn minus(a: Limit, b: Limit) -> Limit {
        Limit {
            reads: a.reads - b.reads,
            units: a.units - b.units,
            ticks: a.ticks - b.ticks,
        }
    }
    fn start(
        c: Contract<'static>,
        g: OwnerGate<'static>,
        b: Binding<'static>,
        pair: [Letter; 2],
        id: &'static str,
    ) -> Run<'static> {
        Run {
            reservation: Reservation {
                binding: b,
                pair,
                id,
                pair_owner: c.authorities[pair[0].pair()].owner,
                begin: g.decision,
                full: c.bound(pair).unwrap(),
            },
            reads: [ReadState::NotStarted; 2],
            failure: None,
            full_reservation_held: true,
        }
    }
    fn make_read(
        c: Contract<'static>,
        r: Run<'static>,
        g: OwnerGate<'static>,
        slot: usize,
        id: &'static str,
    ) -> ReadRequest<'static> {
        let letter = r.reservation.pair[slot];
        let q = c.questions[letter.idx()];
        ReadRequest {
            reservation_id: r.reservation.id,
            binding: r.reservation.binding,
            letter,
            question_owner: q.owner,
            ticket: Ticket {
                offer: offer(c, letter, g.decision),
                requirement: q.requirement,
                request_id: id,
                issued: g.decision.cutoff,
            },
        }
    }
    fn settle(c: Contract<'static>, q: ReadRequest<'static>, kind: u8) -> ReadReceipt<'static> {
        let t = q.ticket;
        let st = match kind {
            b'T' => FactState::Known {
                value: Answer::Present,
                proof: Witness::DirectExact,
            },
            b'F' => FactState::Known {
                value: Answer::Absent,
                proof: Witness::CompleteExact,
            },
            b'U' => FactState::Unknown,
            _ => panic!("truth"),
        };
        ReadReceipt {
            request: q,
            accepted: decision(t.offer.decision.ordinal + 1, t.issued + 4),
            reply: Reply {
                echoed: t,
                captured: t.issued + 2,
                available: t.issued + 4,
                charged_units: c.questions[q.letter.idx()].max_units,
                state: st,
                reconciliation_witness: false,
            },
        }
    }
    fn failure(r: Run<'static>, g: OwnerGate<'static>) -> FailureSeal<'static> {
        FailureSeal {
            reservation_id: r.reservation.id,
            pair_owner: r.reservation.pair_owner,
            closed: g.decision,
            reason: CloseReason::SettledNonTrue,
            reservation_released: true,
            fallback_authorized: true,
        }
    }
    fn first(c: Contract<'static>, kind: u8) -> (OwnerGate<'static>, Run<'static>) {
        let mut g = gate(c);
        let mut r = start(c, g, binding(Sequence::Abcd), [A, B], "reservation-ab");
        g.free = minus(g.free, r.reservation.full);
        let x = settle(c, make_read(c, r, g, 0, "request-a"), kind);
        g.decision = x.accepted;
        r.reads[0] = ReadState::Settled(x);
        (g, r)
    }
    fn after_failure(c: Contract<'static>, kind: u8) -> (OwnerGate<'static>, Run<'static>) {
        let (mut g, mut r) = first(c, kind);
        r.failure = Some(failure(r, g));
        r.full_reservation_held = false;
        let cost = Limit {
            reads: 1,
            units: c.questions[0].max_units,
            ticks: 4,
        };
        g.free = minus(c.envelope, cost);
        (g, r)
    }
    use Advice::*;
    use Refusal::*;
    #[test]
    fn strict_initial_full_pair_budget_and_authority() {
        let c = contract(4);
        let mut g = gate(c);
        assert!(matches!(
            advise(c, c, g, Some(hint(g, Sequence::Abcd)), [None; 2]),
            WouldStartPair {
                pair: [A, B],
                full: Limit {
                    units: 3,
                    reads: 2,
                    ..
                },
                fallback: false,
                ..
            }
        ));
        assert_eq!(
            advise(c, c, g, Some(hint(g, Sequence::Cdab)), [None; 2]),
            Abstain(Unaffordable)
        );
        g.question_authorized[1] = false;
        assert_eq!(
            advise(c, c, g, Some(hint(g, Sequence::Abcd)), [None; 2]),
            Abstain(Revoked)
        );
        g.question_authorized[1] = true;
        g.free.reads = 1;
        assert_eq!(
            advise(c, c, g, Some(hint(g, Sequence::Abcd)), [None; 2]),
            Abstain(Unaffordable)
        );
        assert_eq!(
            advise(c, c, g, Some(hint(g, Sequence::None)), [None; 2]),
            NoMoreReads
        );
    }
    #[test]
    fn stop_settled_unknown_and_foreign_hint_override_everything() {
        let c = contract(7);
        let mut g = gate(c);
        for (status, r) in [
            (OwnerStatus::Stopped, Stop),
            (OwnerStatus::Complete, Settled),
            (OwnerStatus::Unknown, UnknownOwner),
        ] {
            g.status = status;
            assert_eq!(
                advise(c, c, g, Some(hint(g, Sequence::Abcd)), [None; 2]),
                Abstain(r)
            )
        }
        g.status = OwnerStatus::Active;
        let h = Hint {
            binding: Binding {
                profile: Profile {
                    adapter: "foreign",
                    ..P
                },
                ..binding(Sequence::Abcd)
            },
            decision: g.decision,
        };
        assert_eq!(advise(c, c, g, Some(h), [None; 2]), Abstain(Foreign));
        let mut foreign = c;
        foreign.questions[0].max_units = 2;
        assert_eq!(
            advise(foreign, c, g, Some(hint(g, Sequence::Abcd)), [None; 2]),
            Abstain(ContractMismatch)
        );
    }
    #[test]
    fn pair_lock_must_be_accounted_and_first_question_alone_never_suffices() {
        let c = contract(7);
        let mut g = gate(c);
        let mut r = start(c, g, binding(Sequence::Abcd), [A, B], "reservation-ab");
        assert_eq!(
            advise(c, c, g, None, [Some(r), None]),
            Abstain(Unaffordable)
        );
        g.free = minus(g.free, r.reservation.full);
        assert_eq!(
            advise(c, c, g, None, [Some(r), None]),
            WouldRead {
                reservation_id: r.reservation.id,
                letter: A,
                max: c.questions[0].bound()
            }
        );
        r.full_reservation_held = false;
        assert_eq!(
            advise(c, c, g, None, [Some(r), None]),
            Abstain(MalformedLedger)
        );
        let (mut g, r) = first(c, b'T');
        assert_eq!(
            advise(c, c, g, None, [Some(r), None]),
            WouldRead {
                reservation_id: r.reservation.id,
                letter: B,
                max: c.questions[1].bound()
            }
        );
        g.question_authorized[1] = false;
        assert_eq!(advise(c, c, g, None, [Some(r), None]), Abstain(Revoked));
    }
    #[test]
    fn positive_pair_waits_independent_verifier_without_inferred_terminal_success() {
        let c = contract(7);
        let (mut g, mut r) = first(c, b'T');
        let y = settle(c, make_read(c, r, g, 1, "request-b"), b'T');
        g.decision = y.accepted;
        r.reads[1] = ReadState::Settled(y);
        assert_eq!(
            advise(c, c, g, None, [Some(r), None]),
            AwaitIndependentVerifier {
                reservation_id: "reservation-ab",
                pair: [A, B],
                requests: ["request-a", "request-b"]
            }
        );
        g.decision = decision(9, 135);
        assert_eq!(advise(c, c, g, None, [Some(r), None]), Abstain(Stale));
        g.status = OwnerStatus::Complete;
        assert_eq!(advise(c, c, g, None, [Some(r), None]), Abstain(Settled));
    }
    #[test]
    fn early_nontrue_or_unknown_waits_explicit_owner_failure_closure() {
        let c = contract(7);
        for kind in [b'F', b'U'] {
            let (g, r) = first(c, kind);
            assert_eq!(advise(c, c, g, None, [Some(r), None]), AwaitFailureClosure);
            let (g, mut r) = after_failure(c, kind);
            assert!(matches!(
                advise(c, c, g, None, [Some(r), None]),
                WouldStartPair {
                    pair: [C, D],
                    fallback: true,
                    ..
                }
            ));
            let mut s = r.failure.unwrap();
            s.fallback_authorized = false;
            r.failure = Some(s);
            assert_eq!(
                advise(c, c, g, None, [Some(r), None]),
                Abstain(UnapprovedFallback)
            );
        }
        let c = contract(4);
        let (g, r) = after_failure(c, b'F');
        assert_eq!(
            advise(c, c, g, None, [Some(r), None]),
            Abstain(Unaffordable)
        );
    }
    #[test]
    fn uncertain_pending_or_cancelled_never_continue_or_fallback() {
        let c = contract(7);
        let mut g = gate(c);
        let mut r = start(c, g, binding(Sequence::Abcd), [A, B], "reservation-ab");
        g.free = minus(g.free, r.reservation.full);
        let x = make_read(c, r, g, 0, "request-a");
        r.reads[0] = ReadState::Pending(x);
        assert_eq!(advise(c, c, g, None, [Some(r), None]), AwaitRead);
        r.reads[0] = ReadState::Uncertain(x);
        assert_eq!(advise(c, c, g, None, [Some(r), None]), AwaitOwnerResolution);
        r.failure = Some(failure(r, g));
        r.full_reservation_held = false;
        assert_eq!(advise(c, c, g, None, [Some(r), None]), Abstain(Unsettled));
        r.reads[0] = ReadState::Cancelled;
        assert_eq!(advise(c, c, g, None, [Some(r), None]), Abstain(Stop));
    }
    #[test]
    fn no_mixed_pair_or_cross_owner_or_borrowed_request() {
        let c = contract(7);
        let (mut g, mut r) = first(c, b'T');
        let mut y = settle(c, make_read(c, r, g, 1, "request-b"), b'T');
        g.decision = y.accepted;
        y.request.letter = C;
        r.reads[1] = ReadState::Settled(y);
        assert_eq!(advise(c, c, g, None, [Some(r), None]), Abstain(Foreign));
        let (mut g, mut r) = first(c, b'T');
        let mut y = settle(c, make_read(c, r, g, 1, "request-b"), b'T');
        g.decision = y.accepted;
        y.request.question_owner = "foreign-owner";
        r.reads[1] = ReadState::Settled(y);
        assert_eq!(advise(c, c, g, None, [Some(r), None]), Abstain(Foreign));
        let (mut g, mut r) = first(c, b'T');
        let mut y = settle(c, make_read(c, r, g, 1, "request-b"), b'T');
        g.decision = y.accepted;
        y.request.reservation_id = "different";
        r.reads[1] = ReadState::Settled(y);
        assert_eq!(advise(c, c, g, None, [Some(r), None]), Abstain(Foreign));
        let (mut g, mut r) = first(c, b'T');
        let y = settle(c, make_read(c, r, g, 1, "request-a"), b'T');
        g.decision = y.accepted;
        r.reads[1] = ReadState::Settled(y);
        assert_eq!(advise(c, c, g, None, [Some(r), None]), Abstain(Duplicate));
    }
    #[test]
    fn no_undercharged_failures_no_partial_negative_and_no_future_clocks() {
        let c = contract(7);
        let (g, r) = first(c, b'F');
        let ReadState::Settled(v) = r.reads[0] else {
            panic!()
        };
        for charge in [0, 2] {
            let mut r = r;
            let mut v = v;
            v.reply.charged_units = charge;
            r.reads[0] = ReadState::Settled(v);
            assert_eq!(
                advise(c, c, g, None, [Some(r), None]),
                Abstain(InvalidReceipt)
            )
        }
        let mut w = v;
        w.reply.state = FactState::Known {
            value: Answer::Absent,
            proof: Witness::Partial,
        };
        let mut r = r;
        r.reads[0] = ReadState::Settled(w);
        assert_eq!(
            advise(c, c, g, None, [Some(r), None]),
            Abstain(UnqualifiedWitness)
        );
        w = v;
        w.reply.available += 1;
        r.reads[0] = ReadState::Settled(w);
        assert_eq!(
            advise(c, c, g, None, [Some(r), None]),
            Abstain(InvalidReceipt)
        );
    }
    #[test]
    fn fallback_is_distinct_and_no_speculative_second_after_failure() {
        let c = contract(7);
        let (mut g, mut r) = first(c, b'F');
        let y = settle(c, make_read(c, r, g, 1, "request-b"), b'T');
        g.decision = y.accepted;
        r.reads[1] = ReadState::Settled(y);
        assert_eq!(
            advise(c, c, g, None, [Some(r), None]),
            Abstain(MalformedLedger)
        );
        let (mut g, r) = after_failure(c, b'F');
        let mut s = start(c, g, binding(Sequence::Abcd), [C, D], "reservation-cd");
        g.free = minus(g.free, s.reservation.full);
        assert_eq!(
            advise(c, c, g, None, [Some(r), Some(s)]),
            WouldRead {
                reservation_id: "reservation-cd",
                letter: C,
                max: c.questions[C.idx()].bound()
            }
        );
        s.reservation.pair = [A, B];
        assert_eq!(
            advise(c, c, g, None, [Some(r), Some(s)]),
            Abstain(MalformedLedger)
        );
    }
    #[test]
    fn independently_rejected_positive_pair_requires_exact_verifier_and_ids() {
        let c = contract(9);
        let (mut g, mut r) = first(c, b'T');
        let y = settle(c, make_read(c, r, g, 1, "request-b"), b'T');
        g.decision = y.accepted;
        r.reads[1] = ReadState::Settled(y);
        let mut s = failure(r, g);
        s.reason = CloseReason::VerifierRejected {
            verifier: "verify-ab",
            requests: ["request-a", "request-b"],
        };
        r.failure = Some(s);
        r.full_reservation_held = false;
        g.free = minus(
            c.envelope,
            Limit {
                reads: 2,
                units: 3,
                ticks: 8,
            },
        );
        assert!(matches!(
            advise(c, c, g, None, [Some(r), None]),
            WouldStartPair {
                pair: [C, D],
                fallback: true,
                ..
            }
        ));
        s.reason = CloseReason::VerifierRejected {
            verifier: "verify-cd",
            requests: ["request-a", "request-b"],
        };
        r.failure = Some(s);
        assert_eq!(advise(c, c, g, None, [Some(r), None]), Abstain(Unsettled));
    }
    #[test]
    fn stale_pair_span_is_refused_before_paying_second_read() {
        let mut c = contract(7);
        c.max_capture_span = 2;
        let (g, r) = first(c, b'T');
        assert_eq!(advise(c, c, g, None, [Some(r), None]), Abstain(Stale));
        c.max_capture_span = 12;
        let (g, r) = first(c, b'T');
        assert!(matches!(
            advise(c, c, g, None, [Some(r), None]),
            WouldRead { letter: B, .. }
        ));
        c.max_capture_span = 11;
        let (g, r) = first(c, b'T');
        assert_eq!(advise(c, c, g, None, [Some(r), None]), Abstain(Stale));
    }
    #[test]
    fn released_failed_reservation_does_not_restore_charged_budget() {
        let c = contract(7);
        let (mut g, r) = after_failure(c, b'U');
        g.free = c.envelope;
        assert_eq!(
            advise(c, c, g, None, [Some(r), None]),
            Abstain(Unaffordable)
        );
    }
    #[test]
    fn fresh_hint_cannot_change_pinned_sequence_mid_route() {
        let c = contract(7);
        let (g, r) = first(c, b'T');
        assert_eq!(
            advise(c, c, g, Some(hint(g, Sequence::Bacd)), [Some(r), None]),
            Abstain(Foreign)
        );
        let mut h = hint(g, Sequence::Abcd);
        h.decision = decision(1, 100);
        assert_eq!(advise(c, c, g, Some(h), [Some(r), None]), Abstain(Foreign));
    }
    #[test]
    fn exhaustive_eight_sequences_two_budgets_and_all_three_way_truths() {
        use Sequence::{Abcd, Abdc, Bacd, Badc, Cdab, Cdba, Dcab, Dcba};
        let seqs = [Abcd, Abdc, Bacd, Badc, Cdab, Cdba, Dcab, Dcba];
        // Independent literal plan strings, not the tested Sequence::pairs.
        let labels = [
            b"abcd", b"abdc", b"bacd", b"badc", b"cdab", b"cdba", b"dcab", b"dcba",
        ];
        let letters = [A, B, C, D];
        let costs = [1, 2, 2, 3];
        let ids = ["a-request", "b-request", "c-request", "d-request"];
        let mut cases = 0;
        for budget in [4, 7] {
            let c = contract(budget);
            for (seq, label) in seqs.into_iter().zip(labels) {
                for t0 in [b'T', b'F', b'U'] {
                    for t1 in [b'T', b'F', b'U'] {
                        for t2 in [b'T', b'F', b'U'] {
                            for t3 in [b'T', b'F', b'U'] {
                                let truth = [t0, t1, t2, t3];
                                let mut paid = 0;
                                let mut expected = [None; 4];
                                let mut n = 0;
                                let mut success = false;
                                for (pi, pair) in label.chunks_exact(2).enumerate() {
                                    let i = (pair[0] - b'a') as usize;
                                    let j = (pair[1] - b'a') as usize;
                                    if costs[i] + costs[j] + paid > budget {
                                        if pi == 0 {
                                            break;
                                        } else {
                                            continue;
                                        }
                                    }
                                    expected[n] = Some(letters[i]);
                                    n += 1;
                                    paid += costs[i];
                                    if truth[i] != b'T' {
                                        continue;
                                    }
                                    expected[n] = Some(letters[j]);
                                    n += 1;
                                    paid += costs[j];
                                    if truth[j] == b'T' {
                                        success = true;
                                        break;
                                    }
                                }
                                let mut g = gate(c);
                                let mut runs = [None; 2];
                                let mut actual = [None; 4];
                                let mut k = 0;
                                let mut completed = false;
                                let mut charge = 0;
                                for _ in 0..16 {
                                    let h = if runs[0].is_none() {
                                        Some(hint(g, seq))
                                    } else {
                                        None
                                    };
                                    let v = advise(c, c, g, h, runs);
                                    match v {
                                        WouldStartPair {
                                            binding,
                                            pair,
                                            full,
                                            fallback,
                                        } => {
                                            let i = usize::from(fallback);
                                            assert!(runs[i].is_none());
                                            runs[i] = Some(start(
                                                c,
                                                g,
                                                binding,
                                                pair,
                                                if fallback { "r-fallback" } else { "r-primary" },
                                            ));
                                            g.free = minus(g.free, full);
                                        }
                                        WouldRead {
                                            reservation_id,
                                            letter,
                                            ..
                                        } => {
                                            let i = usize::from(reservation_id == "r-fallback");
                                            let mut r = runs[i].unwrap();
                                            let slot = usize::from(r.reservation.pair[1] == letter);
                                            assert_eq!(r.reads[slot], ReadState::NotStarted);
                                            let x = settle(
                                                c,
                                                make_read(c, r, g, slot, ids[letter.idx()]),
                                                truth[letter.idx()],
                                            );
                                            actual[k] = Some(letter);
                                            k += 1;
                                            charge += x.reply.charged_units;
                                            g.decision = x.accepted;
                                            r.reads[slot] = ReadState::Settled(x);
                                            runs[i] = Some(r);
                                        }
                                        AwaitFailureClosure => {
                                            let i = usize::from(runs[1].is_some());
                                            let mut r = runs[i].unwrap();
                                            let mut used = Limit::ZERO;
                                            for s in r.reads {
                                                if let ReadState::Settled(v) = s {
                                                    used = used
                                                        .add(Limit {
                                                            reads: 1,
                                                            units: v.reply.charged_units,
                                                            ticks: v.reply.available
                                                                - v.request.ticket.issued,
                                                        })
                                                        .unwrap()
                                                }
                                            }
                                            g.free = g
                                                .free
                                                .add(minus(r.reservation.full, used))
                                                .unwrap();
                                            r.failure = Some(failure(r, g));
                                            r.full_reservation_held = false;
                                            runs[i] = Some(r);
                                        }
                                        AwaitIndependentVerifier { .. } => {
                                            completed = true;
                                            break;
                                        }
                                        NoMoreReads | Abstain(Unaffordable) => break,
                                        v => panic!("unexpected {v:?} {seq:?} {truth:?}"),
                                    }
                                }
                                assert_eq!(
                                    (actual, charge, completed),
                                    (expected, paid, success),
                                    "{seq:?} {budget} {truth:?}"
                                );
                                cases += 1;
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(cases, 1296);
    }
}
