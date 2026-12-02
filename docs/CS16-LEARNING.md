# Owned CS 1.6 approach learning

The study identity is cs16-approach-v1. The input is one selected, navigable approach inside the owned local lobby. Map identity is the launcher's exact BSP SHA-256. Session identity is independently rotated by the launcher. Each record also binds round, life, engine userid, sequence, team, tactical goal, selected route option and the behavior SHA. The optional alternative was available at selection time and has no outcome label. A map or plugin change cannot reuse a cost file for an incompatible baseline.

## Frozen hypothesis and guardrails

For one 8-second approach, compare stall time over alternate reachable routes toward the same goal. Require at least 250 ms less mean stall time and at least 10 percent less total stall time with no increase in damage or regression in realized goal completion and useful engagement. The baseline must complete at least six of twelve starts and engage in at least four. These are prospective gates. Fixture tests use synthetic numbers to exercise decisions. Real qualification requires recording the baseline metrics before selecting a candidate and the twelve condition hashes before evaluation.

Each approach observation includes time, fractional progress toward the action goal, stall duration, damage, reached and engagement flags. Utility is 0.50 × progress, plus 0.30 for reaching the goal, minus 0.45 × fraction of the full horizon stalled, minus 0.25 × damage fraction up to 100 HP. All fractions are normalized to [0,1] and utility to [-1,1]. Movement with zero progress earns no progress reward. A separate combat interruption discards the approach. Shot or round outcome are not evidence of this approach. Ordinary player movement has no demonstration role in this slice.

The input features are travel cost, clearance risk, exposure, verified prior-failure cost and objective urgency, normalized from integer basis points. The selection boundary must validate navigation geometry and current lifecycle before the ranking receives any candidates. Experience stores bounded context costs from only selected evidence and discounts earlier examples. Confidence grows with observations. The scalar MLP uses five inputs, eight tanh hidden units and 57 parameters. Both fitted coefficients and scoring are finite and bounded. The one-thread deterministic fit uses 300 clipped SGD steps. The first 24 matching baseline observations freeze training. At most four admitted fits and 1,200 updates fall under the 2,000-update cumulative limit; a reserved attempt still consumes its allocation if interrupted. The log writer stops below 8 MiB and the fit ledger has a 64 MiB bound. Raw training does not use a model service.

## Operating modes

The scoped directory is the configured game server's cstrike/addons/reflex-lobby/learning. The launcher writes map, session and baseline identities in the parent directory. Off disables writes from approach collection and retains the selected empirical snapshot for current play and compatible restart. Observe writes bounded engine outcomes without changing behavior. Learn records results and enables the bounded explicit Fit action. Fit saves a candidate into the CS-only SQLite ledger and stages an immutable empirical cost snapshot. An owned round boundary reads and validates the snapshot before applying it. The game acknowledges the applied snapshot by ID. The scalar scorer remains inactive.

The private outputs remain separate from the Neural Engine ledger and existing demos. The console commands are:

~~~text
reflexcore cs16 learning status <owned-lobby-learning-dir>
reflexcore cs16 learning mode <owned-lobby-learning-dir> off|observe|learn
reflexcore cs16 learning fit <owned-lobby-learning-dir>
reflexcore cs16 learning cancel <owned-lobby-learning-dir>
reflexcore cs16 learning compare <owned-lobby-learning-dir> <freeze.json> <trials.json>
~~~

Status is read-only. Availability means the launcher identity files can be read. Use lobby status to verify the server is running. Candidate counts and replay diagnostics describe recorded evidence. Samples count baseline-compatible records. Observed samples include compatible-map trials under other policy versions. They never report a model as active.

The compare command checks 12 distinct configured starts across A (baseline), B (same baseline with new empirical costs), and C (the B snapshot plus the exact fitted scorer). All six arm orders are counterbalanced. Start, opponent, generator, training, artifact and behavior identities are bound to the freeze. Trials additionally refer to observed owned episode receipts. Their observed order and active time are checked against the declared arm order and campaign time. Incomplete evidence returns INCOMPLETE. The scorer outcome compares C only against B. Experience is reported independently as B against A. The 60-minute campaign and 36-test bounds apply to the supplied comparison. A live driver still needs to enforce those limits across fixture setup and teardown before producing that evidence.

## Qualification boundary

The shipped learner and comparison code has a synthetic contract regression. It verifies deterministic weight changes, exact reload and scoring, selected-only cost changes, lifecycle scope, counterbalanced paired evaluation and missing evidence handling. Neither the live counterbalanced driver, autonomous fit scheduling, player demonstrations, nor scalar activation qualifies through these checks. A comparison report itself grants no promotion authority. Any real live evidence and missing checks must be reported separately.
