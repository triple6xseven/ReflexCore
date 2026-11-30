# Cognitive Router 0.8.5

The public milestones are defined in [ROADMAP.md](ROADMAP.md). Router
checkpoints are A Routing Foundation, B Focused Reasoning, C Deep Reasoning,
D Adaptive Resource Policy and E Cognitive Router Qualification.

## A. Routing Foundation

The router borrows the runtime-owned World State index, reconciled predicate,
owned fixture and existing Goal planner. Its only executable path is read-only
observation. Reflex prefers a satisfied goal or the registered four-step copy
proposal with current evidence. Agreement on two false comparisons cannot
satisfy a goal. Before publishing a recommendation the router checks the
session, generation, accepted sequence and live ownership witness. An earlier
sequence is superseded by an accepted refresh even if the predicate is
unchanged. A runtime restart establishes a different session and generation.

The JSON schema is `reflexcore.cognitive.route.v1`. It contains the diagnostic
outcome, reason, available planning facts, evidence revision, limits, observed
usage and timings. The revision identifies source and verifier compatibility,
monotonic validity and the exact accepted observation. A proposal is
inspection-only. Execution still requires an exact separately authorized
queue request and a separately owned execution fixture. Reports cannot be
imported as authority. Only enum values, public contract IDs, session-local
identities and structural measurements are emitted. The CLI uses test fixtures
and retires them on exit.

### Decisions

- `reflex_satisfied` requires true agreement and an empty Goal plan.
  `reflex_plan` requires a trusted route and current applicability.
- `refresh_observation` identifies expired, missing, unreadable or temporarily
  unavailable evidence. A requested refresh uses the existing observation
  path once, in the same session, entity and generation. The result is
  reconciled and planned again. Persistently missing evidence returns
  `blocked` with its specific reason.
- `blocked` also covers conflict, ambiguous ownership, lost or retired
  generations, supersession, incompatible evidence, missing capabilities,
  unmet preconditions and authorization required. These conditions grant no
  route and receive no reasoning escalation.
- `unsupported` covers an unknown goal or unsupported skill contract.
  `reasoning_required` is a diagnostic decision for a supported goal with
  compatible true evidence and a present artifact when deterministic route
  selection cannot resolve it. The current four-step fixture graph always
  resolves when its preconditions hold. The reasoning branch is qualified
  with a synthetic planner outcome. The fixture-free `reasoning-policy`
  example emits the policy decision without a planning revision.
- `budget_exhausted` indicates that another operation does not fit.
  `cancelled` takes priority over spending budget or escalating.

### Bounds

One process-local budget starts after fixture provisioning. The deadline is
6 s, with at most one initial observation, one optional additional observation,
and two planner assessments. A capture reserves 2,250 ms of remaining
allowance including the existing 650 ms UIA request, the 1,500 ms supervisor
exit allowance and 100 ms provision for local checks. The existing worker
handles its own termination and cancellation. A late acquisition cannot
produce a route, even if local I/O extends past the routing deadline. This is a
bounded diagnostic policy on the owned local fixture and does not promise an
interruptible deadline for every Windows I/O operation. Fixture creation is
timed separately.

Configured and consumed counts are reported separately. Model calls, input
tokens and output tokens all have zero allowance. There is no provider,
model loading or network path in Checkpoint A. Focused and Deep remain
unimplemented.

### Inspect and qualify

```powershell
reflexcore cognitive route matching confirm-expected
reflexcore cognitive route matching derive-copy
reflexcore cognitive route expired derive-copy --refresh
reflexcore cognitive route empty derive-copy --refresh
reflexcore cognitive route conflict derive-copy --refresh
reflexcore cognitive route retired derive-copy --refresh
reflexcore cognitive route capability derive-copy --refresh
reflexcore cognitive route budget
reflexcore cognitive route reasoning-policy
reflexcore cognitive route matching execute-copy
cargo test --locked
cargo build --locked --release
python tasks/Test-CognitiveRouter.py --samples 12
cargo test --locked live_router_ambiguity_refuses_refresh_and_prior_revision -- --ignored
```

The acceptance script uses an unlocked Windows desktop, disposable runtime
roots and the repository's existing Python test environment. The optional
`--baseline` executable runs admission, revocation and compatible Skill Memory
checks across a binary upgrade. The worker sampler checks the observed UIA
envelopes for a read-only assertion and no foreground requirement. The live
ambiguity test provisions a second same-title window and checks the same
revision after retirement and replacement. It tests the live window ownership
boundary in the Rust harness. Full UIA route acquisition runs in the release
CLI. Foreground sampling can miss
transient switches. An endpoint mismatch accompanied by an observed outside
transition counts as inconclusive, is reported separately, and is retried
with a bounded limit in the qualification harness. An owned process-tree
foreground sample fails the check. The runtime's ownership and endpoint
checks stay intact.

## B. Focused Reasoning

The frozen semantic workload passed on the installed
`qwen3-vl:4b-instruct` under the final operation and verdict contract.
Qualification covers the owned fixture and fixed English cases, and
retains earlier failed model comparisons in the measurement history.
The 2B alternative remains unqualified on the previously tested contract.
See [the results](BENCHMARKS.md#085-focused-reasoning).

Focused Reasoning is opt-in on an owned WinForms demonstration fixture.
It interprets a fixed synthetic preference into one of three typed intents.
The predeclared development and held-out cases are listed in
[FOCUSED-CASES.md](FOCUSED-CASES.md). Inspect selects
`fixture.confirm_expected`, copy selects `editor.derive_copy`, and unsupported
returns a refusal with no plan. The model supplies only a single JSON field
named `operation`. There are no commands, paths, skill override slots, dependency
trees, grants, or verification fields. Rust maps the enum to the existing Goal
planner, which builds the actual inspection or registered copy proposal.

A structured goal sent to `cognitive route` still uses the zero-inference
Reflex path. Focused enters `reasoning_required` only when a supported semantic
case is explicitly requested and current compatible evidence can already
support both choices. Missing capabilities, conflict, an untrusted adapter,
or lost or ambiguous ownership stop the assessment before contacting the
provider. A native scope check refuses explicit unsupported verbs in the fixed
English case sentences before creating a fixture or contacting Ollama. The
report uses `unsupported_requested_effect` and records zero provider
requests. The check matches whole words case-insensitively and errs on the
side of refusal even when those words appear in a negative clause. It applies
only to the synthetic case surface. Indirect unsupported requests can
still exercise the model's refusal path. Qualification tracks those results
separately from native refusals.

The compact request includes the static case sentence, current
expected predicate, artifact presence, public skill IDs and versions, and the
owned session, generation, accepted sequence and monotonic validity. Private
document values, file paths, titles, desktop captures and engineering memory
are never included.

```powershell
reflexcore cognitive focused example-copy --model qwen3-vl:4b-instruct --refresh
reflexcore cognitive focused example-inspect --model qwen3-vl:4b-instruct
reflexcore cognitive focused example-copy --model qwen3-vl:4b-instruct --profile conflict
cargo test --locked
cargo test --locked live_focused_refuses_replaced_evidence_without_a_second_call -- --ignored
python tasks/Test-FocusedReasoning.py --model qwen3-vl:4b-instruct
```

### Local provider and budget

The Windows adapter uses the existing Ollama HTTP contract and the Windows
PowerShell/.NET HTTP stack used by the model tools. One contained short-lived
client uses fixed IPv4 loopback port 11434. It disables proxies, redirects and
cookies. It finds the explicitly named local GGUF model in `/api/tags` before
submitting a generation. Tagged remote models, reported missing completion
capability, and missing or ambiguous local matches are refused. The adapter
does not pull models, set a residency lease, change saved preferences or use
a cloud fallback. The selected model follows Ollama's existing server residency
settings. The digest is the local catalogue identity before request. The
completion must report the selected model name.

One monotonic 50 s budget covers fixture provisioning, the initial
observation, one generation and any validation. The client has at most 45 s
for local catalogue lookup, connection and response, with the remaining
observation allowance reserved if a refresh was requested. Request JSON is
capped at 4096 bytes, instructions and prompt together at 1400 bytes, catalogue response at 32768 bytes,
generation response at 8192 bytes and semantic proposal at 256 bytes. The
request sets context to 1024, output to 32 tokens, temperature to zero, seed
to 42 and thinking off. A JSON schema restricts the response and Rust rejects
unknown, malformed, missing or duplicate proposal fields. Provider-reported
counts must be present, nonzero and no greater than 896 prompt tokens and
32 output tokens. The input byte limit applies before the request. Tokenization
is checked against provider reports afterward, which may reflect provider
cache behavior. The report distinguishes the reserved call from a recorded
POST attempt and reports unknown delivery if its transport is terminated.
No retries are issued. Cancellation and expiry drop the client and the pending
result. This does not establish when server-side inference stops.

### Evidence after inference

The model's response can express a semantic preference only. It carries no
revision and contains no plan. Rust rechecks the original session, generation,
sequence, compatible source and verifier, ownership and predicate before
using that preference. With valid evidence, it creates a fresh assessment
on the same revision. With expired evidence and explicit `--refresh`, it can
capture one more observation in the same owned fixture. It checks the new
accepted sequence, fresh applicability, identical predicate and available
capabilities, then builds a new native proposal from the bounded intent.
The report records the original inference revision and the reconstructed
planning revision separately. A replacement, supersession, changed facts,
missing capability or refusal never inherits the earlier proposal. Without
a requested refresh, expired evidence is refused.

The report schema is `reflexcore.cognitive.focused.v1` and its authority
is `inspection_only`. Execution and verification remain behind the existing
separate queue authorization and owned execution fixture. The test suite uses
a controlled loopback mock for transport failure, timeouts, cancellation,
redirect refusal and malformed or excessive outputs. A live Windows lifecycle
test checks replacement using a synthetic model intent. The optional live
Ollama run evaluates actual completions with no model requirement for ordinary
CI. [Measurements](BENCHMARKS.md#085-focused-reasoning).

## C. Deep Reasoning

Deep proposes the relationship between two existing read-only Goal previews.
One compound request inspects the owned original before conditionally proposing
a separate copy. The other proposes a separate copy before reporting the
original's match verdict. The model interprets bounded fixture wording to
choose both subgoals, their order and whether the copy is conditional. The
model receives no expected graph or case identifier. A separately declared
operator contract supplies the required effects and constraint for native
validation. The fully specified structured version builds the same graph
without a model. Single typed Goals use Reflex and single semantic intents
use Focused.

The [frozen case document](DEEP-CASES.md) also defines unsupported mixed
operations, explicit negation, an unresolved ordering and a future-copy read.
The vocabulary filter permits only bounded English fixture input. It rejects
unrecognized tokens, explicit unsupported effects and a restricted set of
future-copy references. This is a conservative demonstration boundary.
Execution authority still requires a different fixture and the existing
authorization contract.

```powershell
reflexcore cognitive deep structured match-first
reflexcore cognitive deep structured copy-first
reflexcore cognitive deep structured match-first --conflict
reflexcore cognitive deep match-first --model qwen3-vl:4b-instruct --intent "Check whether the original matches. If it does, propose a separate copy." --refresh
cargo test --locked deep_
python tasks/Test-DeepReasoning.py
```

### Graph and evidence

The wire model proposes exactly two nodes and at most two dependency levels,
the smallest graph that shows composition and prerequisite ordering. Each
node declares an ID, version 1 Goal alias, predecessor and condition. An
empty array represents refusal. Validation compares the entire normalized
graph against the fixed operator contract. This rejects cycles, dangling
or duplicate IDs, omissions, unsupported Goals, unknown fields, versions,
and changes of order or condition. Skill, capability, argument binding and
verifier details are supplied by Rust using the qualified Goal planner and
registry. The copy retains all four native skill edges and terminal verifier.
Its destination is a distinct hypothetical execution fixture. The original's
readback establishes an observed predicate only. A proposed copy has a
predicted effect, with zero produced artifacts or verifier results.

The existing Focused revalidation logic checks the original evidence
after the model returns. When a refresh is explicitly permitted, it
collects one new frame in the same scope and rebuilds and validates both
plans against that frame. Both plans must still match the original trusted
session, generation, compatibility, verifier, predicate and capabilities.
They must agree on the exact accepted sequence and still be current when
the entire diagnostic response is built. There is no evidence import or
approval field, and historical reports cannot enter the execution path.
Output schema is `reflexcore.cognitive.deep.v1`.

### Resource admission and shared limits

Windows `GetPerformanceInfo` samples available physical memory and system
commit. The guard requires 1.5 GiB available physical RAM and 2 GiB between
the commit limit and currently committed bytes, both before fixture startup
and immediately before calling the provider transport. These are different
counters. Available RAM includes reclaimable pages and does not equal empty
physical pages. Provider VRAM residency and board-level free VRAM are separate
diagnostics with different boundaries.

Deep initially restricts inference to the explicitly selected, previously
qualified 4B digest. The bounded loopback client checks local catalogue
identity and requires exactly one already resident model, the same digest
with measured positive VRAM residency, an existing 1024–2048-token context,
and a lease longer than the remaining client allowance. No cold model
admission, automatic load, unload or provider switching is requested. Checks
are snapshots. An external client's concurrent eviction cannot be locked
out through the provider API. The guard defers when the required measurements
or residency evidence are unavailable. It was chosen because previous
cold trials briefly had approximately 3.3 MB available, and the last
qualified Focused series reached 276 MB available under warm inference.

The one 50 s monotonic budget starts before fixture provisioning. The
client requests the same 1024 context and bounds serialized input to
4096 bytes, with 896 reported input tokens, 96 output tokens, an 8192-byte
provider body and a 768-byte graph. The larger output cap accommodates two
five-field nodes. The graph must still satisfy the strict two-node
contract. The client allowance is at most 45 s and leaves 500 ms for
validation plus the existing acquisition allowance if one refresh is
permitted. Three planning iterations cover readiness and one attempt per
node. No model retry is issued. Configured limits are separate from reported
usage. Cancellation can drop the client but says nothing about the
moment server-side inference stops.

### Qualification boundary

The [benchmark record](BENCHMARKS.md#085-deep-reasoning) distinguishes
native structured results and controlled mock coverage from genuine model
results. Resource or residency deferral preserves the unresolved semantic
gate. Adaptive model choice, general language parsing and dispatch are
outside this checkpoint.

## Next checkpoint D. Adaptive Resource Policy after C qualifies

Characterize cold admission and warm reuse separately. Define admission
inputs for available RAM, commit headroom, provider residency and known
device capacity. Use explicit latency and token budget contracts. Compare
model quality and cost on the same frozen workloads before selecting an
adaptive policy. Preserve the inference-free Reflex path and avoid
automatically evicting another client's resident model.
