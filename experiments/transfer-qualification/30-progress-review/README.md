# Study 30 — portable progress review and controlled recovery

Base source `876a17c52a0aea6b606e592926479a16480b7e88` (#360).
This is an experimental, read-only skill contract and independent validation.
No production runtime insertion, game input, combat policy, targeting, real
user data, screenshots, real game episode fitting, merge, or model activation.

## What changed

We stop treating a flat metric as a proven failure or an action label. The
new [Rust review module](review/src/lib.rs) uses a scope (run, session,
generation, goal), a bounded owner-supplied attempt seal frozen at the
decision cutoff, distinct source-frame and attempt sequences, same-clock
capture AND availability, a frozen total, and the witness status. It
distinguishes actual measured gain, observed plateau, regressions,
changed membership at equal count and incomplete evidence. No future time
is inferred. A 100% count is an observed state, not task settlement.
Owner provenance/permission cannot be authenticated by these structs.

Existing Study 05's completeness assumption is preserved, rather than
replacing the core with another engine. [Owner tap](owner-tap/OWNER-HANDOFF.md)
shows why a changes-only log is insufficient: removing an Unknown from 11
500 ms samples produces a false 5 s plateau inside the old 1300 ms
maximum gap. Separate attempt ordinals and a complete seal detect omission;
camera frame sequences may skip. The source must count actual attempted
reads before results, emit Unknown for unresolved attempts, including
timeouts, and seal the interval at cutoff. No raw screen text is retained.

Independent review found three false admissions in the initial prototype
(clock rounding at 100 ns units, borrowed seal, mixed source session);
the final module preserves exact times, requires the owner-supplied scope
and decision cutoff to match, seals at cutoff, binds shadow source to
session, and rejects these cases. 13 core plus two independent Rust tests
passed, including 140 exact-clock cases. Windows GNU typecheck passed for
the reusable module/examples; not a native Windows or Studio run.

## Actual benign transfer qualification

| Experiment | Result |
|---|---|
| [Owned files](file/) | 15 actual temp-file runs, deterministic replay. Stale selection without refresh creates 1/3; measured plateau + one authorized selection refresh reaches 3/3 after 5 reads. Always refreshing also reaches 3/3, with 3 reads and 2 refreshes. Healthy needs zero refresh; sparse/partial/Stop do not refresh. These are engineering cases, not statistical proof. |
| [Owned SQLite](sql/) | 96 real temp databases, 672 normalized observations, 10 tests. Eight matched slow/blocked pairs have identical pre-decision prefixes but different subsequent progress. Eight allowed and freshly verified repair cases advance one row; 24 denied or stale cases perform no write. |
| [Portable review on both receipts](review/cross_adapter.json) | 15 file and 96 SQLite episodes, prefix/full = 222 grouped reports. Independent oracle agrees on all 222 (9 file complete-observed, 3 plateau, 18 refused; SQL 24 advancing, 56 plateau, 112 refused). Grouped observations are not 222 independent tasks. Policies are the fixture owners' declared 400/500 ms and 300/150 ms, not real application timeouts. |
| [Independent settlement](independent/) | Same three empty pre-decision reads; if original later settles, non-idempotent retry produces a duplicate, whereas in the failed branch retry creates a single result. Stable unique key makes explicitly permitted retry safe in that fixture only. No generic retry permission follows from a plateau. |
| [Separate learning study](learner/) | Negative: 544/640 admissible simulated heldout SQLite cases, source/target fitting and controls all have zero alerts and 171 misses at frozen threshold. Brier transfer 0.208802 vs shuffled-source 0.208050; no advantage. 46/94 feature vectors and 53/217 exact raw prefixes have conflicting futures; 495/544 known vectors occurred in training. Each 4-tick plateau later resumed within 24 ticks. No learned candidate promotion. |

The last study is a separate generated queue/SQLite-in-memory simulator,
not the physically verified panels above or Game X. Its fixture uses
generation 0 and count readback on the same connection; it does not meet
the new Rust scope contract or independent physical witness requirement.
Preserve the frozen negative study without relabeling its samples. Its
label is future horizon count change, not observed terminal failure or
benefit of intervention. Never combine those rows as training evidence
from the actual file or SQLite qualification. Next learned-quality
criterion: predict value and cost of a **new observation/plan refresh**
under explicit authority on held-out episodes, against deterministic
baselines and matched scratch/replay exposure; actual effects remain
independently verified.

## Practical next hook for Game X (observation only)

Current main already provides **Strategy Games → Watch & review → Watch in
Oracle**, and **Read text** of the selected window (see
docs/PROJECT-ORACLE.md and docs/REFLEXVISION.md). The existing ROW1
`reflexcore.world.labels.v1` receipt in src/world/visual/labels.rs:445–457
includes source, generation, sequence, captured QPC ticks in 100ns and
status. ui/WindowTextReader.cs:747–765 validates receipt/header against the
selected frame, and :1144–1153 discards late/expired delivery. Use this
existing owner stream; no second capture or poller. This draft accepts a
locally reviewed **benign scalar** only, such as a neutral completion
counter, and the whitelisted header. Do not copy raw OCR labels, screenshots,
or account data. QPC availability uses the same local monotonic clock;
capture remains exact through thresholds. Bind source to session, and
allocate an attempt ordinal when submitting, not when reading successes.

[Actual source field fixture](visual-fields/) uses the existing spatial
association code with only a synthetic capture carrier. 9/9 tests:
4,4,5,5 yields unavailable,4,unavailable,5; 4,5,6,7 yields no stable
field. Missing numbers must remain Unknown, never fill with the last
value. The previously documented post-hoc pulse producer still produces
identical output for continuous, gapped and sparse histories on current
main (recreated TSV matches Study 05); this is not evidence for training.

The existing Studio selected-window reader emits transient IPC, not a
public ready-made JSONL export. Codex/Studio owner can connect the pure
review function after the existing freshness gate, feed every attempt
including unknown and seal at cutoff. The standalone preview below
already accepts the redacted header shape but is **not wired to a live
Game X session**, and returns shadow diagnostics, never execution or
training. Game X owner must separately establish the benign goal scalar
and independent actual outcome evidence before any fitting.

## Local reproduction

From `review/`:
```
cargo test --locked --all-targets
cargo run --locked --example shadow_review < fixtures/plateau.json
cargo run --locked --example shadow_review < fixtures/unknown.json
cargo run --locked --example shadow_review < fixtures/progress.json
cat ../sql/proof/frames-*.jsonl > frames.jsonl
cargo run --locked --example cross_adapter -- ../file/receipts.json frames.jsonl
```
Three shadow examples produce observed plateau, refusal, and advancing
respectively; all explicitly say execution=false/training=false.
Compute the fixture hash from concatenated frame shards in name order.
Other scripts' README files describe independent proof reproduction.
Only generated data included; Windows runtime qualification and actual
Game X shadow acquisition remain owner operations.
