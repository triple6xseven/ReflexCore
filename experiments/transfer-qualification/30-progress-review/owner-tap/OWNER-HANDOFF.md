# Consumer seam for observation-only progress

Design handoff only. Source inspection at ReflexCore main 876a17c52a0aea6b606e592926479a16480b7e88. No game session, frame, user log, action, account access, input, model training, Studio change or release. Public name: Game X.

## Reproduce the missing-observation counterexample

From the evidence checkout, with a Rust compiler and this directory:

```sh
E=experiments/transfer-qualification
BIN="$(mktemp -d)/tap-controls"
cat "$E/05-stall/stall_probe.rs" /path/to/owner_tap_probe.rs | rustc --edition 2021 --test - -o "$BIN"
PULSE_PROBE_TSV="$E/05-stall/generated_truth.tsv" "$BIN"
```

14/14 tests, including the original nine with its TSV control enabled. The harness is public generated data, not a game observation. It uses no third-party dependency.

11 measurements at 500-ms intervals, spanning five seconds, show the same meter except one unknown. The unfiltered panel rejects the feature. Remove the unknown; the Study 05 qualifier then accepts 5,000 ms of observed plateau, because the single missing interval creates only a 1,000-ms gap (below the frozen 1,300-ms gap limit). The old qualifier *requires a complete owned input panel* and is working as specified; this is a demonstrated danger of attaching it to a changes-only feed, not a demonstrated shipped game defect. Exact +1 on native camera sequences is also wrong: they are intentionally sampled and may skip frames.

Assign a separate source-local ordinal to every **submitted measurement attempt**, before knowing the result. Bind the original first and last ordinals to a predeclared cutoff and active scope at the producing owner; do not reconstruct this seal from the exported rows. On completions report either the settled reading or a gap/unknown. At cutoff, unfinished measurement attempts are unknown. In O(n) comparisons with no allocations coverage() checks whether the panel is whole before using the existing Study 05 classifier. Camera timestamps/IDs remain distinct. The captured numeric redacted series can stay in bounded memory; no screenshots, title, labels or coordinates. A seal made by an untrusted importer cannot establish authenticity. coverage() is not a full classifier or a verifier and is tested here only with generated seals.

## Existing owners, not a parallel agent

* Desktop: src/world.rs:305–322 admits an owned frame with exact stream sequence/monotonic capture, and src/world/tracking.rs:320–360 checks current generation and accepts a frame. Hook at admission, **not** changes(): unchanged frames deliberately generate no change event. A discarded or missing ingest attempt is a discontinuity, not a measured zero. Independently define a monotonic recorded metric and source identity for each task. Window labels, goal strings and wall clock are not identities.
* Game X: src/world/visual/labels.rs:340–350,410–457 handles an already owned pipe; the outer readback gate runs *again* after processing. src/world/visual/field.rs:195–225,252–279 rejects stale work, clears on generation changes, and supplies a current meter for an admissible observation. src/world/visual/field_progress.rs:260–313 requires a repeated current reading. Its previous_gain, forecast and hold fields are predictions of a future interval, not observations of present stall or task success.
* UI binding: ui/WindowTextReader.cs:680–699 throttles submission (hence the distinction between camera and measurement ordinals); :724–735 submits; :759–802 validates source/frame/capture and field contract; :330–345 obtains the observed percent; :1127–1153 applies expiry and delivery; :1191ff handles Stop. Pair one bounded ordinal/attempt at submit to a terminal value/unknown, retire unresolved attempts on Stop/disconnect and never let a late response from a retired generation promote anything. Keep the existing worker; do not poll at a new rate. A cutoff check includes the latest delivered data age and no extrapolation beyond last capture. Under an open stream, a timeout is not equivalent to terminal recovery.
* This does not authorize actions or create an executable skill. src/agent/runtime.rs:119–138 and src/flow.rs:653–675 independently verify outcomes; src/skill_registry/experience.rs:470–483 classifies typed saved-text evidence, confirmed mismatch, and cancellation/unknown. Do not write HUD percentages or generic progress to its verified outcome slots. Game X goal completion and skill quality remain unknown absent an independent settlement adapter.
* docs/PROJECT-ORACLE.md:209 documents the current read-only display (Project Oracle → Read text → Compare routes, selected 16:9). It is not evidence that the cross-domain guard ships.
* Existing Study 08 supplies actual generated-file effects plus independent readback; Study 26's frozen evaluation does not justify replacing the deterministic policy. Do not train, dispatch, or activate on this probe.

**Single next operation for integration owner:** use a separately authorized read-only session to compare redacted numeric attempt summaries from the existing capture owner against the same observer contract already tested offline, including replay/drop/Stop/generation loss. Ship no action/learning claim before that comparison; do not use UI pulses as provenance.
