# Transfer Engine: the Oracle observation and evidence boundary

**Status: design and acquisition gate, not a Game X integration.** This review
uses the public source at `c22516924672cd36bdc8f2380a778e4a44895498`.
Transfer Lab P0 compares synthetic adaptive replanning environments. No
private controller, enrollment, capture, game service or user history was
opened or executed for this review. The public controller and sensor templates
are reviewable, but the signed, bound runtime profile and the environment
needed to qualify them are not in the checkout. See the [lab source
boundary](../games/strategy/lab/README.md).

The transferable task is narrow: decide among **currently legal alternatives**
using pre-decision progress, delay, resource availability and observation
quality, then learn from an independently checked consequence. The transferable
artifact is an outcome predictor with a defined input/output contract. Game
rules, local units, layout, physical dynamics, capture calibration, action
bindings, acceptance criteria and permission remain with each environment.
This is not transfer of a game input sequence, a universal action skill, or an
ability to play an unseen game.

## What the public implementation actually observes

| Current boundary and source | Evidence already present | What it cannot establish |
| --- | --- | --- |
| [GameXProfile](../ui/GameXProfile.cs), `Open`, `Matches`, `Run`, `Request`; [public controller template](../games/strategy/lab/controller.ps1.in), `Emit` | GX1 signed profile identity, window/process-creation binding, unique request nonce, bounded one-way status stream and terminal observed only after a complete protocol and successful worker exit. The template checks fresh capture internally (`New-Observation`) and invalidates the old stream on restart/resize (`Reset-ResultCapture`). | The public received `GameXUpdate` is a kind, integer array, profile, exercise and optional map/zone, not a frame-stamped decision/effect record. A nonce, valid signature or child exit is not proof of any particular action or observed consequence. |
| [GameXContract](../ui/GameXProfile.cs), `Read` | Validates ordered `board`/`row`, three positive `routes` costs, `plan` or `ranked`, rechecked board, `executing`, planned `wave` count, cumulative `applied` count and monotonic `progress` readings. `ended` is an early stop indication, not settlement. `score`/`defeat` is held until valid `done`. | No complete pre-action candidate list with the eight portable features, legality witnesses, decision IDs, per-action capture age or matched follow-up metrics. Progress events are change-only; a gap between them does not establish a flat, observed meter. Costs are geometric heuristics, not measured action duration. |
| [PracticeOwner](../ui/PracticeOwner.cs), [PracticeIntent](../ui/PracticeIntent.cs), [PracticeAttempt](../ui/PracticeAttempt.cs), [PracticeRecord](../ui/PracticeRecord.cs) | Practice `Play` alone reserves GXI1 intent before dispatch; GXA1 stores one aggregate attempt, including coarse initial layout fingerprint, profile, chosen plan, costs, confirmed count, elapsed time and terminal/stop information. SG1 distinguishes `Final`, `Reading` and `Reported`. `Bound` ties the intent, run GUID, UTC, profile, selection and attempt encoding. The owner saves the score, attempt and intent seal in order. | These are bounded histories, not trajectories. The GUID identifies a request, not each decision or frame. The timing fields are owner-clock milestones, not exact capture/effect timing. A missing seal, partial save, historic final or operator report must not label a candidate. |
| [VillageContract](../ui/VillageContract.cs) and [VillageRecord](../ui/VillageRecord.cs), `Observe`, `Decode`, `Save` | The separate private non-Practice routes have RV2 numeric event replay with a run GUID, profile and exit status; retained events include selected-plan, count observations, meter increases and terminal `villageScore`. Replay is checked with a fresh contract; failed runs remove the terminal score. RV1 remains read-only. | RV2 retains owner-relative event times and selected-run events, not all alternative proposals or an independent capture ID. Several live-only events and monitoring checks are omitted. A missing event cannot be reconstructed, and a count decrease cannot identify the cause of later progress. This path does not possess GXI1/GXA1's same Practice ownership seal. |
| [PracticeForecast](../ui/PracticeForecast.cs), `MatchedScore`, `Complete`, `ObserveDamage`; [AssaultMemory](../ui/AssaultMemory.cs) | Existing same-profile history selection uses matched scores and request/attempt seals for stronger comparisons. Native versus model selection is a pre-run heuristic. Live pace measures changes between readings; the session selector retains at most 16 final scores per compatible route/mode. | No learned portable weight tensor. Histories use local outcomes and criteria. Pace estimates, profile-specific rewards and medians are not independent effects, calibration for unseen tasks, or labels for unselected alternatives. |
| [OracleView](../ui/OracleView.cs), `Start` and `Present`; [OracleText](../ui/OracleText.cs), `ReadText` and `ExpireText`; [VisionFrameInfo](../tools/ReflexVision-WindowSession.cs) | Read-only window capture owns a separate session, source identity, frame sequence, generation and QPC capture time. Oracle displays current geometry/age, and its 650 ms freshness policy rejects expired or replaced readings. Rust [RVF1 gate](../src/world/visual.rs) checks ordered identity, age and live state. | Its session GUID is not a Game X dispatch GUID. Same window, similar timestamp or similar OCR does not join it to a private worker decision. Oracle grants no input; a live image/label is not an action receipt. |
| [field_progress](../src/world/visual/field_progress.rs), `Series::observe`; [field_slots](../src/world/visual/field_slots.rs), `Change`, `Follow`, `Reserve` | Scout's repeated, unambiguous HUD labels permit local rate and quiet-duration comparisons on a continuous track. Its five-second forecast freezes the earlier prediction, compares a later reading and invalidates broken tracks; counter comparisons preserve observed versus proposed amounts and phase/track identity. | Read-only, no statement about who acted or what caused a meter change. The 100% label is explicitly not a final. Forecasts, counter limits, layout cues, relative work and OCR geometry remain estimates or observations, not execution truth. |

The templates contain fresh-frame guards and a separate repeated result screen
reader (e.g. `Read-Score` in the controller template checks two additional
newer matching result frames). That is better than declaring success from a
pointer dispatch or an in-progress percentage. It is not proof that a
particular earlier candidate caused the measured gain, and the public GX1
status vocabulary does not carry the frame witnesses to the owner.

## P0 field mapping: no historical learning import

The P0 vector is exactly eight normalized pre-action features in this order;
the outcome vector is exactly four measured normalized values. Every value is
finite and in `[0,1]`, and the final outcome component is binary. The synthetic
[contract](../src/transfer_lab/contract.rs) validates the candidate set, chosen
local ID, legality, witness and training panel. It is not itself a verifier of
a real environment.

In the P0 [synthetic fixtures](../src/transfer_lab/fixtures.rs),
`Readings::estimate` uses the ordered vector

```text
[remaining/scale, recent_progress, stall/8, 1-age/8,
 estimated_ticks/16, demand/48, 1-setup/8, uncertainty/4]
```

The ratios use the fixture's explicit capped fraction operation. Remaining
scales are 48 (source work items) and 24 (target pending items); the time and
resource budgets are 16 ticks and 48 units respectively. Recent progress and
uncertainty are bounded synthetic input proxies, not measured Game X
statistics or probabilities. Readiness is the inverse setup duration proxy,
not the legality flag. Higher freshness means younger observations.
`measure` independently reads the simulated environment counters:
`(initial - unfinished) / initial`, `elapsed/16`, `spent/48` and
`1 if unfinished > 0 else 0` at its bounded settlement.

A future Game X adapter must declare comparable feature direction, unit,
reference budget/horizon and normalization version; the literal synthetic
ticks and capacities are **not** Game X timing or inventory units. An observed
setup duration, age or resource quantity needs a qualified scale with the
same semantic direction, not an arbitrary number between zero and one.
Division by a registered positive reference scale is only meaningful for
compatible units. Do not choose scales from test outcomes, silently clip
invalid observations into validity, or use an environment label in the
vector. The existing capped estimates are not permission to clip invalid
evidence. Scales and any saturation rule must be frozen before held-out
evaluation. A field that cannot be established is **unknown** and cannot be
passed to P0's dense numeric vector.

| Input in P0 order | Closest source-level observation today | Minimum future acquisition before normalization |
| --- | --- | --- |
| 1. `remaining` | `GameXContract.progress[1]`, RV2 `meter`, or Scout's repeated percentage. No initial percentage is retained with every decision. | Bind an explicitly declared task goal to the measured quantity, a fresh pre-decision value and its fixed completion scale. Remaining fraction can be the uncompleted fraction of that same quantity (only `(100-value)/100` for an explicitly established 0–100 completion goal). A different objective or unreadable value is unknown. A terminal score is not a pre-action observation. |
| 2. `recent_progress` | Scout's frozen `Window.start`, `base`, `elapsed_ms` in `field_progress.rs`; `PracticeForecast` tracks recent damage changes; RV2 meter updates have receipt-relative times. | Two or more same-generation, fresh pre-decision reads with known capture times and a fixed recent window/goal scale. Use measured change, not the forecast or the current candidate's later progress. The adapter must account for missing reads, reset on changed field/goal and require actual continuity. |
| 3. `stall` | Scout `Follow.quiet_ms` within one tracked comparison. `VillageRecord.ReserveStatus` explicitly says its HUD emits increases, not a heartbeat. | A verified unchanged measurement throughout a qualified no-progress interval, on the same goal and source, then normalize its duration against the declared stall reference. Silence, an expired capture, a sparse progress stream, lost track or cancelled attempt is not a stall. A fresh measured zero interval is different from an unknown one. |
| 4. `freshness` | `VisionFrameInfo.Captured100ns`, `AgeMilliseconds`, `Sequence`, `Generation` and capture-session identity; these exist within the public capture stack but not in every GX1 decision. | Export a bound capture witness for the actual pre-decision observation. Measure age at decision on its monotonic clock relative to that adapter's qualified limit with fresher evidence mapped higher as in P0. A timestamp sampled when a UI packet arrives, UTC, or Scout's age on another session is not the private worker's capture age. Stale/invalid source means refusal, not a numeric freshness shortcut. |
| 5. `candidate_estimated_effort` | `routes` gives three positive geometric costs, `board` gives number of combinations and `RankingUs`, and the selected plan carries planner timing. | Before selection, freeze comparable candidate-local effort predictions with declared units and an effort reference shared with the adapter's contract. Neither candidate count nor ranking/inference latency is execution effort; geometric cost is not elapsed milliseconds. No reconstruction of unplayed candidate features from the chosen plan. |
| 6. `candidate_resource_demand` | Planned `wave` counts and observed cumulative `applied`; RV2 includes initial stock and cumulative `deployed`; Scout displays a proposed maximum count. | For each proposed alternative, estimate demand against an independently observed fixed, typed resource budget before selection. Distinguish proposal from observed consumption. Do not equate an unknown count with zero, collapse different resource types into a number without a versioned mapping, or use post-action spend as the demand input. |
| 7. `readiness` | Verified private session phases, complete board/field recheck, profile capability and window binding are existing admission signals. | Record the candidate's estimated setup/settling effort against a qualified setup reference, with less setup mapped higher; separately enumerate legal candidates and validate their preconditions at actual dispatch. A phase number, valid signature, successful planning or boolean `legal` is not a calibrated readiness scalar. A missing prerequisite causes refusal regardless of learned score. |
| 8. `uncertainty` | Missing/ambiguous labels, unconfirmed counters, changed geometry and interrupted tracks are explicitly represented in existing paths; forecasts have observed errors. | Provide a compatible bounded pre-decision uncertainty proxy with a reviewed meaning and measured error qualification for this feature/candidate contract; higher means more uncertainty. It cannot be inferred merely from lack of an error, a model's confidence assertion or a later terminal score. Missing calibration/contradictory inputs remain unknown, not zero uncertainty. |

Outcome labels must come from the **selected legal candidate's** own verified
effect boundary. The following measurements are not yet exported by the public
status/receipt contract as a complete atomic set.

| Output in P0 order | Existing partial evidence | Required witness |
| --- | --- | --- |
| 1. `progress` | Later meter increases and separately repeated final screens. | Independently observed change in the declared goal quantity between the pre-boundary and the settled post-boundary in the same attempt, normalized as the fraction of independently known initially remaining work actually completed (the P0 denominator, not total historic progress). A final total alone is not the per-decision delta; a later increase after multiple decisions is not the outcome of an individual one. A known no-change is a measured zero. |
| 2. `time` | Owner elapsed/first-dispatch/applied times, RV2 receipt times and Scout meter timing comparisons. | Monotonic action-start and independently witnessed settlement times on one bound clock, normalized by a predeclared interval budget. Do not substitute ranking latency, display update time, an estimated countdown, or the duration of a whole multi-decision run. |
| 3. `resource` | Validated cumulative count changes and some typed inventory observations. | Independent before/after count in the same resource identity and authorized interval, normalized against its declared budget, with continuity and no unowned changes. Planning count, acknowledged send, a dim card and change in an unrelated counter are not actual consumption. |
| 4. `stopped` | The protocol has end, blocked and terminal distinctions; the owner tracks local/Bridge/deadline/input-or-window stop causes and cancelled workers. | An independently established binary settled result under the bounded attempt budget: P0 assigns 1 when work remains at verified settlement and 0 when all remaining work completed. User Stop, crash, lost capture, timeout or unknown effect are interrupted/unknown witnesses, not fabricated positive or negative labels. |

This mapping makes existing diagnostic observations useful as inputs to a
future qualified adapter but admits **zero existing Game X episodes** to P0.
Do not backfill GXA1/GXI1/SG1/RV1/RV2 into labels or infer a score for an
unselected route. A separate verified label may describe a failed/zero-progress
settled action; verified does not mean winning.

## Provenance and independent effect admission

The [owned Replay exercise](REPLAY-DECISIONS.md) implements a Windows desktop instance of this lifecycle. Its source is a demonstrated search setting. Its verifier reads counters maintained by the two example applications. Neither those counters nor the exercise package identify a Game X profile.

A future real-data acquisition layer must run before the synthetic
`Episode::training_sample` gate. The P0 numeric `Observation.id` and a
candidate's `u8` ID are local identifiers, not global identity or authorization.
Keep binding metadata outside the feature vector; do not extend the runtime
action API or persist replayable private controls.

1. **Reserve a scope.** Reuse the existing owner/request permission. Bind
   an opaque environment instance ID, owner-session ID and request/run GUID,
   one explicitly authorized task and one qualified source generation.
   The acquired compatibility record includes full signed profile digest (the
   display/history prefix is only 24 hex characters), source commit/executable
   identity, adapter and envelope schema versions, capture/verifier
   implementation versions, capability contract and the normalization/action
   semantics version. Keep environment and policy artifact identity separate.
   A private binding or signature cannot be fabricated from public templates.
2. **Freeze one decision.** Use a unique decision ID nested within that run.
   Capture the source-session identity, generation, sequence, monotonic
   capture/decision offsets, units, pre-action feature vectors for all two to
   eight candidates, per-candidate legal proof and the one chosen candidate
   before executing it. No overlap or unconstrained replay. The adapter
   rechecks the exact source generation and legal preconditions at dispatch;
   the learner's score never grants authority.
3. **Observe actual effect.** A separate verifier reads the relevant state of
   the same owned environment, without using the candidate prediction, score
   or dispatch acknowledgement as evidence. It binds its own pre/post
   observation IDs, source identity and monotonic interval to that run and
   decision, and checks completion, the measured goal delta, resource change,
   time and stop predicate. Require distinct valid post-read evidence; reject
   repeated delivery of the same frame. Agreement with an independent fixture
   truth channel is required in qualification. A second prediction or a copied
   planner packet is not independence. The public template's repeated result
   reader is historical support for a run-level observation, not a portable
   per-decision verifier.
4. **Seal once, then learn offline.** Settle only a still-pending decision and
   join exact run, decision, source and verifier identities. The originally
   legal selected candidate, compatible schema and independent effect proof
   must all match; the measured environment outcome is not assigned to other
   candidates. A repeated identical receipt may be idempotent; conflicting,
   duplicate or evicted IDs refuse admission. A new process cannot complete
   another session's pending record by guessing its ID. Only a
   `Verified` sample in a training panel can reach the learner. Finalized
   holdout panels are never training data.

The existing [World State observation contract](WORLD-STATE.md) and
[Stream::accept](../src/world.rs) already separate source identity, logical
entity generation, capture order, typed unknown/unavailable/ambiguous/stale
facts and monotonic freshness. Their implementation is scoped to an owned
Windows fixture; they deliberately have no import or mutation-verification
authority. Reuse those *principles*, not their saved-text schema as a game data
reader. [Skill Runtime experience](../src/skill_registry/experience.rs) similarly
separates operation, adapter, verifier, implementation digest and environment
compatibility; `classify` requires a matching proof rather than a returned
operation. Its `skill_experience_v1` rows belong to an admitted saved-text
effect. They are neither game training labels nor P0 episode records and must
not be migrated. A transfer model's compatible portable semantics permit
evaluation on another qualified adapter; they do not prove physical/control
compatibility or authorize using source policy on a new target.

### Fail closed and preserve uncertainty

- Foreign run/decision, ambiguous selected candidate, illegal candidate,
  incomplete/unsupported feature set, incompatible profile/normalizer,
  missing source or capability, reordered frame, repeated generation token
  from another session, expired capture or unowned target: refuse the
  episode; no action or training sample is authorized by it.
- A capture restart, resize or lost source starts a new capture generation.
  A decision spanning a broken track cannot be repaired with the new frame or
  joined to Scout by timestamp. If a legal attempt was already dispatched,
  mark its unresolved effect `Unknown`; do not repeat it automatically.
- Human override, Stop, cancelled deadline, worker crash or deliberate
  interruption: `Interrupted`, no target vector. Preserve known partial
  measurements as diagnostics only. A never-started decision is not a failed
  effect.
- A missing/failed independent verifier, mismatched terminal readback or
  unconfirmed resource/goal value: `Unknown`, no target vector. Only the
  independent verifier can attest a definite observed mismatch or
  zero-progress result. An older final, score reported by the operator,
  stale history, or in-progress 100% does not settle a new decision.
- Legacy history stays as-is; a new private adapter version opts into an
  explicitly reviewed acquisition envelope/version. Old software remains
  able to read its own history. No private data import, daemon, background
  polling clock, automatic training at launch, extra inference/provider call
  or new input permission is proposed here.

## Implementation and acquisition gates

The next steps qualify *measurement and portability* before touching the live
private profile. Each gate requires evidence from the exact source revision;
passing an earlier gate does not imply the next.

| Gate | Actual acquisition and independent check | Required result |
| --- | --- | --- |
| P0 offline | Use the checked-in synthetic Transfer Lab's frozen source-train/source-test/target-adapt/target-test panels. The two environments have the same normalized meaning but distinct dynamics. Retain the exact version, split and seed; evaluate the immutable baseline, source-trained and adapted artifacts on the appropriate untouched holdouts. | Record model weight identity before/after and measured outcomes versus comparators. Negative cases for illegal/nonexistent candidate, stale or unknown/interrupt witness, malformed vector and holdout leakage must be rejected. This is only synthetic transfer, even for excellent numbers. |
| Owned capture fixture | Start with the generated surface and frame checks in [Test-OracleObservation](../tasks/Test-OracleObservation.ps1) (unlocked desktop, explicit visible-fixture flag, **without** its optional model study) plus [OracleObservationFixture](../tasks/OracleObservationFixture.cs) and [OracleFieldSample](../tasks/OracleFieldSample.cs). On a future reviewed fixture-only revision, add a deterministic, non-game task panel with goal progress, a consumable budget, candidate preconditions and controllable observation staleness. Emit finite pre-decision observations and record fixture-owned truth separately, read independently by the verifier after one synthetic transition. | For every selected attempt compare admitted normalized features/outcomes against the separately known fixture truth, including genuine zero values. Cross-check source, age, decision and run binding. Deliberately duplicate, delay, interrupt, replace, withhold or contradict observations. No false verified sample in the negative controls. Missing truth remains unknown. |
| Inert protocol/owner fixture | Extend isolated, generated status/receipt cases used by [Test-StrategyGames](../tasks/Test-StrategyGames.ps1), reader-only [Test-VillageObservations](../tasks/Test-VillageObservations.ps1), and [Test-PracticeBridge](../tasks/Test-PracticeBridge.ps1). They qualify decoding or one-shot ownership, not gameplay. Test a new metadata envelope, a second nonce/session, incompatible version, same ID repeated with different state, missing/mismatched final, receipt failure and Stop between dispatch and settlement. | The only label path is exact, authorized, independently settled decision evidence. No second dispatch after replay/client loss; no private controller launch, actual game input or external account. Preserve local history reader/writer compatibility. |
| First owned external adapter | After operator separately approves a lawful, isolated environment and the signed adapter owner provides the exact qualified versions, collect one supervised attempt through the existing owner's single-attempt mechanism. Do not restore or inspect private bindings from a cloud checkout. Instrument the adapter boundary, not the learner, with the frozen metadata above. Read state independently inside the authorized lab (an owned local fixture/simulator truth channel, not inferred labels from the same proposal). | Inspect the paired pre-action record and independent effect receipt, verify each field/scale and all IDs, and reconcile any stop before a new attempt. If any of the eight features or four metrics lack a compatible witness, keep the acquisition diagnostic-only. Never relax the admission gate to obtain more rows. |
| Actual transfer evaluation | Only after repeatable, qualified acquisition on owned source **and** target adapters: freeze task/goal semantics, normalizers and partitions before collecting. Keep every decision from a run/layout family in one panel to prevent near-duplicate leakage; do not infer outcomes for alternatives. Count attempted, verified, unknown/refused and interrupted cases, not just successes. Compare identical owned held-out target initial states and authorized budgets using baseline, source-trained transfer and target-adapted model; log weight hashes, legal-choice outcomes, verification coverage, time and resource consumption. | Paired independent held-out evidence of improved decision outcome with unchanged safety and legal-choice rate, disclosed coverage and unchanged source regression; otherwise report failure or inconclusive. The model weights may be evaluated only through the target adapter's own verifier and admission policy. No real Game X improvement or general cross-game learnability follows from the synthetic P0 numbers. |

This gate leaves the existing Oracle viewer, private practice/campaign
controller, World State, skill experience and separate neural learning stores
untouched. A future adapter can expose a portable experience boundary only
when it can prove what happened, not because it successfully drew a box,
ranked many candidates or read a score.
