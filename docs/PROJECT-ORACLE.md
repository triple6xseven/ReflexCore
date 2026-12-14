# Project Oracle

Project Oracle is ReflexCore's experimental research initiative for embodied artificial intelligence, multimodal perception, spatial reasoning, counterfactual planning, verified interaction and continual learning in controlled, authorized digital environments.

The first question is practical. Can a modest Windows PC show an operator what an agent is actually seeing, indicate when that view stops being current and release the source on Stop?

## Observe a window

Use the development build of **Studio → Project Oracle** on a Windows desktop with Windows Graphics Capture and Direct3D. The page is separate from the optional game add-on. Preview 6 predates it.

1. Restore the application you are authorized to observe. Choose **Refresh windows** if it opened after Oracle.
2. Select its process, window handle and client size. Different windows can belong to the same process. Leave observation off if the source is ambiguous.
3. Choose **Start observation**. Watch the preview, frame age, generation, sequence and client-to-frame scale. The resource line measures the capture worker. The Studio footer reports system usage.
4. Choose **Stop observation** to clear the picture and release capture. Leaving the page, minimizing or closing Studio stops it too. Reselect a replaced window explicitly.

A hidden or minimized source can pause observation. A frame older than 650 ms clears the view even when the capture worker still responds. A completely static window can therefore produce an empty preview until it repaints. Window identity establishes the source of pixels. It says nothing about who operates the service behind that window.

## Scope of the experiment

This workspace is read-only. It uses [ReflexVision](REFLEXVISION.md#selected-window-capture) and the existing [dispatcher](../ui/VisionFrameDispatch.cs). The picker omits window titles. The viewer keeps pixels in memory, sends no input and contacts no model. Optional [operational logging](../ui/OperationalLog.cs) records bounded lifecycle events without screen content or the selected process name.

Oracle investigates automation as an experimental mechanism in explicitly authorized environments. Future interaction requires a separately verified private session, fresh observations, scoped capabilities, physical override, Stop and independent effect readback. The research excludes public-game botting, farming, competitive advantage and unattended account progression. Private adapters, service details, proprietary assets, screenshots and raw evaluation data stay outside the public worktree and release packages.

## Milestones and evidence

| Question | Evidence required |
| --- | --- |
| M0–M1 · Can we see the selected surface? | Verify the window, process creation time, physical geometry, changing pixels, frame age, resize, source loss and Stop. Verify private session identity separately before input. |
| M2–M3 · What is visible? | Measure recognition and localization on held-out layouts. Reconcile observations in [World State](COGNITIVE-RUNTIME.md). Keep uncertain, inferred and predicted values distinct. |
| M4 · Does a local model change a decision? | Compare typed proposals on changed observations and objectives against deterministic decisions. A proposal grants no authority. |
| M5–M7 · Did an action have the intended effect? | Start with inert fixtures, then verify one supervised authorized interaction before any longer trial. Preserve interrupted and unconfirmed effects. |
| M8–M10 · Does planning or experience help? | Evaluate replanning, alternative predictions and compatible retrieval against independent outcomes. Report prediction error. Track neural updates separately. |

Compare Classic (deterministic), Neural (local proposals) and Hybrid (validated proposals with counterfactual evaluation) on equivalent authorized initial states. Separate visual observations from structured simulator data. Freeze the conditions and criteria before evaluating held-out layouts. Report completion, errors, interventions, latency and resource use including failures. No autonomous encounter, trained policy or transferable skill is established by a working preview.

## Research update 001 — Fresh observation

**Question and hypothesis.** Can the existing selected-window pipeline support a bounded observation view without another capture loop? A modest increase in acquisition rate may reduce the age of delivered frames.

**Implementation and method.** Studio borrows the latest frame through the existing session and coalesces dispatcher work. [The qualification script](../tasks/Test-OracleObservation.ps1) drives the WPF controls against a separate, generated window. An independent capture test used a changing, authorized window at two frame rates.

**Evidence and limitations.** [The measurement record](BENCHMARKS.md#oracle-selected-window-observation) separates helper latency from WPF presentation. Recognition quality, other display scales and permission to interact require separate evidence.

**Next experiment.** Measure local recognition of labels and counters with validated geometry. Preserve missed text and contradictory readings. Do not send clicks on the strength of a proposed coordinate.
