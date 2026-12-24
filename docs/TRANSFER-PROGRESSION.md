# ReflexCore skill transfer: P1 progression

**Status: measured synthetic-only progression; no candidate promoted.** The source
reference is P0 at `fbf0894e501446ef4a9635080a7ce56482caf190`. P1 tests whether a reusable decision method improves as it sees independently
verified experience over successive training waves and independently adapts
to new domains while retaining the original skill. It does not learn from a
user's game, control an application, install a runtime
policy or demonstrate gameplay in a different game. A negative result is a
valid experiment result.

## Architecture and evidence

Reuse the existing [P0 transfer lab](TRANSFER-LAB.md), its
[decision contract](../src/transfer_lab/contract.rs),
[bounded dense model](../src/transfer_lab/model.rs), and pure
[retain/replace operation](../src/replanning.rs). P0 established a synthetic
experiment over two workloads; it did not establish generalization to real
environments. The transferable part is a predictor of the consequences of
already legal alternatives, not an action sequence or an agent's authority.

- An environment provides a bounded candidate set, legal prerequisites and
  eight normalized **pre-action** features: remaining work, recent progress,
  stall, freshness, effort, resource demand, readiness and uncertainty. Stable
  local candidate IDs, independently declared scales and a deterministic tie
  rule prevent candidate identity or units from drifting during comparison.
- A policy selects one legal candidate. An independent environment verifier
  observes the actual settled transition, yielding normalized progress, elapsed
  time, resource use and a binary stopped indicator. Preserve the P0 metric
  order and direction. In P0, a verified stopped indicator means unfinished
  work at settlement; an interrupted or unknown effect is not a stopped label.
- Admit a training pair only for the chosen legal candidate on a designated
  training panel with a verified effect. Refuse non-finite/out-of-range
  features, invalid outcomes, duplicate or foreign identities, and changed
  selection or observation bindings. Unknown and interrupted attempts remain
  counted; neither receives a fabricated target. Never label unselected
  alternatives with the selected outcome or the model's forecasts.

The [World State](WORLD-STATE.md) and [Cognitive Router](COGNITIVE-ROUTER.md)
remain the owners of identity, freshness, preconditions, budgets and Stop.
The [Skill Registry/SDK](SKILL-SDK.md) remains the sole callable-skill
authority. The experiment neither registers a new executable skill nor
changes any of these boundaries. The existing
[experience store](../src/skill_registry/experience.rs) preserves binding,
implementation, verifier and environment identity and separates execution from
observed effect. Its existing rows are not P1 per-decision feature/label pairs.
Do not migrate them or read the live database for this experiment.

## Three synthetic domains and three training waves

All three environments are in-memory, independently simulated tasks. Neither
their names nor a resemblance to an actual game imply an application adapter.

| Role | Domain and task | Independent consequence |
|---|---|---|
| Source | **ResourceBoard**: abstract planning/logistics with limited time, stock and setup effort. | Completed work units, elapsed simulation ticks, consumed budget and unfinished work at settlement. |
| Target A | **QueueLab**: synthetic staged work under bounded processing resources and completion prerequisites. | Settled queue progress and measured expenditure, including incomplete work. This is not the installed Studio queue. |
| Target B | **AgentWorkflow**: synthetic multi-step goal work with dependencies, readiness and verification costs. | Independently verified goal progress and actual resource/time use; a proposed plan or a returned command is not completion. No external model or other agent is invoked. |

ResourceBoard supplies the source-training experiences and one immutable frozen
source model. QueueLab and AgentWorkflow adapt **independently** from that
source, not from each other's learned model. Each domain has three successive
training waves of 64 cases, a 128-case validation panel and a separate
128-case final panel. These are fixed allocation sizes, not counts of
successful outcomes. Fit for 24 epochs per wave. Source fits successive verified batches; each target
wave refits from the immutable initial checkpoint using the cumulative target
corpus, not rejected challenger weights. Keep the target experience and ordering
identical for matched arms. A target's initial promotion incumbent is its
deterministic heuristic; retain the exact previously accepted incumbent at
each wave. A rejected challenger may not replace it.

The new task semantics, units and feature normalization belong to each
fixture. The P0 synthetic work counts, ticks and capacities are not real game
or desktop measurements. Changing a domain's budget or normalization after
seeing its validation or final outcomes would create a different experiment.

## Frozen panels, replay and baselines

Before running the experiment, freeze the scenario/layout family split,
case IDs, feature and outcome contracts, seed schedule, training budget,
validation thresholds and candidate-selection rule. Each domain has disjoint
training, validation and final held-out panels. Split by whole case family
rather than by individual derived records; verify identity and feature-matrix
disjointness as in [P0 qualification](../src/transfer_lab/qualification.rs).
Validation and final observations never enter fitting or replay. Previously
published P0 holdouts are not the P1 final panel.

Use bounded, deterministic **source replay** during target adaptation: one
verified ResourceBoard source-training pair per verified target-training
pair (1:1), with fixed selection and order. Report actual replay counts and
fit steps. Freeze the source corpus identity before adaptation. No replay of
actions, fresh source requests, validation cases, final cases or historical
private experiences.
The source corpus and frozen source model remain unchanged. Retention is
evaluated on independent ResourceBoard panels, not the revisited source
training rows.

For a meaningful comparison, use the same domain panels, initial conditions,
legal-set generation and independent outcome logic for each arm. Include:

- deterministic heuristic and untrained baseline;
- immutable frozen ResourceBoard source model (no target fitting);
- target training from scratch on the same target experience;
- source-initialized, target-only adaptation without replay;
- source-initialized adaptation with 1:1 verified source replay;
- compute-matched source-initialized target-repeat control, matching the
  additional replay presentations with repeated target-training pairs.

Record fixed seed, individual sample counts, epochs/updates and total exposure
for every arm. Equal target adaptation exposure is not automatically equal
total compute: inherited source weights and replay incur extra training.
The target-repeat control matches the additional source replay presentations,
so compare it separately from the equal-target-exposure arms. Initial source
training still differs from scratch; disclose this and measured fitting cost
rather than equate nominal presentations with wall-clock compute.

Use the predeclared P0-style utility
`progress - (time + resource)/4 - stopped` for comparable normalized metrics,
along with its four separate components. Evaluate each selected action
independently rather than compare model prediction, fitting loss or selection
animation as an effect. Report paired differences only on pairs with two
verified outcomes; include wins/losses/ties and the number of unavailable
pairs in the fixed denominator. For each panel and arm also report attempted,
verified, unknown, interrupted and rejected/invalid evidence counts. Neither
omit failures nor turn an unknown into zero progress.

## Validation-only promotion and independent final evaluation

Candidate promotion is an in-memory **research** selection, not runtime
activation. At every target wave, compare the challenger against that target's
current incumbent on its validation panel and compare the challenger against
the immutable frozen ResourceBoard source model on the source validation
panel. Use the same previously frozen cases and paired verified outcome
accounting. The fixed gate requires at least 64 paired verified outcomes
for the required comparisons, mean paired target lift at least +0.02 with
bootstrap lower bound strictly greater than zero, source retention bootstrap
lower bound at least -0.02, and zero newly stopped or increased stopped
outcomes on **both** target and source validation panels. A newly stopped
case means the challenger stops but its paired comparator does not; a
recovered stop cannot offset one. Use the fixed 4,096-replicate descriptive
95% paired bootstrap (seed 202612231), resampling complete paired deltas.
These thresholds are research selection criteria, not observed results or
statistical evidence about real environments.

Promotion requires eligible, independently verified validation evidence
satisfying every declared gate. Asymmetric missing pair evidence is refused;
symmetric unavailable pairs remain in the denominator but not the utility
sample, and insufficient paired evidence fails the gate. Zero illegal
selections and no forbidden training/replay rows are integrity
requirements. If the gate fails, retain the previous incumbent and report the
reason. Keep working challenger state distinct from the selected checkpoint. Rejected
weights cannot train the next wave. The target heuristic is a separate incumbent,
not a replacement for the frozen source policy.
No requirement that a candidate must win.

Freeze the final promoted model(s), baseline models, promotion history and
artifact hashes before opening the separately held-out final panels. Evaluate
once on each domain, including the original ResourceBoard, with the same
verified-effect accounting. The final panel is not consulted to select a
candidate or tune thresholds, replay or features. A failed or inconclusive
final comparison remains failed or inconclusive; it cannot be repaired by
selecting a different model after seeing the panel. A new experiment needs a
new freeze and new held-out families. This follows the separation in the
existing [neural evaluation](NEURAL-EVALUATION.md) design but uses no existing
campaign budget, ledger or model admission.

### Measured first frozen study (portable Rust; native Windows pending)

Run `reflexcore learning transfer-progress` with no other arguments. P1 uses
the same 160-parameter bounded dense predictor. It serializes a versioned
numeric envelope in memory (2,795 bytes in this run; 640 bytes are raw
weights), binds the source training-receipt digest, exact fixed feature and
outcome contract, and weight/envelope SHA-256. Each independent recipient
decodes the envelope and verifies the exact source checkpoint. Unknown
fields, a mismatching receipt/schema, corrupted bytes, invalid numeric
weights or excess length are rejected. The envelope contains no actions,
permission, live adapter or runtime slot. No import is exposed to the live
runtime, and neither weights nor training data are persisted.

There were 1,344 distinct cases (576 training, 384 validation, 384 final).
The source received three disjoint batches of verified examples; both target
tracks retained their separate heuristic incumbent after every gate. On the
validation panels, mean utility difference of the source-replay challenger
against the incumbent was:

| Target | Wave 1 | Wave 2 | Wave 3 | Selected checkpoint |
|---|---:|---:|---:|---|
| QueueLab | +0.00615 | -0.04387 | +0.00661 | Heuristic (0/3 accepted) |
| AgentWorkflow | +0.01075 | -0.01052 | +0.00387 | Heuristic (0/3 accepted) |

All comparisons had new stopped cases on target validation; the minimum
improvement and paired lower-bound gates also refused each challenger.
A favorable final study cannot override those refusals. The independent
final results below report verified-only utility, with final unavailable
counts retained separately (QueueLab 116/128, AgentWorkflow 117/128):

| Arm | QueueLab mean | AgentWorkflow mean |
|---|---:|---:|
| Heuristic / validation-selected | 0.41039 | 0.42653 |
| Untrained | -0.06268 | 0.17475 |
| Frozen source | 0.40686 | 0.41061 |
| Target scratch | 0.45124 | 0.42754 |
| Source adapted target-only | 0.48620 | 0.43124 |
| Source compute-matched target repeat | 0.46164 | 0.43061 |
| Source replay | 0.47347 | 0.42896 |

Source-replay paired target delta vs heuristic was +0.06309 on QueueLab
and +0.00244 on AgentWorkflow. On the independent source panel, replay
retention delta vs the immutable source model was +0.01474 (QueueLab)
and -0.01946 (AgentWorkflow). These are descriptive synthetic measurements;
the withheld outcomes and stop distribution matter. The numerical source
envelope worked across both recipient contexts, but the study did **not**
qualify any incremental skill-quality promotion. Neither a real game nor
another live agent is proven. Do not select source-adapted or replay based
on the final values, reuse this panel for tuning, or weaken the gate. Try
the next design only against a fresh frozen family and independently
qualified evidence.

Report records exact panel digests, case counts, sample receipts, replay
counts, per-fit exposures/steps, accepted/current identities, paired
coverage, wins/losses/ties and all-case uncertainty bounds. Time and memory
performance are not asserted by this model study. The portable Rust 1.100.1
exact-module harness passed 55/55 tests, and the CLI-contract witness passed
repeatability and no-persistence checks in that harness. P0 output is
byte-identical to the original branch. Full native Windows CLI qualification
remains pending.

Tests must independently check deterministic case construction, disjoint
panels, exact measured-effect labels, replay bounds, absence of holdout
training, reproducible artifact identities, fixed paired denominators and
validation-only promotion (including deliberate failed/unknown controls).
Passing integrity checks is not evidence that quality improved. The report
must keep unfavorable or inconclusive measurements. No installed or real-game
claim follows from synthetic qualification.

## Eventual real evidence and other agents

The existing [Oracle and Game X evidence boundary](TRANSFER-ORACLE-BOUNDARY.md)
explains why public GX1 updates, practice attempt/final summaries and
whole-match historic scores cannot currently label individual decisions.
Read-only Oracle observation is separate from the
[private practice owner](../ui/PracticeOwner.cs) and independent outcome
verifier. A future adapter may collect a per-decision sample only in an
explicitly authorized owned attempt through these existing boundaries. It
must bind the fresh pre-decision observation, legal alternatives and selected
ID to the same run/session/generation/sequence, fixed unit and budget contract,
and a separate settled effect witness. An expired/replaced observation,
missing seal or unverifiable effect stays unknown. No historical backfill.

Transfer only a versioned normalized outcome predictor and qualified typed
evidence contract to another owned environment or specialized agent after
independent validation. Each adapter retains its own rule checks, permissions,
Stop and verifier, and an incompatible or unknown contract is blocked.
Do not share or replay clicks, coordinates, screenshots, permissions, raw
private logs, account data or application control; a transferred model cannot
grant itself an action. This P1 does not perform that real-adapter
work, train an external agent/model, persist weights or activate a policy.

## P2 follow-up

See [selective adaptation](TRANSFER-SELECTIVE.md) for a separate experiment
that calibrates when to abstain on fresh paired synthetic evidence.
The original P1 report and panel identities remain unchanged.
