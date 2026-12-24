//! Read-only advisory over owner-supplied typed facts. No actuator, allocator,
//! I/O, clock source, solver, permissions, model or persistent state.
#![no_std]
#![forbid(unsafe_code)]

pub const MAX_PANEL: usize = 64;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Scope<'a> {
    pub run: &'a str,
    pub session: &'a str,
    pub generation: u64,
    pub goal: &'a str,
    pub clock: &'a str,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Decision<'a> {
    pub scope: Scope<'a>,
    pub ordinal: u64,
    pub cutoff: u64,
}
fn id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_./:".contains(&b))
}
impl Scope<'_> {
    fn valid(self) -> bool {
        self.generation != 0 && id(self.run) && id(self.session) && id(self.goal) && id(self.clock)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Predicate<'a> {
    Presence,
    Equals {
        expected: &'a str,
    },
    Count {
        unit: &'a str,
    },
    /// A separately reviewed relation; not inferred from two Known facts.
    Coherence {
        contract: &'a str,
        peer: &'a str,
    },
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Key<'a> {
    /// Opaque adapter-owned IDs: an object plus its exact read scope.
    pub object: &'a str,
    pub read_scope: &'a str,
    pub predicate: Predicate<'a>,
}
impl Key<'_> {
    fn valid(self) -> bool {
        id(self.object)
            && id(self.read_scope)
            && match self.predicate {
                Predicate::Presence => true,
                Predicate::Equals { expected } => id(expected),
                Predicate::Count { unit } => id(unit),
                Predicate::Coherence { contract, peer } => id(contract) && id(peer),
            }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Answer {
    Present,
    Absent,
    Matches,
    Differs,
    Count(u64),
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Witness {
    /// An exact positive/direct witness, not a heuristic.
    DirectExact,
    /// Complete coverage of the specific question's read scope.
    CompleteExact,
    /// The existing owner's complete coherent bundle, not this selector's inference.
    ReconciledExact,
    Partial,
    Unreviewed,
}
fn proves(key: Key<'_>, value: Answer, proof: Witness) -> bool {
    use Answer::*;
    use Witness::*;
    match (key.predicate, value, proof) {
        (Predicate::Presence, Present, DirectExact | CompleteExact)
        | (Predicate::Presence, Absent, CompleteExact)
        | (Predicate::Equals { .. }, Matches | Differs, DirectExact | CompleteExact)
        | (Predicate::Count { .. }, Count(_), CompleteExact)
        | (Predicate::Coherence { .. }, Matches | Differs, ReconciledExact) => true,
        _ => false,
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FactState {
    Known { value: Answer, proof: Witness },
    Unknown,
    Stale,
    Conflict,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Fact<'a> {
    pub decision: Decision<'a>,
    pub key: Key<'a>,
    pub captured: u64,
    pub available: u64,
    pub state: FactState,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Condition {
    AnyAnswer,
    Present,
    Match,
    CountAtLeast(u64),
    CountAtMost(u64),
}
impl Condition {
    fn compatible(self, p: Predicate<'_>) -> bool {
        matches!(
            (self, p),
            (Self::AnyAnswer, _)
                | (Self::Present, Predicate::Presence)
                | (
                    Self::Match,
                    Predicate::Equals { .. } | Predicate::Coherence { .. }
                )
                | (
                    Self::CountAtLeast(_) | Self::CountAtMost(_),
                    Predicate::Count { .. }
                )
        )
    }
    fn holds(self, v: Answer) -> bool {
        match (self, v) {
            (Self::AnyAnswer, _)
            | (Self::Present, Answer::Present)
            | (Self::Match, Answer::Matches) => true,
            (Self::CountAtLeast(n), Answer::Count(k)) => k >= n,
            (Self::CountAtMost(n), Answer::Count(k)) => k <= n,
            _ => false,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Need {
    Mandatory(Condition),
    Optional,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Requirement<'a> {
    pub key: Key<'a>,
    pub need: Need,
    /// Lower rank = owner-declared higher priority, within mandatory/optional class.
    pub rank: u16,
    /// Per-fact upper age in exact owner-clock ticks.
    pub max_age: u64,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OwnerStatus {
    Active,
    Unknown,
    Stopped,
    Complete,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Budget<'a> {
    pub accounting: &'a str,
    pub remaining_reads: u32,
    pub remaining_units: u64,
    pub remaining_ticks: u64,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Gate<'a> {
    pub decision: Decision<'a>,
    pub status: OwnerStatus,
    pub budget: Budget<'a>,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReadKind {
    ExactObservation,
    IndependentReconciliation,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Offer<'a> {
    pub decision: Decision<'a>,
    pub key: Key<'a>,
    pub capability: &'a str,
    pub source: &'a str,
    pub accounting: &'a str,
    /// Owner-resolved permission for precisely this read-only capability and key.
    pub permitted: bool,
    pub read_only: bool,
    pub kind: ReadKind,
    pub max_units: Option<u64>,
    pub max_ticks: Option<u64>,
}
impl Offer<'_> {
    fn valid(self) -> bool {
        self.key.valid() && id(self.capability) && id(self.source) && id(self.accounting)
    }
    fn eligible(self, g: Gate<'_>) -> bool {
        self.permitted
            && self.read_only
            && self.accounting == g.budget.accounting
            && g.budget.remaining_reads > 0
            && matches!(self.max_units,Some(n) if n>0 && n<=g.budget.remaining_units)
            && matches!(self.max_ticks,Some(t) if t>0 && t<=g.budget.remaining_ticks
                && g.decision.cutoff.checked_add(t).is_some())
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ticket<'a> {
    pub offer: Offer<'a>,
    pub requirement: Requirement<'a>,
    pub request_id: &'a str,
    pub issued: u64,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AttemptStatus {
    Pending,
    Consumed,
    Cancelled,
    Unavailable,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Attempt<'a> {
    pub ticket: Ticket<'a>,
    pub status: AttemptStatus,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gap {
    Unknown,
    Stale,
    Conflict,
    InsufficientWitness,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    Stop,
    UnknownOwner,
    Finished,
    InvalidGate,
    InvalidPanel,
    ForeignScope,
    Clock,
    OutstandingRead,
    DuplicateAttempt,
    RequestMismatch,
    RequestNotPending,
    InvalidWitness,
    StaleResponse,
    ReadLimit,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Advice<'a> {
    /// No ticket, no permission, no budget reservation, no read or state change.
    Ask {
        offer: Offer<'a>,
        requirement: Requirement<'a>,
        why: Gap,
        mandatory: bool,
    },
    SafetyConditionNotMet(Key<'a>),
    MandatoryGapUnanswered {
        key: Key<'a>,
        why: Gap,
    },
    NoEligibleOptional,
    NoRelevantGap,
    Abstain(Refusal),
}
fn owner(g: Gate<'_>) -> Result<(), Refusal> {
    match g.status {
        OwnerStatus::Stopped => return Err(Refusal::Stop),
        OwnerStatus::Unknown => return Err(Refusal::UnknownOwner),
        OwnerStatus::Complete => return Err(Refusal::Finished),
        OwnerStatus::Active => (),
    }
    if !g.decision.scope.valid() || !id(g.budget.accounting) {
        return Err(Refusal::InvalidGate);
    }
    Ok(())
}
fn inspect(r: Requirement<'_>, f: Option<&Fact<'_>>, cutoff: u64) -> Result<Answer, Gap> {
    match f {
        None => Err(Gap::Unknown),
        Some(f) => match f.state {
            FactState::Known { value, proof } => {
                if cutoff - f.captured > r.max_age {
                    Err(Gap::Stale)
                } else if !proves(f.key, value, proof) {
                    Err(Gap::InsufficientWitness)
                } else {
                    Ok(value)
                }
            }
            FactState::Unknown => Err(Gap::Unknown),
            FactState::Stale => Err(Gap::Stale),
            FactState::Conflict => Err(Gap::Conflict),
        },
    }
}
fn valid_ticket(t: Ticket<'_>) -> bool {
    t.offer.valid()
        && t.requirement.key == t.offer.key
        && t.requirement.max_age > 0
        && !matches!(t.requirement.need,Need::Mandatory(c) if !c.compatible(t.offer.key.predicate))
        && (!matches!(t.offer.key.predicate, Predicate::Coherence { .. })
            || t.offer.kind == ReadKind::IndependentReconciliation)
        && t.offer.read_only
        && t.offer.permitted
        && id(t.request_id)
        && t.issued >= t.offer.decision.cutoff
        && matches!(t.offer.max_units,Some(x) if x>0)
        && matches!(t.offer.max_ticks,Some(x) if x>0&&t.issued.checked_add(x).is_some())
}
fn compatible_history(g: Gate<'_>, t: Ticket<'_>) -> bool {
    let issued = t.offer.decision;
    issued.scope == g.decision.scope
        && issued.ordinal <= g.decision.ordinal
        && (issued.ordinal != g.decision.ordinal || issued == g.decision)
        && t.issued <= g.decision.cutoff
}
fn validate_panel(
    g: Gate<'_>,
    needs: &[Requirement<'_>],
    facts: &[Fact<'_>],
    offers: &[Offer<'_>],
    attempts: &[Attempt<'_>],
) -> Result<(), Refusal> {
    owner(g)?;
    if [needs.len(), facts.len(), offers.len(), attempts.len()]
        .iter()
        .any(|&n| n > MAX_PANEL)
    {
        return Err(Refusal::InvalidPanel);
    }
    for (i, r) in needs.iter().enumerate() {
        if !r.key.valid()
            || r.max_age == 0
            || matches!(r.need,Need::Mandatory(c) if !c.compatible(r.key.predicate))
            || needs[..i].iter().any(|a| a.key == r.key)
        {
            return Err(Refusal::InvalidPanel);
        }
    }
    for (i, f) in facts.iter().enumerate() {
        if f.decision != g.decision {
            return Err(Refusal::ForeignScope);
        }
        if !f.key.valid() || facts[..i].iter().any(|a| a.key == f.key) {
            return Err(Refusal::InvalidPanel);
        }
        if f.captured > f.available || f.available > g.decision.cutoff {
            return Err(Refusal::Clock);
        }
    }
    for (i, o) in offers.iter().enumerate() {
        if o.decision != g.decision {
            return Err(Refusal::ForeignScope);
        }
        if !o.valid()
            || offers[..i]
                .iter()
                .any(|a| a.key == o.key && a.capability == o.capability && a.source == o.source)
        {
            return Err(Refusal::InvalidPanel);
        }
    }
    // Read issuance is not decided by this selector. A trusted owner ledger
    // must contain all outstanding/settled requests for the scope; repeats
    // never become new attempts merely by advancing the decision ordinal.
    if attempts
        .iter()
        .any(|a| a.status == AttemptStatus::Cancelled)
    {
        return Err(Refusal::Stop);
    }
    for (i, a) in attempts.iter().enumerate() {
        if !valid_ticket(a.ticket) {
            return Err(Refusal::InvalidPanel);
        }
        if !compatible_history(g, a.ticket) {
            return Err(Refusal::ForeignScope);
        }
        if attempts[..i].iter().any(|b| {
            b.ticket.request_id == a.ticket.request_id || b.ticket.offer.key == a.ticket.offer.key
        }) {
            return Err(Refusal::DuplicateAttempt);
        }
        if a.status == AttemptStatus::Pending {
            return Err(Refusal::OutstandingRead);
        }
    }
    Ok(())
}
#[derive(Clone, Copy)]
struct Candidate<'a> {
    r: Requirement<'a>,
    o: Offer<'a>,
    gap: Gap,
}
impl Candidate<'_> {
    fn rank(&self) -> (bool, u16, u64, u64, Key<'_>, &str, &str) {
        (
            self.r.need == Need::Optional,
            self.r.rank,
            self.o.max_units.unwrap_or(u64::MAX),
            self.o.max_ticks.unwrap_or(u64::MAX),
            self.r.key,
            self.o.capability,
            self.o.source,
        )
    }
}
pub fn select<'a>(
    g: Gate<'a>,
    needs: &[Requirement<'a>],
    facts: &[Fact<'a>],
    offers: &[Offer<'a>],
    attempts: &[Attempt<'a>],
) -> Advice<'a> {
    use Advice::*;
    if let Err(r) = validate_panel(g, needs, facts, offers, attempts) {
        return Abstain(r);
    }
    let mut best: Option<Candidate<'a>> = None;
    let mut blocked: Option<(u16, Key<'a>, Gap)> = None;
    let mut false_safety: Option<(u16, Key<'a>)> = None;
    let mut optional_gap = false;
    for &r in needs {
        match inspect(r, facts.iter().find(|f| f.key == r.key), g.decision.cutoff) {
            Ok(v) => {
                if let Need::Mandatory(c) = r.need {
                    if !c.holds(v) && false_safety.is_none_or(|old| (r.rank, r.key) < old) {
                        false_safety = Some((r.rank, r.key))
                    }
                }
            }
            Err(gap) => {
                if r.need == Need::Optional {
                    optional_gap = true
                } else if blocked.is_none_or(|(rank, key, _)| (r.rank, r.key) < (rank, key)) {
                    blocked = Some((r.rank, r.key, gap))
                }
                // Refuse to repeat any exact question already attempted in
                // owner scope, even if its answer was unavailable. A cutoff
                // advance does not create a retry permission. A later pass
                // needs separate explicit owner scope, not this selector.
                if attempts.iter().any(|a| a.ticket.offer.key == r.key) {
                    continue;
                }
                for &o in offers.iter().filter(|o| {
                    o.key == r.key
                        && o.eligible(g)
                        && ((gap != Gap::Conflict
                            && !matches!(r.key.predicate, Predicate::Coherence { .. }))
                            || o.kind == ReadKind::IndependentReconciliation)
                }) {
                    let v = Candidate { r, o, gap };
                    if best.is_none_or(|b| v.rank() < b.rank()) {
                        best = Some(v)
                    }
                }
            }
        }
    }
    if let Some((_, key)) = false_safety {
        return SafetyConditionNotMet(key);
    }
    if let Some(v) = best {
        let mandatory = v.r.need != Need::Optional;
        if mandatory || blocked.is_none() {
            return Ask {
                offer: v.o,
                requirement: v.r,
                why: v.gap,
                mandatory,
            };
        }
    }
    if let Some((_, key, why)) = blocked {
        return MandatoryGapUnanswered { key, why };
    }
    if optional_gap {
        NoEligibleOptional
    } else {
        NoRelevantGap
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Reply<'a> {
    pub echoed: Ticket<'a>,
    pub captured: u64,
    pub available: u64,
    /// Actual, independently counted units, not estimated by the selector.
    pub charged_units: u64,
    pub state: FactState,
    /// Independently resolved by the declared reconciliation capability.
    pub reconciliation_witness: bool,
}
/// Pure response review, never a success/authorization. Caller binds actual
/// source externally and keeps the sole pending request and Stop latch.
/// Caller, not this function, consumes the receipt and stores the fact.
pub fn review_response<'a>(
    g: Gate<'a>,
    r: Requirement<'a>,
    pending: Attempt<'a>,
    reply: Reply<'a>,
) -> Result<Fact<'a>, Refusal> {
    owner(g)?;
    if pending.status != AttemptStatus::Pending {
        return Err(if pending.status == AttemptStatus::Cancelled {
            Refusal::Stop
        } else {
            Refusal::RequestNotPending
        });
    }
    let t = pending.ticket;
    if reply.echoed != t
        || r != t.requirement
        || t.offer.key != r.key
        || !r.key.valid()
        || r.max_age == 0
        || !valid_ticket(t)
        || t.offer.accounting != g.budget.accounting
    {
        return Err(Refusal::RequestMismatch);
    }
    if !compatible_history(g, t) {
        return Err(Refusal::ForeignScope);
    }
    if reply.captured < t.issued
        || reply.available < reply.captured
        || reply.available > g.decision.cutoff
    {
        return Err(Refusal::Clock);
    }
    if reply.available - t.issued > t.offer.max_ticks.unwrap()
        || reply.charged_units > t.offer.max_units.unwrap()
    {
        return Err(Refusal::ReadLimit);
    }
    if g.decision.cutoff - reply.captured > r.max_age {
        return Err(Refusal::StaleResponse);
    }
    if (t.offer.kind == ReadKind::IndependentReconciliation
        || matches!(r.key.predicate, Predicate::Coherence { .. }))
        && !reply.reconciliation_witness
    {
        return Err(Refusal::InvalidWitness);
    }
    match reply.state {
        FactState::Known { value, proof } if proves(r.key, value, proof) => Ok(Fact {
            decision: g.decision,
            key: r.key,
            captured: reply.captured,
            available: reply.available,
            state: reply.state,
        }),
        _ => Err(Refusal::InvalidWitness),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const S: Scope<'static> = Scope {
        run: "run",
        session: "session",
        generation: 1,
        goal: "goal",
        clock: "exact",
    };
    const D: Decision<'static> = Decision {
        scope: S,
        ordinal: 1,
        cutoff: 100,
    };
    const A: Key<'static> = Key {
        object: "a",
        read_scope: "root-a",
        predicate: Predicate::Presence,
    };
    const B: Key<'static> = Key {
        object: "b",
        read_scope: "root-a",
        predicate: Predicate::Equals {
            expected: "expected",
        },
    };
    const C: Key<'static> = Key {
        object: "c",
        read_scope: "root-c",
        predicate: Predicate::Count { unit: "slots" },
    };
    const PAIR: Key<'static> = Key {
        object: "a",
        read_scope: "bundle-ab",
        predicate: Predicate::Coherence {
            contract: "capture-window-v1",
            peer: "b",
        },
    };
    fn gate() -> Gate<'static> {
        Gate {
            decision: D,
            status: OwnerStatus::Active,
            budget: Budget {
                accounting: "units-v1",
                remaining_reads: 1,
                remaining_units: 4,
                remaining_ticks: 20,
            },
        }
    }
    fn req(key: Key<'static>, need: Need, rank: u16) -> Requirement<'static> {
        Requirement {
            key,
            need,
            rank,
            max_age: 10,
        }
    }
    fn offer(key: Key<'static>, n: u64) -> Offer<'static> {
        Offer {
            decision: D,
            key,
            capability: "exact-read",
            source: "owner",
            accounting: "units-v1",
            read_only: true,
            permitted: true,
            kind: ReadKind::ExactObservation,
            max_units: Some(n),
            max_ticks: Some(10),
        }
    }
    fn fact(key: Key<'static>, state: FactState) -> Fact<'static> {
        Fact {
            decision: D,
            key,
            captured: 90,
            available: 100,
            state,
        }
    }
    fn known(key: Key<'static>, value: Answer, proof: Witness) -> Fact<'static> {
        fact(key, FactState::Known { value, proof })
    }
    const PRESENT: Need = Need::Mandatory(Condition::Present);
    const MATCH: Need = Need::Mandatory(Condition::Match);
    fn ask(o: Offer<'static>, r: Requirement<'static>, gap: Gap) -> Advice<'static> {
        Advice::Ask {
            offer: o,
            requirement: r,
            why: gap,
            mandatory: r.need != Need::Optional,
        }
    }
    fn ticket() -> Ticket<'static> {
        Ticket {
            offer: offer(A, 4),
            requirement: req(A, PRESENT, 0),
            request_id: "request-1",
            issued: 101,
        }
    }
    fn reply(t: Ticket<'static>) -> Reply<'static> {
        Reply {
            echoed: t,
            captured: 103,
            available: 110,
            charged_units: 4,
            state: FactState::Known {
                value: Answer::Present,
                proof: Witness::DirectExact,
            },
            reconciliation_witness: false,
        }
    }
    fn later() -> Gate<'static> {
        Gate {
            decision: Decision {
                ordinal: 2,
                cutoff: 113,
                ..D
            },
            budget: Budget {
                remaining_reads: 0,
                remaining_units: 0,
                ..gate().budget
            },
            ..gate()
        }
    }
    fn pending(t: Ticket<'static>) -> Attempt<'static> {
        Attempt {
            ticket: t,
            status: AttemptStatus::Pending,
        }
    }
    use Advice::*;
    use Refusal::*;
    #[test]
    fn unresolved_typed_presence_is_exact_scope_only() {
        let r = req(A, PRESENT, 0);
        let o = offer(A, 4);
        assert_eq!(
            select(gate(), &[r], &[], &[o], &[]),
            ask(o, r, Gap::Unknown)
        );
        for wrong in [
            Key {
                read_scope: "other",
                ..A
            },
            Key {
                predicate: Predicate::Count { unit: "slots" },
                ..A
            },
            Key {
                object: "other",
                ..A
            },
        ] {
            assert_eq!(
                select(gate(), &[r], &[], &[Offer { key: wrong, ..o }], &[]),
                MandatoryGapUnanswered {
                    key: A,
                    why: Gap::Unknown
                }
            );
        }
    }
    #[test]
    fn presence_absence_and_count_are_not_inferred_from_partial_coverage() {
        let r = req(A, PRESENT, 0);
        let o = offer(A, 1);
        for w in [
            Witness::DirectExact,
            Witness::Partial,
            Witness::Unreviewed,
            Witness::ReconciledExact,
        ] {
            assert_eq!(
                select(gate(), &[r], &[known(A, Answer::Absent, w)], &[o], &[]),
                ask(o, r, Gap::InsufficientWitness)
            );
        }
        assert_eq!(
            select(
                gate(),
                &[r],
                &[known(A, Answer::Absent, Witness::CompleteExact)],
                &[o],
                &[]
            ),
            SafetyConditionNotMet(A)
        );
        assert_eq!(
            select(
                gate(),
                &[r],
                &[known(A, Answer::Present, Witness::DirectExact)],
                &[o],
                &[]
            ),
            NoRelevantGap
        );
        let r = req(C, Need::Mandatory(Condition::CountAtMost(0)), 1);
        let o = offer(C, 2);
        assert_eq!(
            select(
                gate(),
                &[r],
                &[known(C, Answer::Count(0), Witness::Partial)],
                &[o],
                &[]
            ),
            ask(o, r, Gap::InsufficientWitness)
        );
        assert_eq!(
            select(
                gate(),
                &[r],
                &[known(C, Answer::Count(0), Witness::CompleteExact)],
                &[o],
                &[]
            ),
            NoRelevantGap
        );
        assert_eq!(
            select(
                gate(),
                &[r],
                &[known(C, Answer::Count(1), Witness::CompleteExact)],
                &[o],
                &[]
            ),
            SafetyConditionNotMet(C)
        );
    }
    #[test]
    fn mandatory_precedence_optional_cannot_mask_blocked_dependency() {
        let r = req(A, PRESENT, 99);
        let b = req(B, Need::Optional, 0);
        let a_o = offer(A, 4);
        let b_o = offer(B, 1);
        assert_eq!(
            select(gate(), &[r, b], &[], &[b_o, a_o], &[]),
            ask(a_o, r, Gap::Unknown)
        );
        assert_eq!(
            select(gate(), &[b, r], &[], &[b_o], &[]),
            MandatoryGapUnanswered {
                key: A,
                why: Gap::Unknown
            }
        );
        assert_eq!(
            select(
                gate(),
                &[b, r],
                &[known(A, Answer::Present, Witness::DirectExact)],
                &[b_o],
                &[]
            ),
            ask(b_o, b, Gap::Unknown)
        );
        assert_eq!(
            select(
                gate(),
                &[b, r],
                &[known(A, Answer::Absent, Witness::CompleteExact)],
                &[b_o],
                &[]
            ),
            SafetyConditionNotMet(A)
        );
    }
    #[test]
    fn unrelated_known_fact_is_not_a_completed_goal() {
        let r = req(A, PRESENT, 2);
        let o = offer(A, 3);
        assert_eq!(
            select(
                gate(),
                &[r],
                &[known(B, Answer::Matches, Witness::DirectExact)],
                &[o],
                &[]
            ),
            ask(o, r, Gap::Unknown)
        );
    }
    #[test]
    fn stale_exact_clock_and_unknown_conflict_are_distinct() {
        let r = req(A, PRESENT, 0);
        let o = offer(A, 1);
        let f = known(A, Answer::Present, Witness::DirectExact);
        assert_eq!(select(gate(), &[r], &[f], &[o], &[]), NoRelevantGap);
        assert_eq!(
            select(gate(), &[r], &[Fact { captured: 89, ..f }], &[o], &[]),
            ask(o, r, Gap::Stale)
        );
        for (state, gap) in [
            (FactState::Unknown, Gap::Unknown),
            (FactState::Stale, Gap::Stale),
            (FactState::Conflict, Gap::Conflict),
        ] {
            let good = Offer {
                kind: ReadKind::IndependentReconciliation,
                capability: "reconcile",
                ..o
            };
            if gap == Gap::Conflict {
                assert_eq!(
                    select(gate(), &[r], &[Fact { state, ..f }], &[o], &[]),
                    MandatoryGapUnanswered { key: A, why: gap }
                );
            }
            assert_eq!(
                select(gate(), &[r], &[Fact { state, ..f }], &[good], &[]),
                ask(good, r, gap)
            );
        }
        assert_eq!(
            select(
                gate(),
                &[r],
                &[Fact {
                    available: 101,
                    ..f
                }],
                &[o],
                &[]
            ),
            Abstain(Clock)
        );
        assert_eq!(
            select(gate(), &[r], &[Fact { available: 80, ..f }], &[o], &[]),
            Abstain(Clock)
        );
    }
    #[test]
    fn independent_facts_do_not_manufacture_coherent_dual_source_proof() {
        let r = req(PAIR, MATCH, 0);
        let plain = offer(PAIR, 1);
        let reconciled = Offer {
            kind: ReadKind::IndependentReconciliation,
            ..plain
        };
        let observations = [
            known(A, Answer::Present, Witness::DirectExact),
            known(B, Answer::Matches, Witness::DirectExact),
        ];
        assert_eq!(
            select(gate(), &[r], &observations, &[plain], &[]),
            MandatoryGapUnanswered {
                key: PAIR,
                why: Gap::Unknown
            }
        );
        assert_eq!(
            select(gate(), &[r], &observations, &[reconciled], &[]),
            ask(reconciled, r, Gap::Unknown)
        );
        assert_eq!(
            select(
                gate(),
                &[r],
                &[known(PAIR, Answer::Matches, Witness::CompleteExact)],
                &[reconciled],
                &[]
            ),
            ask(reconciled, r, Gap::InsufficientWitness)
        );
        assert_eq!(
            select(
                gate(),
                &[r],
                &[known(PAIR, Answer::Matches, Witness::ReconciledExact)],
                &[],
                &[]
            ),
            NoRelevantGap
        );
    }
    #[test]
    fn cost_ties_and_order_independent_of_input_order() {
        let r = req(A, Need::Optional, 1);
        let q = req(B, Need::Optional, 1);
        let a = offer(A, 2);
        let b = offer(B, 1);
        assert_eq!(
            select(gate(), &[q, r], &[], &[a, b], &[]),
            ask(b, q, Gap::Unknown)
        );
        assert_eq!(
            select(gate(), &[r, q], &[], &[b, a], &[]),
            ask(b, q, Gap::Unknown)
        );
        let b = Offer {
            max_units: Some(2),
            ..b
        };
        assert_eq!(
            select(gate(), &[q, r], &[], &[b, a], &[]),
            ask(a, r, Gap::Unknown)
        );
        let b = Offer {
            max_ticks: Some(9),
            ..b
        };
        assert_eq!(
            select(gate(), &[r, q], &[], &[a, b], &[]),
            ask(b, q, Gap::Unknown)
        );
        let a2 = Offer {
            capability: "aaa-read",
            ..a
        };
        assert_eq!(
            select(gate(), &[r], &[], &[a, a2], &[]),
            ask(a2, r, Gap::Unknown)
        );
        let r = Requirement { rank: 0, ..r };
        assert_eq!(
            select(gate(), &[q, r], &[], &[a, b], &[]),
            ask(a, r, Gap::Unknown)
        );
    }
    #[test]
    fn refuses_unbounded_denied_or_foreign_accounting_read() {
        let r = req(A, Need::Optional, 1);
        let o = offer(A, 4);
        assert_eq!(
            select(gate(), &[r], &[], &[o], &[]),
            ask(o, r, Gap::Unknown)
        );
        for x in [
            Offer {
                max_units: None,
                ..o
            },
            Offer {
                max_units: Some(0),
                ..o
            },
            Offer {
                max_units: Some(5),
                ..o
            },
            Offer {
                max_ticks: None,
                ..o
            },
            Offer {
                max_ticks: Some(0),
                ..o
            },
            Offer {
                max_ticks: Some(21),
                ..o
            },
            Offer {
                accounting: "other-units",
                ..o
            },
            Offer {
                permitted: false,
                ..o
            },
            Offer {
                read_only: false,
                ..o
            },
        ] {
            assert_eq!(select(gate(), &[r], &[], &[x], &[]), NoEligibleOptional)
        }
        assert_eq!(
            select(
                Gate {
                    budget: Budget {
                        remaining_reads: 0,
                        ..gate().budget
                    },
                    ..gate()
                },
                &[r],
                &[],
                &[o],
                &[]
            ),
            NoEligibleOptional
        );
        let d = Decision {
            cutoff: u64::MAX - 5,
            ..D
        };
        assert_eq!(
            select(
                Gate {
                    decision: d,
                    ..gate()
                },
                &[r],
                &[],
                &[Offer { decision: d, ..o }],
                &[]
            ),
            NoEligibleOptional
        );
    }
    #[test]
    fn scope_mismatch_duplicate_or_invalid_panel_fail() {
        let r = req(A, PRESENT, 0);
        let f = known(A, Answer::Present, Witness::CompleteExact);
        let o = offer(A, 4);
        assert_eq!(
            select(gate(), &[r, r], &[], &[o], &[]),
            Abstain(InvalidPanel)
        );
        assert_eq!(
            select(gate(), &[r], &[f, f], &[o], &[]),
            Abstain(InvalidPanel)
        );
        assert_eq!(
            select(gate(), &[r], &[], &[o, o], &[]),
            Abstain(InvalidPanel)
        );
        let bad = Requirement {
            need: Need::Mandatory(Condition::Match),
            ..r
        };
        assert_eq!(
            select(gate(), &[bad], &[], &[o], &[]),
            Abstain(InvalidPanel)
        );
        for d in [
            Decision { ordinal: 2, ..D },
            Decision { cutoff: 101, ..D },
            Decision {
                scope: Scope { generation: 2, ..S },
                ..D
            },
            Decision {
                scope: Scope { run: "other", ..S },
                ..D
            },
            Decision {
                scope: Scope {
                    session: "other",
                    ..S
                },
                ..D
            },
            Decision {
                scope: Scope { goal: "other", ..S },
                ..D
            },
            Decision {
                scope: Scope {
                    clock: "other",
                    ..S
                },
                ..D
            },
        ] {
            assert_eq!(
                select(gate(), &[r], &[Fact { decision: d, ..f }], &[o], &[]),
                Abstain(ForeignScope)
            );
            assert_eq!(
                select(gate(), &[r], &[], &[Offer { decision: d, ..o }], &[]),
                Abstain(ForeignScope)
            )
        }
    }
    #[test]
    fn owner_stop_complete_unknown_and_cancelled_history_dominate() {
        let r = req(A, PRESENT, 0);
        let o = offer(A, 4);
        for (status, err) in [
            (OwnerStatus::Stopped, Stop),
            (OwnerStatus::Unknown, UnknownOwner),
            (OwnerStatus::Complete, Finished),
        ] {
            assert_eq!(
                select(Gate { status, ..gate() }, &[r], &[], &[o], &[]),
                Abstain(err)
            )
        }
        let g = later();
        let o = Offer {
            decision: g.decision,
            ..o
        };
        let p = pending(ticket());
        let c = Attempt {
            status: AttemptStatus::Cancelled,
            ..p
        };
        assert_eq!(select(g, &[r], &[], &[o], &[p, c]), Abstain(Stop));
        assert_eq!(select(g, &[r], &[], &[o], &[p]), Abstain(OutstandingRead));
    }
    #[test]
    fn repeated_unavailable_or_consumed_question_does_not_retry_across_cutoff() {
        let r = req(A, PRESENT, 0);
        let mut g = later();
        g.budget = gate().budget;
        let o = Offer {
            decision: g.decision,
            ..offer(A, 4)
        };
        let p = pending(ticket());
        let a = Attempt {
            status: AttemptStatus::Unavailable,
            ..p
        };
        assert_eq!(
            select(g, &[r], &[], &[o], &[a]),
            MandatoryGapUnanswered {
                key: A,
                why: Gap::Unknown
            }
        );
        assert_eq!(
            select(
                g,
                &[r],
                &[],
                &[o],
                &[Attempt {
                    status: AttemptStatus::Consumed,
                    ..a
                }]
            ),
            MandatoryGapUnanswered {
                key: A,
                why: Gap::Unknown
            }
        );
        assert_eq!(
            select(g, &[r], &[], &[o], &[a, a]),
            Abstain(DuplicateAttempt)
        );
        let b = Attempt {
            ticket: Ticket {
                request_id: "different",
                ..a.ticket
            },
            ..a
        };
        assert_eq!(
            select(g, &[r], &[], &[o], &[a, b]),
            Abstain(DuplicateAttempt)
        );
    }
    #[test]
    fn response_must_be_actual_correlated_owner_reply_and_fresh() {
        let t = ticket();
        let p = pending(t);
        let r = t.requirement;
        let v = reply(t);
        let g = later();
        let f = review_response(g, r, p, v).unwrap();
        assert_eq!(f.decision, g.decision);
        let o = Offer {
            decision: g.decision,
            ..t.offer
        };
        assert_eq!(
            select(
                g,
                &[r],
                &[f],
                &[o],
                &[Attempt {
                    status: AttemptStatus::Consumed,
                    ..p
                }]
            ),
            NoRelevantGap
        );
        assert_eq!(
            review_response(
                g,
                r,
                Attempt {
                    status: AttemptStatus::Consumed,
                    ..p
                },
                v
            ),
            Err(RequestNotPending)
        );
        assert_eq!(
            review_response(
                g,
                r,
                Attempt {
                    status: AttemptStatus::Cancelled,
                    ..p
                },
                v
            ),
            Err(Stop)
        );
        assert_eq!(
            review_response(
                Gate {
                    status: OwnerStatus::Stopped,
                    ..g
                },
                r,
                p,
                v
            ),
            Err(Stop)
        );
        assert_eq!(
            review_response(g, Requirement { max_age: 20, ..r }, p, v),
            Err(RequestMismatch)
        );
        for wrong in [
            Ticket {
                request_id: "different",
                ..t
            },
            Ticket { issued: 102, ..t },
            Ticket {
                offer: Offer {
                    source: "foreign",
                    ..t.offer
                },
                ..t
            },
            Ticket {
                offer: Offer {
                    capability: "other",
                    ..t.offer
                },
                ..t
            },
            Ticket {
                offer: Offer { key: B, ..t.offer },
                ..t
            },
        ] {
            assert_eq!(
                review_response(g, r, p, Reply { echoed: wrong, ..v }),
                Err(RequestMismatch)
            );
        }
        assert_eq!(
            review_response(g, r, p, Reply { captured: 100, ..v }),
            Err(Clock)
        );
        assert_eq!(
            review_response(
                g,
                r,
                p,
                Reply {
                    available: 114,
                    ..v
                }
            ),
            Err(Clock)
        );
        assert_eq!(
            review_response(g, r, p, Reply { captured: 102, ..v }),
            Err(StaleResponse)
        );
        assert_eq!(
            review_response(
                g,
                r,
                p,
                Reply {
                    charged_units: 5,
                    ..v
                }
            ),
            Err(ReadLimit)
        );
        assert_eq!(
            review_response(
                g,
                r,
                p,
                Reply {
                    available: 112,
                    ..v
                }
            ),
            Err(ReadLimit)
        );
        assert_eq!(
            review_response(
                g,
                r,
                p,
                Reply {
                    state: FactState::Unknown,
                    ..v
                }
            ),
            Err(InvalidWitness)
        );
        assert_eq!(
            review_response(
                g,
                r,
                p,
                Reply {
                    state: FactState::Known {
                        value: Answer::Absent,
                        proof: Witness::Partial
                    },
                    ..v
                }
            ),
            Err(InvalidWitness)
        );
    }
    #[test]
    fn response_qualified_reconciliation_requires_complete_owner_witness() {
        let r = req(PAIR, MATCH, 0);
        let o = Offer {
            kind: ReadKind::IndependentReconciliation,
            ..offer(PAIR, 4)
        };
        let t = Ticket {
            offer: o,
            requirement: r,
            ..ticket()
        };
        let p = pending(t);
        let mut v = Reply {
            state: FactState::Known {
                value: Answer::Matches,
                proof: Witness::ReconciledExact,
            },
            ..reply(t)
        };
        assert_eq!(review_response(later(), r, p, v), Err(InvalidWitness));
        v.reconciliation_witness = true;
        assert!(review_response(later(), r, p, v).is_ok());
        v.state = FactState::Known {
            value: Answer::Matches,
            proof: Witness::CompleteExact,
        };
        assert_eq!(review_response(later(), r, p, v), Err(InvalidWitness));
    }
}
