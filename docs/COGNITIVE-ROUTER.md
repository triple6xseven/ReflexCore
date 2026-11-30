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

## Next checkpoint B. Focused Reasoning

Introduce one bounded local-provider call only for a current
`reasoning_required` decision. Accept a compact typed bundle of reconciled
predicates with their session, generation and validity, a supported goal, and
only compatible versioned skill references and typed argument slots. Give the
provider an explicit maximum deadline, call count, input/output token caps
and cancellation propagated from the shared request budget. Fail closed on
timeout, malformed output, overflow, cancellation and stale evidence.
Checkpoint B must return a typed proposal with bounded length and a closed
action vocabulary. Validate schema, known skills, versions, preconditions,
capabilities and exact evidence applicability before showing it. Keep provider
selection and authorization separate. Verify deterministic bypass, offline
failure handling, privacy and no execution authority. Deep and automatic
dispatch remain outside Checkpoint B.
