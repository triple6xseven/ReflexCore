# Owned CS 1.6 approach learning

The study identity is cs16-approach-v1. The input is one selected, navigable approach inside the owned local lobby. Map identity is the launcher's exact BSP SHA-256. Session identity is independently rotated by the launcher. Each record also binds round, life, engine userid, sequence, team, tactical goal, selected route option and the behavior SHA. The optional alternative was available at selection time and has no outcome label. A map or plugin change cannot reuse a cost file for an incompatible baseline.

## Frozen hypothesis and guardrails

For one 8-second approach, compare stall time over alternate reachable routes toward the same goal. Require at least 250 ms less mean stall time and at least 10 percent less total stall time with no increase in damage or regression in realized goal completion and useful engagement. The baseline must complete at least six of twelve starts and engage in at least four. These are prospective gates. Fixture tests use synthetic numbers to exercise decisions. Real qualification requires recording the baseline metrics before selecting a candidate and the twelve condition hashes before evaluation.

Each approach observation includes time, fractional progress toward the action goal, stall duration, damage, reached and engagement flags. Utility is 0.50 Ãƒâ€” progress, plus 0.30 for reaching the goal, minus 0.45 Ãƒâ€” fraction of the full horizon stalled, minus 0.25 Ãƒâ€” damage fraction up to 100 HP. All fractions are normalized to [0,1] and utility to [-1,1]. Movement with zero progress earns no progress reward. A separate combat interruption discards the approach. Shot or round outcome are not evidence of this approach. Ordinary player movement has no demonstration role in this slice.

The v1 schema has slots for travel cost, clearance risk, exposure, prior-failure cost and objective urgency. The current native producer measures route cost, looks up the prior-failure cost and uses a fixed urgency for this goal. Its zero clearance and exposure slots are placeholders. They do not measure absence of risk. A producer that measures those features or adds availability needs a new feature identity. The selection boundary validates navigation geometry and lifecycle independently of any ranking.

Experience uses selected evidence and confidence grows with observations. The scalar MLP uses five inputs, eight tanh hidden units and 57 bounded parameters. The one-thread deterministic fit uses 300 clipped SGD steps and the first 24 matching baseline records. Four admissions allow at most 1,200 updates within the 2,000-update ceiling. An interrupted reservation still consumes its allocation. The log writer stops below 8 MiB and the fit ledger has a 64 MiB bound. A successful fit on the same frozen dataset is deduplicated. The native fit checks Windows memory headroom and has a 55-second deadline. It uses no model service.

## Separate v2 acquisition

The v1 receipts, SQLite allocations and frozen comparison remain unchanged. The 1.2 lobby records a separate approaches-v2.tsv stream. Each row binds the Dust II BSP, combined hash of the four loaded route files, exact module and lobby session, plus round, life, actor and sequence. Its selected option is a hull-checked graph attachment or the direct path. An alternative is recorded only when available. Travel distance is measured in engine units. Clearance risk, visual exposure and urgency do not have v2 fields or fabricated zero values.

The row records interruption reason, elapsed time, progress toward the selected site, sampled stall time, net health lost and the health loss applied to visible opponents during the approach. Combat avoids erasing an in-flight attempt. A route change closes the earlier attempt explicitly. Interruption rates and missing routes are reported separately from successful completion. The inspect-v2 command checks distinct in-scope rows against the actual engine log by session, round, life, userid and sequence. A useful damage witness requires positive post-damage health loss and an engine-attributed damaging attack between matching markers. Missing evidence remains unmatched. A HUD detection or damage trace alone cannot be counted as verified engagement. The inspector tracks overlapping intervals separately by actor userid and closes each interval only on its exact round, life and sequence marker. A duplicate marker invalidates that attempt, while a new round cannot carry forward unfinished intervals. The inspector reports owner bot attacks under `owner_attacks_in_open_intervals` when their engine userid has an open attempt. This diagnostic count includes GoldSrc-numbered owner names. Only the original practice actor can corroborate frozen practice outcomes. The existing producer and frozen practice admission retain their current scope.

A repeated engine terminal marker disqualifies damage corroboration and practice eligibility for its exact attempt, even if the outcome fields agree. A replay for an earlier userid leaves a later actor's independent attempt intact. The existing practice producer emits serial approaches. Simultaneous actor episodes require separate acquisition and qualification evidence.

To check that the observation fixture builds, use the AMX Mod X compiler alone. This writes one compiled module and its build receipt in a new subdirectory. It skips the server copy, port check and acquisition reservation.

~~~powershell
.\tasks\Test-CS16ApproachObservations.ps1 -AllowOwnedFixture -CompileOnly -Compiler <amxxpc.exe> -EvidenceDirectory <private-directory>
~~~

A successful build gives no evidence about game behavior. The full acquisition below stages a disposable server copy.

Run the bounded acquisition-only practice driver with a prepared, inactive loopback server and a new private evidence directory:

~~~powershell
.\tasks\Test-CS16ApproachObservations.ps1 -AllowOwnedFixture -Server <owned-hlds.exe> -EvidenceDirectory <new-private-directory>
reflexcore cs16 learning inspect-v2 <owned-lobby-learning-dir>
~~~

The practice runner admits launch only after five Windows samples with
at least 2,048 MiB available RAM and 2,560 MiB commit headroom. It retains
the established 1,536 MiB and 2,048 MiB hard floors during setup and
execution, refuses conflicting active compilation and capture processes,
and records resource samples by phase. Reports are replaced atomically.
A terminal resource stop preserves the partial evidence and operation
charge. See the [isolated 24-start acquisition](BENCHMARKS.md#owned-cs-16-v2-acquisition-without-build-overlap).

The driver copies the server to a short disposable path, uses the pinned YaPB opponent and freezes 24 route positions and a disjoint 12-position panel before the first round. It sets initial positions and orders, then lets the engine move, fight and resolve objectives. It records actual engine events, resource minima and sampled server memory. The campaign uses no model fitting and does not run the withheld panel. Its budget includes setup and teardown. Evidence from its instrumented module is scoped to the exact build. It does not grant portable experience or gameplay activation.

The first acquisition pilot completed all 24 seeded starts with 34 distinct retained attempts and 32 attempts with a legal alternative. The independent inspector matched one useful damage witness, across three engine damage events. It found 20 replans and eight goal changes, no completed site reach and no attributed plant in the pilot. Only six observations remained on their approach through the horizon. Those numbers do not satisfy the evidence needed for a fit or the prospective comparison. Run time was 321.59 s including setup and teardown. Sampled minimum available host RAM was 2,320 MiB, peak server private memory was 115.09 MiB and sampled server CPU time was 9.31 s. The held-out starts remained untouched. No fit reservation, update, learned ranking or Active policy was produced.

The 1.2 lobby refuses legacy experience-active.txt markers. An actual approval path, a v2 training recipe and deterministic scorer agreement, three live comparison arms, atomic activation and rollback qualification remain open. No v2 record is silently ingested by the v1 fitter.

The v2 inspector reports completed horizons, arrivals and the three
interruption classes separately. In a disposable practice session, it
counts at most the first selected graph approach per start when the
practice and approach terminal evidence agree. The number can be
nonzero even when the campaign is incomplete. See the [repaired-route
acquisition result](BENCHMARKS.md#owned-cs-16-v2-acquisition-on-repaired-routes)
for a real example.

Final v2 health and position samples come from the owned actor with the recorded userid, life generation and round. An interruption after replacement or respawn uses the last health sample and stored approach position from the recorded life. The interruption reason still follows the lifecycle event. An owned Valve HLDS 10210 fixture observed one tracked bot across a real respawn. The old attempt retained 36 HP of damage and its old position while the new life started at full health. The first fixture startup reached an engine round before any bots joined and could not establish the required AMX Mod X round generation. The corrected fixture established both round witnesses after bot admission. These tests cover terminal attribution for the tracked actor. They do not establish training eligibility or multi-agent behavior.

## Operating modes

In the player-control candidate, start the owned lobby in Studio and join T
or CT. Open **Learning** and select **Off**, **Observe** or **Learn**. A click
first shows a pending request. The checkmark and **Server-confirmed mode**
follow a fresh module report. A confirmation for the click requires the
same lobby session, request ID and applied mode. To see actual collection,
play with the teammate and watch **This match**. An increase in **admitted**
means the actor started an eligible approach. **Retained** counts terminal
observations, including interruptions. The separate **Training history**
section describes previous work. An expired fit window still permits
observation. Aim practice suspends collection for the diagnostic round.

The candidate assigns **F9** to control of the local player's character.
Older modules assigned that key to the separate teammate and Learning.
The [desktop demo checklist](CS16-PLAYABLE-TEAMMATE.md#desktop-demo-checklist)
includes the player, actor and session checks for a mixed installation.

The scoped directory is the configured game server's cstrike/addons/reflex-lobby/learning. The launcher writes map, session and baseline identities in the parent directory. Off disables collection. Observe records bounded engine outcomes. Learn also enables the explicit Fit action. Fit saves an inactive candidate in the CS-only SQLite ledger and exports its empirical costs for comparison. The actor ignores the earlier experience-next marker, so fitting alone cannot change behavior. Studio separates the requested setting, the server's acknowledgement and the current behavior identity. Mode availability is checked against the live session and does not require the fit threshold. During a v2 session Studio displays current collection counters. The v1 fit control is reserved for v1 evidence.

The private outputs remain separate from the Neural Engine ledger and existing demos. The console commands are:

~~~text
reflexcore cs16 learning status <owned-lobby-learning-dir>
reflexcore cs16 learning mode <owned-lobby-learning-dir> off|observe|learn
reflexcore cs16 learning fit <owned-lobby-learning-dir>
reflexcore cs16 learning cancel <owned-lobby-learning-dir>
reflexcore cs16 learning compare <owned-lobby-learning-dir> <freeze.json> <trials.json>
~~~

Completed v2 fits use the separate ledger state `v2_finished`. Older
runtimes retain their reserved cost and continue to read v1 status. The
read-only Learning view shows the retained candidate, actual weight hash
and update count. A matching compact assessment adds the independent
B-vs-A and C-vs-B verdicts, paired-decision counts and changed decisions. Missing
assessment remains pending. These fields do not select a policy.

The Learning panel shows the persisted fit allowance and distinguishes
an expired campaign time window from exhausted fit or update counts.
The runtime uses the same ledger check at reservation time. Remaining
slots can coexist with an expired window. This status leaves collection
available. A manual fit still checks ownership, dataset and resources.

Status is read-only. Availability means the launcher identity files can be read. Use lobby status to verify the server is running. Candidate counts and replay diagnostics describe recorded evidence. Samples count baseline-compatible records. Observed samples include compatible-map trials under other policy versions. They never report a model as active.

The compare command checks 12 distinct configured starts across A (baseline), B (same baseline with new empirical costs), and C (the B snapshot plus the exact fitted scorer). All six arm orders are counterbalanced. Start, opponent, generator, training, artifact and behavior identities are bound to the freeze. Trials additionally refer to observed owned episode receipts. Their observed order and active time are checked against the declared arm order and campaign time. Incomplete evidence returns INCOMPLETE. The scorer outcome compares C only against B. Experience is reported independently as B against A. The 60-minute campaign and 36-test bounds apply to the supplied comparison. A live driver still needs to enforce those limits across fixture setup and teardown before producing that evidence.

## Qualification boundary

The shipped learner and comparison code has a synthetic contract regression. It verifies deterministic weight changes, exact reload and scoring, selected-only cost changes, lifecycle scope, counterbalanced paired evaluation and missing evidence handling. Neither the live counterbalanced driver, autonomous fit scheduling, player demonstrations, nor scalar activation qualifies through these checks. A comparison report itself grants no promotion authority. Any real live evidence and missing checks must be reported separately.

The original live producer drops a route when combat interrupts it and emits completed approach rows with engagement unset. Those rows cannot satisfy the frozen v1 comparison requirement of four independently useful engagements. Leave the v1 criterion and receipts intact. A future live witness must define and independently observe a valid engagement inside the frozen horizon, or use a separately frozen study if the behavior or outcome contract changes. The absence of a match-qualified policy is visible in the Studio.


## Reflex Adapt deterministic recovery candidate

Current navigation tracks progress for each actor and checks directed edges. The isolated [obstruction fixture](CS16-RECOVERY-OBSTRUCTION.md) compares a normal replan with one brake followed by a hull-checked move to the next retained waypoint. The ordinary lobby has no fixture entry point or suffix override.

The read-only inspector verifies a local receipt and its matching campaign. A report carries no permission to deploy a controller or fit a policy. The earlier observations below describe their original builds. The integrated fixture still requires its own live comparison.

The existing inspect-v2 output also counts equal and different recorded
total travel distances for retained pairs of positive graph options. It
does not impute distances for absent options or count duplicate attempts.
These are input-quality diagnostics. Equal distances expose one source of
feature aliasing, and different distances alone cannot establish
distinct first actions, observed alternative outcomes or fit readiness.

### Reversible obstruction development result

The frozen single-pose probe recorded four terminal starts in 57.78 s.
The read-only inspect-obstruction verifier classified all four as
unobserved: no obstruction or recovery motor witness was retained. The
isolated server stayed on loopback. Available RAM reached a sampled
minimum of 2620 MiB and commit headroom reached 6990 MiB. Peak sampled
HLDS private memory was 114.55 MiB. The result is a failed qualification.
Do not promote it to training evidence.

The static review found a fixture issue worth testing independently:
the navigator deliberately traces with IGNORE_MONSTERS, while the probe
used a stationary SOLID_BBOX. ReHLDS's MOVE_NOMONSTERS filter omits that
class of entity. The original run did not contain the traces necessary to
attribute all four unobserved outcomes to this filter.

The [protocol 2](CS16-RECOVERY-OBSTRUCTION.md) fixture was frozen at
`604d4d33810f3eea2c0654836b25d07513f26014`. In one staged Windows HLDS
process, the full production `nav_walk` allowed the original leg both
without an obstacle and with the stationary box. The pushstep box
blocked the leg (hull fraction 0.386458, hit entity 99) and the direct
goal (fraction 0.222956, same entity). Both alternatives passed
`nav_walk`. Removing the box restored the original leg. The retained
receipt binds the staged HLDS executable, engine and game libraries,
map, fixture module and frozen protocol.

| Trial | Arm | Dispatched node | Sampled progress (units) | Independent outcome |
| --- | --- | --- | ---: | --- |
| 1 | A | 2 | 32.32 | Interrupted, recovery target changed |
| 2 | B | 1 | 127.94 | Verified arrival, 967 ms |
| 3 | B | 1 | 33.37 | Interrupted, recovery target changed |
| 4 | A | 2 | 33.66 | Interrupted, recovery target changed |

The diagnostic passed and the comparison remained unqualified. The
three interrupted trials stopped gaining ground at the same obstacle
face (x = −774.031) before the target changed. The successful trial
also crossed that position and cleared the obstacle. The traces
establish that the alternatives were locally legal at selection. A
follow-up should measure the velocity and actual steering before
attributing the later contact to momentum or route shape.

The run used 60.95 s including setup and teardown. Sampled minima were
2271 MiB available RAM and 6588 MiB commit headroom. Sampled HLDS peak
private memory was 123.66 MiB and its CPU time was 1.875 s. No empirical
updates, model fitting, policy activation or product smoke followed.

Studio's Learning page can explicitly inspect an owned recovery probe
receipt through the existing local runtime. It shows classified outcomes
alongside the separate obstruction and comparison gates. This read-only
display never updates experience.
The terminal classification is shared with the existing Windows
saved-text verifier. The adapters independently witness poses and bytes.

### Obstruction-face motor comparison

The staged protocol 3 fixture at `ec877f487ba232fd6174a41a1ddd16e62be80f24`
passed reversible obstruction admission and captured all four A/B/B/A
trials. The unchanged product binary and installed policy were outside
the fixture.

| Trial | Arm | Dispatched node | Paired motor samples | Progress (units) | Independent outcome |
| --- | --- | --- | ---: | ---: | --- |
| 1 | A | 2 | 10 | 33.03 | Interrupted, recovery target changed |
| 2 | B | 1 | 11 | 131.61 | Verified arrival, 866 ms |
| 3 | B | 1 | 10 | 111.92 | Verified arrival, 783 ms |
| 4 | A | 2 | 10 | 33.34 | Interrupted, recovery target changed |

Both A routes were clear at the first motor sample on node 2. At the
next sample, the actor still had 177.6 and 176.3 units/s of velocity
toward the wall and the full path predicate was false. Subsequent
samples clipped x at −774.031 before either A target was dropped. This
orders the observed clearance loss before the target change. In B, the
bounded brake revalidated the left leg at 134 and 150 ms with planar
speeds of 29.87 and 31.77 units/s. B combines the brake with suffix
retention and a different first leg. The comparison cannot isolate the
effect of braking from the route choice.

The frozen four-arrival gate failed. The run cost 66.56 s, with minima
of 2117 MiB available RAM and 6349 MiB commit headroom. Sampled HLDS peak
private memory was 115.49 MiB. No fit, policy activation, experience
write, product smoke, or deployment followed.
