# Causal observation intake v2 (inactive research receiver)

Inspect either the existing Game X v1 report or a generic pending-effect v2
envelope through the unchanged command:

```text
reflexcore learning transfer inspect-gamex < envelope.json
```

The schema, not the command name, selects the receiver. V1 retains its exact
diagnostic report. V2 emits `reflexcore.transfer.causal-inspection.v2`. Neither
returns an EpisodeV1, a reward, an action permission, or training admission.

## Wire contract

The authoritative closed JSON types are in [causal.rs](causal.rs). Top-level
`schema` is `reflexcore.transfer.causal-envelope.v2`. Include the exact
`Contract::pending()` from `learning transfer contract`, a versioned `Binding`,
an opaque run ID, a declared ordered manifest and the available attempts.
The manifest is separately accounted: an omitted attempt contributes its
declared missing event count but no observations or outcomes. A received
attempt must match its declared count; a truncated, contradictory or
malformed attempt is rejected, not silently repaired.

An attempt owns an immutable scope of attempt ID, already-dispatched effect
ID and observation generation. All identities are nonzero lowercase 32-hex
opaque values; do not encode profile names, account names, coordinates,
screenshots, private payloads or paths. Revision hashes are 64 lowercase hex.
Every event and observation repeats the scope. Event sequence starts at one,
is contiguous and its receive time is monotonic. Receive time is diagnostic,
**not** a fresh capture guarantee.

For each sequential observation decision:

1. `submitted` binds a decision ID and legal intent to the exact current
   observation ID. No second pending decision.
2. `execution` echoes the decision ID, gives a unique execution ID,
   disposition and actual effective intent (only for executed). Refusal,
   unknown execution or an intervention cannot be promoted to a resolution.
3. For a read, `read_requested` binds a unique request ID to decision and
   execution plus the producer-side capture high-watermark at request issuance (at least the latest accepted sample). All declared read
   channels share one monotonic capture sequence within the generation.
4. `readback` echoes decision, execution and request with a new observation
   ID, same scope, declared verifier identity/version, matching primary or
   alternative channel, and sample sequence strictly newer than that request
   watermark. Equal observation content can be a new capture; a newer
   receive time or a different receipt ID cannot substitute for capture order.
5. For wait/stop use `passive_observed`, with no verifier or sample sequence.
   It cannot manufacture fresh evidence. Typed observation, time, read budget
   and finding consistency reuse DecisionV1 validation.

A terminal confirmed/mismatch claim must reference the actual last fresh
readback observation ID and compatible finding. Mismatch resolves the
pending observation, not successful task completion. A provisional
`final_reported` does not close an effect. An explicit `observation_gap`
ends this attribution chain; start a new scope/generation for any
reacquisition. Cancellation, refusal, missing final and unknown remain
distinct; no later witness may repair a terminated chain. Attempts with no
initial observation can report only diagnostic events/terminal.

Limits: 256 KiB serialized v2 input, 16 declared attempts, 512 declared
events total and at most 128 submitted decisions per attempt. Validation
rejects unknown fields, repeated identities, mismatched links and
out-of-order records. Errors do not echo private field values. Replays are
detected **within** the supplied envelope only. The caller must enforce
transport timeouts and independently frozen inventories if completeness is
important; an imported manifest is itself a claim.

## Integration boundary

The receiver intentionally always reports zero trainable decisions, even
when every claimed causal link is structurally complete. IDs, hashes,
capture sequence and verifier labels do not establish that the producer,
capture or verifier was genuine. A matching postcondition does not prove
that a particular dispatch caused it. Do not feed imported claims into
the legacy fixture fitter by changing the schema/binding labels.

The future adapter should attach trusted session/effect/decision identities
at the producer, preserve actual execution disposition, capture generation
and source sequence, and bind an independently read result to the request.
Qualify each adapter/verifier in its owned environment first. A separate
admission boundary must pin the authorized issuer, scope and reset,
authenticate or independently replay the evidence, and retain an
already-consumed identity ledger across files. The structural reader
does none of those actions.

For Game X, the existing capture/confirmation path already performs frame
generation, capture-age, sequence and repeated-result checks. The current
generic v1 Studio exporter does not carry those IDs. Codex owns producer,
Studio, verifier and integration; this branch supplies only the receiver.
Do not infer a frame or decision identity from receive ordinals. Keep
dispatch reported, observed change, provisional result, settled result,
and successful publication separately attributable.
