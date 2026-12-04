# Owned CS 1.6 approach learning

The study identity is cs16-approach-v1. The input is one selected, navigable approach inside the owned local lobby. Map identity is the launcher's exact BSP SHA-256. Session identity is independently rotated by the launcher. Each record also binds round, life, engine userid, sequence, team, tactical goal, selected route option and the behavior SHA. The optional alternative was available at selection time and has no outcome label. A map or plugin change cannot reuse a cost file for an incompatible baseline.

## Frozen hypothesis and guardrails

For one 8-second approach, compare stall time over alternate reachable routes toward the same goal. Require at least 250 ms less mean stall time and at least 10 percent less total stall time with no increase in damage or regression in realized goal completion and useful engagement. The baseline must complete at least six of twelve starts and engage in at least four. These are prospective gates. Fixture tests use synthetic numbers to exercise decisions. Real qualification requires recording the baseline metrics before selecting a candidate and the twelve condition hashes before evaluation.

Each approach observation includes time, fractional progress toward the action goal, stall duration, damage, reached and engagement flags. Utility is 0.50 * progress, plus 0.30 for reaching the goal, minus 0.45 * fraction of the full horizon stalled, minus 0.25 * damage fraction up to 100 HP. All fractions are normalized to [0,1] and utility to [-1,1]. Movement with zero progress earns no progress reward. A separate combat interruption discards the approach. Shot or round outcome are not evidence of this approach. Ordinary player movement has no demonstration role in this slice.

The v1 schema has slots for travel cost, clearance risk, exposure, prior-failure cost and objective urgency. The current native producer measures route cost, looks up the prior-failure cost and uses a fixed urgency for this goal. Its zero clearance and exposure slots are placeholders. They do not measure absence of risk. A producer that measures those features or adds availability needs a new feature identity. The selection boundary validates navigation geometry and lifecycle independently of any ranking.

Experience uses selected evidence and confidence grows with observations. The scalar MLP uses five inputs, eight tanh hidden units and 57 bounded parameters. The one-thread deterministic fit uses 300 clipped SGD steps and the first 24 matching baseline records. Four admissions allow at most 1,200 updates within the 2,000-update ceiling. An interrupted reservation still consumes its allocation. The log writer stops below 8 MiB and the fit ledger has a 64 MiB bound. A successful fit on the same frozen dataset is deduplicated. The native fit checks Windows memory headroom and has a 55-second deadline. It uses no model service.

## Separate v2 acquisition

The v1 receipts, SQLite allocations and frozen comparison remain unchanged. The 1.2 lobby records a separate approaches-v2.tsv stream. Each row binds the Dust II BSP, combined hash of the four loaded route files, exact module and lobby session, plus round, life, actor and sequence. Its selected option is a hull-checked graph attachment or the direct path. An alternative is recorded only when available. Travel distance is measured in engine units. Clearance risk, visual exposure and urgency do not have v2 fields or fabricated zero values.

The row records interruption reason, elapsed time, progress toward the selected site, sampled stall time, net health lost and the health loss applied to visible opponents during the approach. Combat avoids erasing an in-flight attempt. A route change closes the earlier attempt explicitly. Interruption rates and missing routes are reported separately from successful completion. The inspect-v2 command checks distinct in-scope rows against the actual engine log by session, round, life, userid and sequence. A useful damage witness requires positive post-damage health loss and an engine-attributed damaging attack between matching markers. Missing evidence remains unmatched. A HUD detection or damage trace alone cannot be counted as verified engagement.

Run the bounded acquisition-only practice driver with a prepared, inactive loopback server and a new private evidence directory:

~~~powershell
.\tasks\Test-CS16ApproachObservations.ps1 -AllowOwnedFixture -Server <owned-hlds.exe> -EvidenceDirectory <new-private-directory>
reflexcore cs16 learning inspect-v2 <owned-lobby-learning-dir>
~~~

The driver copies the server to a short disposable path, uses the pinned YaPB opponent and freezes 24 route positions and a disjoint 12-position panel before the first round. It sets initial positions and orders, then lets the engine move, fight and resolve objectives. It records actual engine events, resource minima and sampled server memory. The campaign uses no model fitting and does not run the withheld panel. Its budget includes setup and teardown. Evidence from its instrumented module is scoped to the exact build. It does not grant portable experience or gameplay activation.

The first acquisition pilot completed all 24 seeded starts with 34 distinct retained attempts and 32 attempts with a legal alternative. The independent inspector matched one useful damage witness, across three engine damage events. It found 20 replans and eight goal changes, no completed site reach and no attributed plant in the pilot. Only six observations remained on their approach through the horizon. Those numbers do not satisfy the evidence needed for a fit or the prospective comparison. Run time was 321.59 s including setup and teardown. Sampled minimum available host RAM was 2,320 MiB, peak server private memory was 115.09 MiB and sampled server CPU time was 9.31 s. The held-out starts remained untouched. No fit reservation, update, learned ranking or Active policy was produced.

The 1.2 lobby refuses legacy experience-active.txt markers. An actual approval path, a v2 training recipe and deterministic scorer agreement, three live comparison arms, atomic activation and rollback qualification remain open. No v2 record is silently ingested by the v1 fitter.

## Prospective v2 route study

The v2 short-approach study keeps the original eight-second episode envelope
and the 12 withheld starts from the first study. The same 24 acquisition
starts may be replayed against the repaired controller. The first decision
in each acquisition start can explore the second hull-checked graph
attachment on alternating starts, provided its path costs at most 128
engine units more. Ordinary play and evaluation never explore. Only the
first selected graph approach for each logical practice start can contribute
one fit sample. A direct path and unselected options carry no training target.

An eligible first approach has a paired start and terminal witness from one
owned session and is an arrival, an elapsed horizon, or an observed contact
horizon. Replans, goal changes, death and operator cancellation remain
measured interruptions. In-game arrival is an observed approach outcome.
An engine-attributed plant is separate objective evidence, and useful
engagement requires the independently attributed damaging attack. We require
at least 18 eligible distinct training starts for this separately scoped v2
recipe. The original v1 minimum and verdict are unchanged.

The inputs are planned travel distance, team and destination site, all
known at the branch decision. The retained scorer channels unused by this
recipe are fixed to zero and never trained as risk values. The native
runtime fits the same small deterministic MLP on observed selected actions
only. A costs the current legal route length. B adds a confidence-weighted
penalty keyed by team, site and option. C applies the bounded learned score
to B. The rule for equal costs retains the baseline attachment.

Evaluation uses the original six counterbalanced orders, twice, across
the 12 withheld starts. All arms must use the same fixture, trainer-free
settings and independent evidence boundaries. A missing terminal witness,
a changed policy identity, or an unexecuted C is incomplete. Compare B to
A and C to B. The promotion gate requires at least six arrivals and four
corroborated engagements in the comparison baseline, with no regressions
in arrivals, engagement or damage, and a stall reduction of at least
250 ms per start and 10 percent in total. Record the mean progress and
separate verified plants; training loss does not qualify a policy.

The experimental `fit-v2 <ledger-dir> <evidence-dir>` command checks the
finished acquisition, exact module and opponent, protocol and disjoint
starts before it can reserve a fit. The same SQLite lease and cumulative
ceiling apply. `export-v2-evaluation <ledger-dir> <evidence-dir> <session>`
requires the exact retained fit and writes a bounded include for an
isolated evaluation module. Its scorer is absent from ordinary builds.
The disposable practice driver accepts `-EvaluationLedger` and
`-LearningRunner` to capture the 36-A/B/C schedule using the untouched
withheld file and the exact retained fit. The measured result below records
the only execution of that schedule. There is no qualified production
activation.

The practice runner records five setup admission samples with an additional
512 MiB of available-memory and commit margin. During the run it preserves
the 1,536 MiB available-memory and 2 GiB commit floors. A phase log records
host memory separately from owned process working set, private bytes and CPU.
It preserves process group totals without window titles or command lines.
The partial report is replaced atomically. Use a single owned fixture with
no Rust compilation, resident model runner or interactive client.

The read-only `compare-v2 <ledger-dir> <evidence-dir>` path checks actual
counterbalanced arm witnesses, exact session and exported candidate
identity, chosen graph inputs and effect records. It verifies score and
tie-break readback and checks arrival geometry. It applies the existing
improvement gate to B vs A and C vs B. Missing matching outcomes are
incomplete. A pass has no side effect on the installed policy.
`record-v2-evaluation` writes only a compact, matching display assessment.
`recover-v1-status` reclassifies the one matching completed v2 fit row
to `v2_finished` after verifying retained hashes and scope. It preserves
the charged reservation, candidate and weights, and lets an older runtime
ignore the inactive v2 row while continuing to read v1 status.

One campaign and one fit admission are allowed for this pass. The local
attempt ceiling, remaining cumulative allowance, stop signal, capture
limits and host floors continue to apply. Setup and teardown count against
the game budget. Once the planned cohort is read, an insufficient sample
count leaves the holdout unopened and the current controller selected.

## First live v2 fit and held-out result

The fixed 24-start training campaign completed at
`b8489aae2ad2fc2c7393f648c82e562283d1e8f1`. Its 25 retained observations
included 19 eligible first decisions, nine arrivals, ten elapsed horizons
and six interruptions across all retained attempts. Two engine-attributed
plants were separate objective outcomes. None of the 19 eligible rows had
corroborated engagement, received damage or a measured stall. All 19 offered
a second graph option. Only three had different effective model inputs for
the two routes. The two unused scorer inputs remained fixed.

The separately admitted CPU fit at
`a4c48c7a6765a378f61f87e28119cb5a89a0266f` completed 300 updates on the 19
selected observations (41 trained parameters, 57 stored). Loss went from
0.363212 to 0.043662. The reopened weights reproduced the saved predictions.
The fit consumed 102 ms wall time, 31.25 ms process CPU and 8.76 MiB peak
process working set. Its immutable candidate is
`7b844cd94308af7548d9951728273b6eb4e7c6a1358c1630cf5a043256fee679`.

The same source executed the single withheld panel. All 36 game trials
terminated. The evaluator paired 4/12 A, 5/12 B and 7/12 C decisions with
their exact outcome. Among the remaining trials, 11 first approaches ended
by replan or goal change and nine otherwise ended approaches lacked a
two-option trace. The engine recorded nine C score traces. The learned
term changed both-option score arrays in all nine and did not reverse the
game-side ranking in any. Seven C traces had independently matched
outcomes and numerical agreement with the saved model. There were zero
verified changed choices, arrivals, engagements, damage or stall in the
paired evidence. The partial progress totals were 16,549 / 19,725 /
29,915 basis points across unmatched groups of different sizes. These
totals cannot establish an arm advantage.

Both comparisons returned `INCOMPLETE`. The promotion gate and the
historical v1 verdict remain intact, and the live controller stays
deterministic. Keep the 12 evaluation starts and this campaign's charges
immutable. Report coverage and effective feature separability before
proposing another fit. The previously frozen panel cannot become a
development or training set.

The acquisition used 331.06 s including setup and teardown with a
2,472 MiB available-RAM minimum, 7,099 MiB commit headroom and 115.14 MiB
peak server private memory. The panel used 472.13 s with 2,424 MiB minimum
available RAM, 6,909 MiB commit headroom, 115.08 MiB peak private memory and
13.55 s sampled server process CPU. The acquisition used 10.81 s sampled
server process CPU. A phase log separated the game from compilation and
inference. These server-only CPU and memory figures do not represent total
host load or isolate the exact cost of native scoring.

## Offline audit of route separability

Run `inspect-v2 <retained-acquisition-learning-dir>` on copies of the
owned fixture with the matching four seed files. A completed training
campaign includes a diagnostic `route_geometry` object. The object counts
already witnessed two-option choices and reconstructs the seed vertex IDs
without simulating engine hull checks. Heading uses the provisioned XY
position. An option at that XY has an undefined heading. Shared seed
membership describes the inputs to the graph builder. Dynamic links and
traversed trajectories require independent engine evidence.

In the 19 eligible training decisions, all 19 pairs shared a seed corridor.
Sixteen had equal rounded costs and equal effective distances before and
after normalization. The first horizontal leg differed by at least 64 units
in 13 pairs. The attachment heights differed by at least 32 units in three.
Only one pair had a defined heading delta of at least 30 degrees.
Ten pairs had an undefined heading because an attachment coincided with
the provisioned XY position. These descriptive cutoffs were applied after
the historical run. They neither select training samples nor establish
that one route yields a better outcome.

`compare-v2` also reports exclusive coverage reasons per scheduled arm.
Offline readback reproduced 4/5/7 paired outcomes. Ten first approaches
ended by replan and one by goal change. Nine otherwise ended first
approaches had no two-option trace. There was no score or identity mismatch
in the paired rows. Nine raw C records changed numeric costs and zero
changed their ordering. The old verdict remains `INCOMPLETE` in both
comparisons. The data and qualification criteria remain frozen.

The fixture previously emitted a scored choice against the next sequence
before the approach was admitted. Admission can refuse that sequence
during cooldown or other preconditions. The experimental build now records
the actual admitted attempt and uses the existing baseline route when a
scored choice has no admitted attempt. Arrival verification now requires
exactly six finite coordinates. The malformed-record and first-interruption
cases have synthetic tests. Both Pawn build variants compile. The changed
fixture has no fresh live gameplay qualification.

A useful prospective study should distinguish attachment from route
selection using a separate development set. Record legal two-option
availability at the first decision and measure the actual first-leg
movement, stalls and completion with an independent witness. An undefined
heading remains missing. Before any new campaign, require demonstrably
different legal route prefixes in an independently scoped prospective
fixture and an observable short-horizon effect. Freeze development,
training and the new counterbalanced evaluation identities separately.
Require a complete pairing contract across all 12 held-out starts per arm
before any comparison can pass. Define the objective, sample count and
absolute failure conditions before fitting. The first-leg geometry is a
candidate input, with no established effect benefit. Further live trials
and fitting require separate authorization within the existing ledger.

## Replay an asynchronous route advisor

Run `reflexcore cs16 learning replay-route-advisor <historical-ledger-dir> <evidence-dir>` on a retained v2 evaluation. The command opens the cumulative database read-only and uses the same candidate, frozen dataset, controller, map, route, schedule, engine and outcome checks as `compare-v2`. An installation with a different controller is ineligible. For historical analysis use a separate read-only copy of the original compatible baseline files and the charged ledger.

Only paired arm C decisions with a recorded choice and independent outcome enter the replay. The native decision starts with the existing empirical ranking. A single worker scores the two recorded legal options using the fitted Rust MLP. It receives the option IDs, distances, team and goal. The terminal outcome and actual choice stay with the verifier. On its first poll the caller immediately has a selection, even while the worker is busy.

The verifier then allows up to 100 ms of replay time for a reply. Only the matching candidate, session, actor, life, sequence, goal and legal options can consume that reply. A late reply leaves the current baseline in control. A candidate digest binds the stored weights, controller, map and route set. Output includes both first-poll and final choices, actual engine choice, measured worker time and wall time. These timings describe this process on the replay host. Comparing recorded choices cannot establish what would have happened after a different move. This command has no game or training output path.

### Archived Dust II replay

The Windows x64 release binary built from `84cc74b4bd7f5e4cb16813dfed42749d236320fd` reopened candidate `7b844cd94308af7548d9951728273b6eb4e7c6a1358c1630cf5a043256fee679` for archived controller `6a5db597edf5d745ad2de29984f906938b6cc404fb9f248166f1137f2a27ec7d`. Of 12 scheduled arm C trials, 9 had a recorded neural decision and 7 had an independently paired outcome. The replay used those 7 pairs once. The installed controller `14eb44b8428bbd6c7c55112ef1582bb3847199689565bf26638320a42ccc6a85` was refused at the compatibility check. Both SQLite files retained their original SHA-256.

All seven first polls returned the empirical choice immediately. All seven replies arrived before the 100 ms deadline and changed the scores. **Zero replies changed the selected route.** All seven final selections matched their recorded engine selections. In this single replay, the first poll took 2.2–10.8 µs (median 4.6 µs). The MLP calculation took 0.4–0.9 µs (median 0.5 µs). Submission through final selection took 17.2–235.9 µs (median 22.7 µs). These figures cover seven replay decisions on the reference PC. No game actions, optimizer updates or policy activations occurred.

In 16 of the 19 frozen training episodes and 2 of the 7 replayed decisions, both options had identical inputs after distance normalization. With team and goal also shared within the pair, any weights for this MLP assign both options the same neural adjustment. A prospective fit needs decision-time evidence that distinguishes real route alternatives and independently observed outcomes for the executed moves. The historical comparison remains `INCOMPLETE`.

## Obstruction recovery follow-up

A [separate development protocol](CS16-RECOVERY-DEVELOPMENT.md) compares a
native replan with retaining the remaining route. Its motor and independent
position reader are separate and its outcomes cannot enter the v1 or v2 fit.
The single [live development run](BENCHMARKS.md#owned-cs-16-obstruction-recovery-development)
completed sixteen trials and produced no distinguishable two-action attempt.
A future test needs a controlled, reversible blockage with two observed
reachable prefixes. This result retains the deterministic policy.

## Operating modes

For manual testing, start the private lobby with **Start local teammate** in
Studio and join T or CT. **F9** enables or resumes the teammate and requests
**Learn** in that same lobby. The **Learn while playing** button sends the same
mode request. Both use the owned lobby worker and the Rust session-checked
mode command. The in-game acknowledgement and the **Server** value in
Studio come from the game module. A request can be refused, and enabling
collection does not require the minimum sample count for fitting. **Learning
Off** stops collection.

The scoped directory is the configured game server's cstrike/addons/reflex-lobby/learning. The launcher writes map, session and baseline identities in the parent directory. Off disables collection. Observe records bounded engine outcomes. Learn also enables the explicit Fit action. Fit saves an inactive candidate in the CS-only SQLite ledger and exports its empirical costs for comparison. The actor ignores the earlier experience-next marker, so fitting alone cannot change behavior. Studio separates the requested setting, the server's acknowledgement and the current behavior identity. Mode availability is checked against the live session and does not require the fit threshold. During a v2 session Studio displays current collection counters. The v1 fit control is reserved for v1 evidence.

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
