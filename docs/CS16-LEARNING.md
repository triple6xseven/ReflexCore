# Owned CS 1.6 approach learning

The study identity is cs16-approach-v1. The input is one selected, navigable approach inside the owned local lobby. Map identity is the launcher's exact BSP SHA-256. Session identity is independently rotated by the launcher. Each record also binds round, life, engine userid, sequence, team, tactical goal, selected route option and the behavior SHA. The optional alternative was available at selection time and has no outcome label. A map or plugin change cannot reuse a cost file for an incompatible baseline.

## Frozen hypothesis and guardrails

For one 8-second approach, compare stall time over alternate reachable routes toward the same goal. Require at least 250 ms less mean stall time and at least 10 percent less total stall time with no increase in damage or regression in realized goal completion and useful engagement. The baseline must complete at least six of twelve starts and engage in at least four. These are prospective gates. Fixture tests use synthetic numbers to exercise decisions. Real qualification requires recording the baseline metrics before selecting a candidate and the twelve condition hashes before evaluation.

Each approach observation includes time, fractional progress toward the action goal, stall duration, damage, reached and engagement flags. Utility is 0.50 × progress, plus 0.30 for reaching the goal, minus 0.45 × fraction of the full horizon stalled, minus 0.25 × damage fraction up to 100 HP. All fractions are normalized to [0,1] and utility to [-1,1]. Movement with zero progress earns no progress reward. A separate combat interruption discards the approach. Shot or round outcome are not evidence of this approach. Ordinary player movement has no demonstration role in this slice.

The v1 schema has slots for travel cost, clearance risk, exposure, prior-failure cost and objective urgency. The current native producer measures route cost, looks up the prior-failure cost and uses a fixed urgency for this goal. Its zero clearance and exposure slots are placeholders. They do not measure absence of risk. A producer that measures those features or adds availability needs a new feature identity. The selection boundary validates navigation geometry and lifecycle independently of any ranking.

Experience uses selected evidence and confidence grows with observations. The scalar MLP uses five inputs, eight tanh hidden units and 57 bounded parameters. The one-thread deterministic fit uses 300 clipped SGD steps and the first 24 matching baseline records. Four admissions allow at most 1,200 updates within the 2,000-update ceiling. An interrupted reservation still consumes its allocation. The log writer stops below 8 MiB and the fit ledger has a 64 MiB bound. A successful fit on the same frozen dataset is deduplicated. The native fit checks Windows memory headroom and has a 55-second deadline. It uses no model service.

## Operating modes

The scoped directory is the configured game server's cstrike/addons/reflex-lobby/learning. The launcher writes map, session and baseline identities in the parent directory. Off disables collection. Observe records bounded engine outcomes. Learn also enables the explicit Fit action. Fit saves an inactive candidate in the CS-only SQLite ledger and exports its empirical costs for comparison. The actor ignores the earlier experience-next marker, so fitting alone cannot change behavior. Studio separates the requested setting, the server's actual setting and the current behavior identity.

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

The original live producer drops a route when combat interrupts it and emits completed approach rows with engagement unset. Those rows cannot satisfy the frozen v1 comparison requirement of four independently useful engagements. Leave the v1 criterion and receipts intact. A future live witness must define and independently observe a valid engagement inside the frozen horizon, or use a separately frozen study if the behavior or outcome contract changes. The absence of a match-qualified policy is visible in the Studio.
