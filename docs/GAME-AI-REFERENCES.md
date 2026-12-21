# Game AI references

The versioned [source registry](game-ai-references.json) records the exact source reviewed, the decision and the gate for a future review. It separates existing dependencies, independently implemented ideas and research that was deferred. The registry does not retain models, game assets or third-party source files.

| Area | Exact engineering-memory ID | Local use |
| --- | --- | --- |
| Gameplay and engine integration | `game-ai-engine-sources-01` | Owned engine observations, grounded route repair and independent hit evidence |
| Learning and verification | `game-ai-learning-sources-01` | Charged fit attempts, immutable candidate artifacts and a frozen comparison |
| Vision and window identity | `game-ai-vision-sources-01` | Selected window capture, bounded presentation buffers and generation checks |

Use an exact ID with the existing Intelligence Bridge lookup. Before relevant work, open the pinned files in the registry. Check a newer upstream revision only when the recorded trigger applies. Review the pertinent delta, update the registry and preserve the original evidence. Commit hashes identify reviewed source, while the local implementation and validation fields identify the adaptation. Upstream updates require their own licensing and qualification review.

YaPB remains a separately installed comparison opponent. AMX Mod X and Windows capture are existing SDK integrations. The new implementation contains independently written application code. The FireFly, ReGameDLL_CS and GameDojo records preserve the terms and limits present in the relevant files. No third-party source, game asset, weight or telemetry implementation was incorporated in this pass.

## Candidate control profiles for owned QA

The Rust runtime and ReflexVision provide the proposed common control boundary. Bind observations to the exact window, capture generation, and test session. Verify menu, loading, live play and terminal states using the best available native or rendered evidence. Invalidate queued input on Stop, lost ownership, a stale observation or a state change. Keep proposals separate from execution and use independent effect witnesses for verdicts. The profiles below are experiments to qualify on authorized builds.

- **Real-time action, shooters and roguelikes.** Evaluate a frozen MobileNetV3 or EfficientNet-Lite visual encoder and a small ONNX policy for short movement, camera and dodge sequences. Test up to five typed actions per proposal, with the Rust runtime rechecking conditions before each dispatch. Use perceptual hashing as a stall signal and corroborate it with progress, since an unchanged view can be expected during a pause, a deliberate hold or loading. Compare a deterministic controller, single-step output and short chunks. Measure capture age, preprocessing, inference, verified input-to-effect latency and response to Stop separately on the target hardware.
- **Turn-based tactics, card games, auto battlers and strategy.** Detect when the relevant screen regions settle, then use a native state interface, OCR or templates to produce a compact versioned World State. Preserve confidence and unknown values across themes, scales and language settings. Let deterministic rules resolve known cases. Compare a compact local model for ambiguous decisions at turn boundaries. Treat 3–7 billion parameters as a candidate range only where measured memory and latency allow it.
- **Repeated progression and resource loops.** On isolated RPG, MMO-style, survival or mobile test builds, use a small state graph with visible anchors and short reproducible sequences. Validate each transition using a separate progress witness. Test loss of an anchor, a changed route and interruption between actions. Measure the number of demonstrations and repairs needed on unseen starts before claiming that a route generalizes.

Keep higher-level VLM or LLM decisions outside the real-time loop. A model may propose an occasional test goal or assist offline triage of authorized replay evidence. Verify any proposed failure with a repeatable scenario or an independent outcome. Qualification must establish hardware latency, OCR error rates, stall false positives and route recovery separately. This roadmap is for developer-owned or explicitly authorized QA environments. [Developer QA roadmap](ROADMAP.md#developer-qa) · [Existing ReflexVision qualification](REFLEXVISION.md)

### Isolated practice resource admission

The recorded Game Autoresearch Bench budget and result-boundary pattern is
applied in `tasks/CS16PracticeResources.ps1` and
`tasks/Test-CS16ApproachObservations.ps1`. The process keeps one reserved
run and charges interrupted evidence. The pinned Karpathy Autoresearch
program's keep/discard/crash distinction informed preservation of the
historical stop. The pinned CleanRL rollout termination and seed concepts
were reviewed and remain reference material. Aura, FireFly and Imitation
retain the scoped uses and license boundaries below. No code, telemetry or
inference service was imported. See the [measured
run](BENCHMARKS.md#owned-cs-16-v2-acquisition-without-build-overlap).

### Adaptive approach experiment

The pinned Aura executor pattern keeps a route decision separate from motor
ticks. The bounded acquisition follows the Game Autoresearch separation
between a charged run and a withheld comparison. The readback preserves the
first valid witness per start, applying FireFly's bounded-result principle
independently. Imitation's explicit expert demonstration boundary remains
reference-only. The sample target describes the selected autonomous action.
The repository retains the existing upstream versions and licensing
decisions. There is no imported code or telemetry. See the [actual v2
acquisition result](BENCHMARKS.md#owned-cs-16-v2-acquisition-on-repaired-routes).

### First-play follow-up

The existing pinned Aura harness separates a chosen option from its multi-tick execution. The teammate applies that pattern to reachable trail options, native contact and interruption of a retained approach. The Game Autoresearch harness informed fixed start identities and bounded acquisition. ReflexVision follows the independently implemented FireFly latest-result pattern when paint and capture run at different rates. Imitation remains reference-only. Operator controls are never recorded as implicit expert actions. The game controller does not use a model or cloud service. See the [owned lobby evidence](CS16-PLAYABLE-TEAMMATE.md), [Approach v2 contract](CS16-LEARNING.md) and [ReflexVision measurements](REFLEXVISION.md).

### Aura option and evidence review

The updated Aura pin ages pending Jev replies and checks returned names against the current options. The open follow-ups show why a name and a wall-clock timeout alone do not witness the same option phase or terminal state. Navigation stall timing also depends on whether a move was eligible to make progress while turning. A useful desktop counterpart is the fixed Focused copy effect, where a fresh observation, source pin, monotonic deadline and independent disk reads bound one decision. [Pinned runtime](https://github.com/ramenvr/autopilot/blob/5da9b1f09e3056be177686ebd46470180f722fe1/autopilot/runtime.py) · [#91](https://github.com/ramenvr/autopilot/pull/91) · [#93](https://github.com/ramenvr/autopilot/pull/93) · [#94](https://github.com/ramenvr/autopilot/pull/94)

Aura Watch coalesces events and runs a separate visual reviewer. Its proposals still need a locally witnessed source and independent verification. ReflexVision keeps its existing preview contract. Qualifying a future read-only incident review requires source generation, camera role and capture freshness, plus an independent witness for the claimed event. The provider-rejection follow-up concerns disabling a persistently incompatible image route. It supplies no evidence that a different hosted model understands the scene. [Pinned Watch](https://github.com/ramenvr/autopilot/blob/5da9b1f09e3056be177686ebd46470180f722fe1/autopilot/watch.py) · [#92](https://github.com/ramenvr/autopilot/pull/92)

Aura regression playback supplies recorded choices and checks reported harness outcomes. The benchmark compares those outcomes with expected labels and can freeze case-local memory. Evolve changes notes and code under its suite, so its outputs do not establish native weight updates. Keep ReflexCore's effect witnesses and separated fit/evaluation data as the promotion boundaries. [Pinned regress](https://github.com/ramenvr/autopilot/blob/5da9b1f09e3056be177686ebd46470180f722fe1/autopilot/regress.py) · [Pinned benchmark](https://github.com/ramenvr/autopilot/blob/5da9b1f09e3056be177686ebd46470180f722fe1/bench/run_autopilot.py) · [Pinned evolve](https://github.com/ramenvr/autopilot/blob/5da9b1f09e3056be177686ebd46470180f722fe1/autopilot/evolve.py)
