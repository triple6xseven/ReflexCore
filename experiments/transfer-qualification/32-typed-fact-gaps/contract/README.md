# Typed fact gap selection (review only)

No new runtime. Standalone safe no-std Rust boundary: a bounded borrowed
owner panel of relevant requirements, facts, exact read-only capability
offers and previous attempts → **zero or one read-only question for review**.
No model weights, actuator, solver, permissions, allocation, I/O, retry,
budget reservation, state persistence or success verification. Nothing is
installed or integrated into the product.

## Why ask a question rather than estimate generic certainty?

Pinned main `876a17c52a0aea6b606e592926479a16480b7e88` already has typed
owner state: `src/world.rs:32-84` (`Reason`, `Fact<T>` and freshness),
`src/world.rs:155-160` (owned process/window/artifact, observed value and
independent disk), and `src/world/tracking/reconcile.rs:99-143`
(verifier, exact capture binding, ownership and concrete missing reasons).
The same single verdict `UiUnavailable` can hide a missing disk fact.
Do not collapse these into one generic confidence score. Read the actual
owner facts. The reconciliation additionally compares capture ownership,
chronology and its bounded time window (`reconcile.rs:145+`). Acquiring
one fresh disk observation after a previous capture cannot fill a slot
of an old frame. A selected question **never verifies a combined effect**.
Even two separately fresh known values do not prove an owner-defined
coherent bundle. The explicit `Predicate::Coherence` case needs that
owner's `Witness::ReconciledExact`, not either value alone; no inference
or splicing takes place in this library.

Main's `src/world/tracking/reconcile/planning/fields.rs:1-3,14-30`
similarly already restricts visible field proposals to an owner-reviewed
set and bounded typed objectives. The new selector can be considered a
consumer of such typed catalog/state, not a second reader or command
generator. Unknown/partial observations cannot manufacture absent fields
or zero counters. A visual label is not qualified merely by naming it.

## Owner keeps control

* Supply one exact run/session/generation/goal/clock/cutoff and owner
  decision ordinal. Pass only IDs and reviewed typed data, never raw
  provider content. Every projected fact and offer is bound to this
  decision, with original capture/availability ticks preserved. The
  owner must establish every identity, witness, chronology and permission;
  this Rust library is not an authenticity verifier.
* Requirements describe relevant exact question keys (object, read
  scope, typed predicate). For a condition that must actually hold, use
  `Need::Mandatory(Condition::Present/Match/CountAtLeast/CountAtMost)`;
  `AnyAnswer` merely requires information either way. A fresh known
  false condition blocks further advice; do not retry hoping for a
  positive reading. A missing, stale, conflicting or inadequately
  witnessed fact is unresolved. A direct exact witness can establish
  presence or a value comparison; absence/zero count need complete
  exact scope, not a partial read. Missing or unmatched must not be
  mapped to a witnessed negative. Conflict and coherent-relation reads
  require a dedicated owner-declared reconciliation capability.
* Selection orders by mandatory first, owner priority rank next, declared
  upper units, upper ticks, then exact key/capability/source. Optional
  questions cannot hide a mandatory gap. If one mandatory question
  cannot be read but another can, the latter may be proposed; that
  is not clearance. Unrelated known facts never satisfy a required key.
  An offer must match exact key and decision, be read-only and independently
  permitted, use the same owner's accounting, have positive certified
  maximum units and ticks within the remaining budgets, and at least one
  remaining inquiry. Units/ticks include the **whole** offered inquiry;
  a reconciled bundle's full cost must be bound, not one cheap constituent.
* Only the current owner may issue a request. Recheck Stop/scope, policy,
  actual permission, freshness and quota at issue; reserve the complete
  bounded cost. Record exactly one ticket in the existing owner's ledger
  before dispatch. The selector receives a complete ledger; missing history
  cannot be reconstructed or authenticated by this pure function. It never
  suggests a repeat of an already attempted question within the same
  owner scope, even after an unavailable response and cutoff advance.
  A genuinely new, explicitly owned pass may retry; this is not automatic
  permission. Outstanding work blocks another request, and Cancelled
  latches Stop (ordinary failed/unavailable read uses Unavailable).
* Review response only through the actual owner-bound source and exact
  pending ticket (including immutable requirement, capability, key,
  accounting and issue tick). Recheck Stop and current scope/freshness;
  check availability and charged cost bounds. Incomplete/unknown/conflict
  replies never produce a resolved fact. A coherent bundle response
  needs the independent reconciliation witness. The owner must charge
  actual cost, including failed/overrun reads, and consume the ticket
  atomically on its own lifecycle. A repeated receipt is refused once
  marked consumed; the pure library cannot enforce external state changes.
  The accepted typed fact may be projected into a new owner decision;
  it is not a verified terminal result or permission to write.
* `NoRelevantGap` only says that *the supplied requirements* are answered
  and their known conditions hold. It says nothing about hidden facts,
  unlisted constraints, or task success. The normal controller retains
  its existing verification authority. Game X has no newly authorized
  reads or execution through this prototype.

All panel slices are bounded to 64 records each (no unbounded parsing or
allocation; simple deterministic bounded scans). Partial evidence never gets
imputed as a negative. Owner authorization is a precondition, not an output.
Study 31's calibrated utility may later evaluate *optional* exact questions,
but must not override these typed mandatory, provenance or budget gates.

## Reproduce

```sh
rustc --edition=2021 --test -Dwarnings facts.rs -o /tmp/fact-tests
/tmp/fact-tests --test-threads=1
rustc --edition=2021 --crate-name facts --crate-type rlib -Dwarnings -O facts.rs -o /tmp/libfacts.rlib
rustc --edition=2021 -Dwarnings -O matrix.rs --extern facts=/tmp/libfacts.rlib -o /tmp/fact-matrix
/tmp/fact-matrix
rustc --edition=2021 --crate-name facts --crate-type lib --emit=obj --target x86_64-pc-windows-gnu \
  -Dwarnings -O facts.rs -o /tmp/fact-win.o
```

13 focused tests; external truth-table/clock matrix covers 480 combinations
(33 accepted exact fresh proofs), plus 7,776 ranking/budget/order combinations.
Windows PE-x64 object built, no native Windows execution. Host optimized object
has no allocator dependency. This tests contract semantics, not game/desktop
autonomy or a learned policy.
