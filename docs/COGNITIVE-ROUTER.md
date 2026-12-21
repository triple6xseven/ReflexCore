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

### Reviewed visual fields

[Oracle](PROJECT-ORACLE.md#find-a-field) uses a separate read-only [Focused request](../src/world/tracking/reconcile/planning/fields.rs). Studio writes one UTF-8 line of at most 4,096 bytes to `cognitive focused --reviewed-fields` and keeps the pipe open. The reply uses `reflexcore.cognitive.reviewed-fields.v1` and the SHA-256 of that exact line without the line feed. A unique request ID, session, generation, sequence, capture clock, model, goal and reviewed labels are bound together. The association digest prevents accidental cross-request attribution. It cannot prove the authenticity of arbitrary caller-supplied pixels.

Only the selected objective and one to six field names with their units reach the model. The runtime sorts candidate names before asking so reordering the same labels leaves the model input unchanged. The local schema offers those exact names and a four-word refusal that cannot match a valid one-to-three-word label. The native reader checks the response and resolves the chosen label back to the original visual order. A refusal has no field. The Studio wire contract is unchanged.

The request asks for a 1,024-token context. The validator accepts at most 896 reported input and 32 output tokens, with one generation of at most 45 seconds within a 50-second operation. Model identity, completion and token counts are checked before accepting a choice. Only Studio can associate that choice with a still-visible number. A well-formed response can still choose the wrong field.

### Owned fixture qualification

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

### Asynchronous controller verification

```powershell
$env:REFLEXCORE_FOCUSED_TRANSPORT = 'native'
reflexcore cognitive focused example-inspect --model qwen3-vl:2b-instruct --refresh --async-controller
```

This opt-in path runs one admitted provider request on a worker while the
owned fixture controller continues to verify the current window generation,
observation sequence and saved artifact. Its loop targets a 25 ms pause between
checks. Readback uses the registered `artifact.verify_saved_text@1` skill
through the WinForms adapter. A replacement or mismatched readback cancels the
client and discards the reply. Existing provider-terminal accounting applies
if the server cannot confirm completion.

The closed intent still passes through the current evidence and Goal planner.
With `--refresh`, that planner may reacquire the same owned evidence once if
the observation expired during inference. The optional report records verified
reads while the worker was pending, cumulative verification time, maximum check time and maximum interval
between check starts. This path reads the owned fixture and returns a report
under inspection authority. The installed 2B model completed this one case
after a separately confirmed preload. Broader model qualification still uses
the held-out cases described above. See [the measured pass](BENCHMARKS.md#asynchronous-focused-controller-pilot).

### Owned copy execution pilot

~~~powershell
reflexcore cognitive focused example-copy --deterministic-copy
~~~

Both the explicit deterministic command and the earlier
`--model <id> --execute-owned-copy` spelling now select the same typed
copy goal. The explicitly authorized case already determines the desired
effect. The latter spelling retains the requested model name for diagnosis
and reports zero model calls. Semantic Focused commands without the effect
flag retain their existing read-only proposal and provider accounting.

One fresh observation and the existing Goal route must agree with the
original session, generation, verifier and facts. World State also binds the
source to the NTFS file identity witnessed at exclusive creation. Equal bytes
at the same path cannot restore authority after replacement. The registered
composition pins the same identity, stages a fixed text copy, and checks
current evidence and the working root's Stop signal before exclusive
publication. It reopens stage and output independently and verifies the
source again. The report retains the publication count if verification
subsequently fails. A hard exit before stdout can interrupt receipt delivery,
so the absence of a terminal report cannot prove no file was published.
The direct fixture has a working-directory-scoped Stop signal. Studio
approval remains the entry point for user files.

A verified run records a fixture nonce. The exact result is under
`%TEMP%/ReflexCore-save-<fixture_run>/focused-copy.txt` for direct comparison.
Cleanup removes the original only by its witnessed handle and preserves a
foreign replacement. The run leaves the disposable output for independent checks.
See the historical model-selected experiment and the typed comparison in
[Benchmarks](BENCHMARKS.md#focused-owned-copy-and-independent-effect).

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

### Windows CI transport reliability

On December 3, 2026, the Windows push job at
[`ad8b2cc`, run 47182069194, attempt 1](https://github.com/triple6xseven/ReflexCore/actions/runs/47182069194/attempts/1)
failed three controlled loopback tests. The valid-response and redirect/remote
catalogue tests returned `Timeout` before their assertions could inspect the
child result. The cancellation test received `Timeout` where it expected
`Cancelled` in its first, eight-second case. That failure occurred before the
deliberately stalled three-second timeout case. The step reported 200 passed,
three failed and 10 ignored in 17.50 s. The same SHA's
[push retry](https://github.com/triple6xseven/ReflexCore/actions/runs/47182069194/attempts/2)
and [PR run](https://github.com/triple6xseven/ReflexCore/actions/runs/47182080372)
passed the Rust step with 203 passed and 10 ignored in 8.36 s and 8.38 s,
respectively. Both later encountered a separate Handoff fixture compile error.
The [merged main run](https://github.com/triple6xseven/ReflexCore/actions/runs/47186275309)
passed the Rust step in 8.20 s and completed the workflow.

The three tests call the [legacy backend fixture](../src/world/tracking/reconcile/planning/focused.rs)
and serve synthetic replies on loopback. The Rust and
[PowerShell transport](../src/world/tracking/reconcile/planning/focused_transport.ps1)
blobs are identical between the failed SHA and merged main `5ef7b84`. The
fixture deadline includes lease setup, Windows PowerShell startup, loopback
HTTP work, child exit and output collection. The failure records no timestamps
for those individual phases. It cannot identify a slow startup, a slow
catalogue or generation exchange, or delayed child teardown as the cause.
No live model or inference performance was measured by these fixtures.

The [Windows tests](../src/world/tracking/reconcile/planning/focused.rs) and their [loopback fixture](../src/world/tracking/reconcile/planning/focused_fixture.rs) now record elapsed microseconds at launch, process creation, full receipt of each request, cancellation or deadline, exit and output readback. A deliberate startup delay must expire before any connection. The stalled generation and cancellation cases must both reach the mock and close the client socket. The mock bounds connection acceptance, reads, writes and completion.

Run `cargo test --locked --release --bin reflexcore focused::tests:: -- --test-threads=1 --nocapture` on Windows, then use six test threads. The values below come from one local run per setting. Times are in milliseconds from launch. Wait time for the test-only Windows PowerShell slot is separate and precedes the request deadline.

| Test threads | Passed | Delayed start deadline | Stalled POST / deadline | Cancelled POST / cancellation | Longest slot wait |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1 | 11 | 303.751 | 959.326 / 3014.417 | 966.869 / 973.837 | 0 |
| 6 | 11 | 303.176 | 907.49 / 3003.322 | 994.93 / 1001.422 | 14953.452 |

Both runs use local synthetic responses. The measurements distinguish the failure stages in [RC-AUD-035](audit/FINDINGS.json). They cannot explain the earlier hosted failure retrospectively. The slot applies only to tests that launch Windows PowerShell. Production retains the 50 s router limit, 45 s provider limit and no retries.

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

### Independent work during read-only inference

Focused inspection holds the shared Flow lock while launching and binding the
unique discovery window. It releases that lock before capturing or requesting
inference. The owned process and window identity, generation and freshness are
still checked when using the result. A second flow requesting the same discovery
fixture is refused. Unrelated deterministic flows can use their own fixtures.
The effect-authorized Focused command holds the lock for its whole operation.
Provider reservations, queue cancellation and foreground-input rules are unchanged.

## C. Deep Reasoning preview

This draft builds a diagnostic plan for an owned fixture. It can check the original and conditionally propose a separate copy, or propose the copy before checking the original. The copy has no observed effects. No action runner consumes the graph.

```text
reflexcore cognitive deep structured match-first
reflexcore cognitive deep structured copy-first
python tasks/Test-DeepReasoning.py --offline
```

The operator supplies the required order and condition independently. Rust accepts exactly two typed versioned nodes, checks each dependency and rebuilds both plans against the same current observation. An explicit refresh can renew that observation once. An expired or replaced owner invalidates the plan. A queued job cannot start this preview.

A model request uses the existing managed local provider, one reservation and no retry. It requires the pinned 4B model already resident with a matching digest, a positive VRAM reading, a 1024–2048 token context and a lease covering the remaining request. Available physical memory must be at least 1.5 GiB and commit headroom at least 2 GiB. One 50 second budget includes observation and planning. Generation gets at most 45 seconds with 500 ms reserved for validation. A graph may contain at most 768 bytes and 96 output tokens.

The offline check covers native planning only. The full [frozen evaluation](DEEP-CASES.md) must run twice with confirmed model responses for all eight supported trials. A deferred request remains unresolved. See the [earlier measurements](BENCHMARKS.md#deep-reasoning-preview).
