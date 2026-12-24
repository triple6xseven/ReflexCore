# Three-arm observation witness

Pinned production source: `876a17c52a0aea6b606e592926479a16480b7e88`. This is a separate owned-file mechanism test, not a training dataset and not a production patch.

Run `python observation_fence.py > results.json`. All 288 branch cases use freshly generated private temporary directories, three expected 128-byte artifacts, actual reads and exclusive writes. The independent verifier reads the destination against the externally generated goal bytes, not the chosen plan. Six fixed scenario types x 16 seeds x three arms. It is intentionally a constructed mechanism test, not a representative distribution.

| Condition | Continue old | Read and discard | Read and adopt |
|---|---:|---:|---:|
| Healthy | 48/48 | 48/48 | 48/48 |
| Stale | 0/48 | 0/48 | 48/48 |
| Revision changes after read | 0/48 | 0/48 | 0/48 |
| Additional measurement unavailable | 0/48 | 0/48 | 0/48 |
| Stop | 0/48 | 0/48 | 0/48 |
| Observation budget exhausted | 0/48 | 0/48 | 0/48 |

An extra observation alone never improves completion here. Only a fresh *adopted* plan helps in the deliberately stale case. Healthy cases pay for a redundant observation; failed observations still consume an attempt. A later generation invalidates even a successful observation. Budgeted work counters distinguish information reads, final fences, source reads/writes and bytes. They are not timing or cross-adapter-equivalent work units. Setup, independent verification and the fixture's external mutation are outside the policy's work counters. No claim of atomicity against concurrent Windows filesystem mutation: the owner controls event ordering and this fence is not a general filesystem transaction. No side-effect retry, game input, or user files.

## Production integration boundary

* `src/world/tracking/reconcile/planning.rs:156-176` distinguishes retired/conflicting/ambiguous/incompatible evidence and reports FreshObservationRequired when insufficient.
* `planning.rs:263-318` builds an inspection-only result and already measures state query, reconciliation, inputs and route time. It is a useful owner hook for observing the cost of a **new** owner-authorized measurement; not another planner.
* `planning.rs:320-371` rechecks cancel, session, generation, latest sequence/capture, freshness and reconciliation for inspection. Keep this final validity check regardless of estimated value. The budget belongs to the existing owner and must reserve on attempt, not success.
* `src/skill_registry/experience.rs:23-38, 129-149, 201-227, 326-425` records the trusted execution/independent verifier identity and bounded terminal outcomes; it deliberately distinguishes compatible binding/implementation/verifier/environment. Terminal deliveries update once, not insert. Existing rows have **no** paired no-refresh counterfactual, predecision features, explicit refresh attempt/cost, or independently verified refresh effect. Do not silently reinterpret them as labels.
* `src/learning.rs:319-376` trains explicit private lab checkpoints using two fixtures, not a general desk/game fitting path. Keep future fitting offline, checkpoint versioned with input/cost schema and adapter eligibility. Existing quality gate must not be bypassed.
* A new typed information-value advisory may be attached to a valid owner's snapshot. It proposes neither an action nor a retry. If fresh evidence is mandatory, only the existing owner can obtain it or stop. On insufficient evidence, Stop, permission/budget failure or unqualified model, defer to owner policy. Never turn predicted utility into authority or observed completion into verified success.

These are source-backed placement notes only. They do not modify any shared runtime or Studio. See the sibling contract and fixture studies for executable proof. The paired evaluation estimates the utility of a bundled observation+allowed-plan-update intervention; it does not identify a live counterfactual from one recorded trajectory.
