# Third owned transactional-journal adapter (benchmark v10)

The `journal_transfer` report runs the same observation contract and
table decision engine against a third, genuinely different persistence
protocol. It uses only Rust standard-library files; no database, package
dependency, user path, production store, game or external service is
opened. In particular rusqlite is Windows-scoped in the current repository,
so this experiment does not change shared Cargo/CI configuration.

Each reset creates a private disposable directory and exclusive fixed
journal file. A prepare record contains a local reset marker and bounded
payload. The value physically exists on storage before completion, but
is not an effect result until an exact scope-bound commit record is
appended and flushed. The closure digest binds both prepare bytes and the
commit/rollback kind: flipping a rollback marker cannot make it a commit.
A separate fresh read handle validates actual bytes. It never uses the
writer's completion flag, hidden scenario outcome or successful write
return to confirm. Pending, known mismatch, corruption/unknown and
unavailable reads are distinct. Cancellation wins a tie with completion;
an already committed value may exist before a later cancellation, but the
cancelled episode cannot claim a readback it did not perform. No
same-user hostile-filesystem security or historical attestation is claimed.

The simulated scheduler has distinct wait/primary/audit times (260/340/620
ms), including temporary direct-audit unavailability, healthy/stale/
unavailable/ambiguous primary, delayed positive/negative result,
non-completion and cancellation. The policy sees only the common typed
observation, not the domain, timing table or hidden truth. Host time and
actual I/O counts are not inferred from simulated timestamps.

## Qualification

The predeclared 16 TRAIN starts are shared between the sealed target-only
scratch and the previously admitted candidate adapted to this new domain.
The legacy JSON fitter/fixture CLI remains Source/Target-only; even a real
serialized journal episode cannot mint trusted training admission. The
new domain extends the closed recipe, whose old archived v9 recipe
independently requalifies under the changed implementation.

After fitting, four frozen arms (fixed, old admitted parent, scratch,
adapted) each execute 32 distinct Journal HOLDOUT configurations (128
resets). Two prior-domain retention panels use fresh ordinals 144–159,
excluding the identical no-effect family, 14 configurations each and two
arms (56 resets). These prior-domain panels are still familiar families,
not novel games. All 200 new starts are accounted including TRAIN; no
selecting wins or changing a holdout after observing results.

A transfer signal requires changed actual decisions, at least two strict
resolution wins on distinct held-out configurations against both parent
and equal-data scratch, no resolution/confirmation losses against any
control, and no prior-domain retention loss/intervention. Same resolved
outcomes with fewer decisions are a separate cost observation, not
improved resolution; independently verified mismatch is not task success.
No candidate is activated automatically.

## Contextual one-step policy experiment (benchmark v11)

The next Journal TRAIN allocation (16–31) is collected from the actual
sealed previous candidate. Its 16 paid baseline receipts are reused in
both ordinary self-refit and a separate counterfactual study. All legal
non-Stop alternative decisions at all baseline decision sites are
executed in fresh owned resets. Each branch must match the exact prior
observation/action prefix, execute exactly one legal change and then
follow the immutable parent on the branch's actual observations.
Independent readback, not imported receipt labels, determines outcomes.

The predeclared learner groups all applicable contrasts by observable
finite context (including the 2000ms and maximum-wait legality boundaries)
and guarded parent/alternative intent. A hard verified-resolution loss,
censored contrast, sibling domination or incompatible terminal vetoes a
rule. Configurations, not forks/policy IDs, are support units. Coarse
efficiency preferences require at least three distinct strict supports,
bounded individual cost regressions, aggregate Pareto savings and stable
savings after dropping any one config. If no unique coarse rule qualifies,
disjoint exact remaining-read-budget refinements can qualify on at least
two distinct supports, with no cost regressions. Multiple qualified
siblings abstain. No domain, case ordinal, scenario timing or hidden
audit gate is a feature.

The candidate is a standalone inactive contextual overlay of the exact
frozen table. It makes at most one deviation per episode, then reverts to
the parent. Complete TRAIN replay must match an already measured baseline
or exact fork, not compose speculative actions. The finite pre-deviation
partition includes exact remaining read count; this is not a census of
all histories. The new evaluation is frozen Journal HOLDOUT 48–79, and
fresh Source/Target retention ordinals 160–175 excluding repeated
no-effect family. The ordinary control has the same TRAIN cases but fewer
acquisition resets, so no equal-acquisition-cost claim. Resolution and
efficiency remain separate, and all starts and costs are reported.

## Reconstructing the contextual skill (benchmark v12)

The benchmark exports an independently pinnable contextual recipe, not a
trusted serialized model. It includes the exact admitted table recipe and
lineage, fixed Journal TRAIN cases, physical allocation, baseline manifest,
full branch evidence and rebuilt capsule and TRAIN trajectory digests. The
outer recipe is bounded to 256 KiB. Requalification checks the pinned digest,
protocol and complete nested allocation; it re-executes only owned fixtures.
After the baseline has been observed, the **entire** legal branch inventory
must match the claimed count before any branch reset. A smaller claimed
allocation cannot truncate acquisition. The exact current recipe reproduces
96 parent starts + 16 baseline + 120 forks + 16 TRAIN trajectory replays =
248 physical starts, without adding any logical support or fit generation.
A changed implementation fingerprint is diagnostic: every actual result
must still match. The restored experimental overlay cannot be passed to the
sealed table trainer or grant any runtime authority.

A separate predeclared panel (Journal HOLDOUT 80–111, 32 distinct configs,
no overlap with prior panels or TRAIN) compares parent, original overlay and
independently rebuilt overlay on 96 fresh resets. Exact serialized arms
must match, not only outcome percentages. The archived actual export is also
replayed by a separate test process that receives recipe bytes and a pinned
SHA, never the original capsule; its reconstructed held-out corpus must match
the frozen baseline proof. The separate-process repeat is a reproducibility
check, not extra learning or an independent generalization panel. The fresh
panel measures the same controlled environment, not Game X autonomy or
lower latency. Imported recipes do not authenticate historic activity.

## Cost and transfer counterexample (benchmark v13)

The original v12 capsule and archived recipe are unchanged. A new inactive
experiment evaluates only subsets of its existing qualified rows. Because
the policy can deviate once, an early inexpensive-looking choice may prevent
an even better measured later branch. For the 16-row allocation all 65,536
masks are considered using already executed TRAIN branches; no new fit or
acquisition. Every measured outcome must be preserved, unknown/cancelled
trajectories may not change, every resolved matched case must be Pareto
non-regressive in decisions, charged reads and simulated time. Config
aliases contribute their worst savings only once. Rank lexicographically by
savings; cost ties retain the most original rules. At least two distinct
strict TRAIN wins are needed. A separate 16-case actual replay must exactly
match the predicted first branch. The candidate binds the original capsule,
evidence, fixed selection protocol, selected mask and exact trajectories.

This produces a 13-row subset: 66→62 decisions, 46→42 reads, 28,160→24,560
simulated ms on TRAIN, 12/12 previously resolved cases preserved. But fresh
Journal 112–143 (three arms, 96 resets) shows no cost advantage over the full
16-row overlay (20/32 each, parent 17/32). Prior-domain 176–191 excluding
family5 (84 starts) reveals two losses: Source179 mismatch→unavailable and
Target191 confirmed→unknown relative to the original overlay. The subset is
**not qualified**, and must not replace the full overlay. These are concrete
counterexamples to deleting apparently redundant rules based on one domain.

A separate multienvironment calibration uses only new Source and Target
TRAIN 48–63 excluding family5 (28 configs), actual parent and full original
rollouts and every legal one-step branch matching an existing row (42 forks,
98 physical acquisitions). It preserves all independently verified outcomes
of both controls and permits actual recovery of formerly unresolved episodes
without awarding cost savings for those recoveries. Unknown trajectories
must otherwise be identical. No new rows or fit authority. The same 65,536
bounded masks are ranked by distinct verified recoveries first, then matched
cost savings; require at least two distinct strict gains of either kind.

The full incumbent itself lost four verified TRAIN outcomes (two in each
older environment). Of 65,536 masks, only 640 satisfy the joint constraints.
The 15-row choice restores all four in actual TRAIN replay (44 starts); no
matched cost savings. Newly frozen Journal144–175 and retention192–207
(excluding family5; 180 starts) preserve the original outcomes and costs in
all three environments, including Journal20/32 vs parent16/32, but show no
additional recovery or speed improvement. This candidate too is explicitly
**not proven**. No retrospective holdout-dependent row selection, activation,
or transfer of historical evidence to new logical support. These results
are simulated-cost and independently observed owned-fixture outcomes, not
physical latency or general-game performance.

## Primary observation memory (benchmark v14)

A separate inactive backend wraps the exact v12 incumbent capsule. The
semantic feature is the last actual primary state/freshness: initial sample
or latest completed `Reobserve.next`. Wait and alternate-channel responses
cannot overwrite it. No elapsed-time fingerprint, family, domain, case ID,
fixture schedule or hidden result enters inference. The current observation
and immutable validated prefix are sufficient; after the first actual
incumbent deviation, the unchanged table resumes. An embedded compact UTF-8
incumbent artifact reconstructs the exact original capsule SHA without
expanding another JSON byte array; the new backend cannot be fitted as a
table parent. Imports are structural, not authority.

Reuse all 44 actual TRAIN baselines and incumbent-matching forks from v11/v13
(43 distinct configs). At each applicable old-row site compare its measured
one-shot branch with the next matching old-row branch, or baseline if none.
Contradictory verified outcomes anywhere in a configuration invalidate the
inventory. Per-config worst support, two strict distinct gains, censored or
losing branches and any negative matched cost are vetoes; a matched costly
visit cannot be hidden beside a resolution recovery. The control erases
history and groups the identical contrasts solely by incumbent row.

Two primary-history vetoes qualify, no erased veto does. Both variants are
actually replayed on all 44 TRAIN cases, proving the predicted first retained
branch exactly (88 starts, zero new acquisition). The history variant
restores four verified TRAIN outcomes (two Source, two Target); no losses
against either control on these cases. No exact same-current cross-case
history witness occurs in this actual TRAIN inventory. A separate unit test
constructs two legally validated prefixes with identical current alternate
observation and different primary readings; it proves the feature semantics,
not ecological generalization or active probing.

A fresh distinct-family panel (Journal176–207, Source/Target208–223 except5,
60 configs ×4 arms, 240 resets) observes no history-rule activation relative
to the erased/full incumbent. Journal19/32 vs parent15/32, Source4/14 and
Target6/14 vs parent4/14 reflect the incumbent, not incremental history gains.
The frozen model is not qualified for new-family transfer.

A further reserved **evaluation-only** same-family panel uses Journal32–47
and Source/Target64–79 except5 (42 distinct configs, 168 resets). The fixture
schedule calls these Train, but no such case enters fit or gate selection.
The two capsules are unchanged from the distinct-family experiment. History
restores four genuinely new verified outcomes versus the full and erased
incumbents (Source67/75, Target67/75: unavailable→confirmed), no losses against
them. It retains Journal10/14, where the parent resolves 12/14: two inherited
losses remain. Thus relative recovery is real on new same-family instances,
but strict qualification against the original parent is false. No proven
speedup, active inference, general game transfer or automatic activation.

## Positive permission rather than absence of a veto (benchmark v15)

The immutable v12 contextual and v14 negative-history capsules are preserved.
The inactive `recovery.primary-history-permission` backend has a distinct
wire identity: absence of a qualified permission, including an empty set,
returns the frozen table action. A veto capsule cannot be reinterpreted as
permission. The policy consumes the same bounded primary state/freshness
and row key, not domain identity. A new permission references explicit
strict configuration witnesses in at least two owned fixture domains;
these are structural receipts, not an external attestation or authority.
The erased-history control learns from the same evidence with the same
threshold and default-deny semantics. Both make at most one deviation.

New sealed TRAIN allocations are Journal 48–63 and Source/Target 80–95,
excluding duplicate no-effect family 5 (42 unique baseline resets). Reuse
44 original measured baselines and all applicable measured branch receipts;
measure missing legal siblings at every incumbent-matching baseline site,
including shadowed sites. All alternatives at these sites must be measured,
not all possible alternative sequences. Positive support compares the
measured retained branch against the actual frozen table baseline, not the
old negative-veto contrast; unresolved/censored, poorer verified outcome,
any matched cost regression or measured same-site sibling domination veto.
Distinct configuration support includes all visits; a strict gain cannot
launder an adverse visit. Domain is used only to count independent support,
never to choose an action. Freeze both permissions before opening a panel.
The exact whole TRAIN replay must match the earliest permitted measured
fork or the unchanged baseline and preserve independently verified outcomes
of all three existing policies. All resets, including controls, are counted.

On the fixed study there are 149 new forks, 92 reused applicable forks,
85 distinct TRAIN configs (86 cases), and 344 additional TRAIN control and
candidate resets. Only one cross-domain history permission qualifies
(original row 2, primary Pending/Stale; seven strict configs in Journal and
Source); erased history learns none. The new policy preserves all parent
TRAIN outcomes and all seven strict matched cost wins. It fixes two losses
of the negative history in Journal TRAIN, but trades other matched cost
wins for abstention. TRAIN is not generalization.

New independent novel-family panels: Journal HOLDOUT 208–239 and
Source/Target 224–239 excluding family5 (60 configs × five arms = 300
resets). The policy has no loss or gain versus the table, but loses three
Journal resolutions versus the full and v14 overlays. The latter remain
important comparators: positive admission is **not qualified as a
replacement**. A separate reserved familiar-family validation-only panel
uses Journal 64–79 and Source/Target 96–111 excluding family5 (42 configs ×
five arms = 210 resets). Despite the fixture's Train label these allocations
are never fitting data. It preserves all parent and incumbent resolutions,
recovers Journal71 from cancelled to independently confirmed compared with
table and erased permission, and has no matched cost regression versus
parent; Source/Target retain the parent 10/14 each, versus full 8/14.
This is one real resolution gain in a familiar family, not a proof of broad
transfer or speedup over the earlier overlay. Total additional resets 1045.
No activation, Game X action, or new fitting authority.

## Genuine second correction (benchmark v16)

The first-action policy is the exact immutable v14 primary-history capsule;
its broader first-action repertoire leaves actual nonterminal continuations
(v15's seven TRAIN permissions instead all resolve at the first deviation).
The new inactive `recovery.second-correction` backend binds that precise v14
parent, not a relabeled positive-permission or nested two-step capsule.
The original v12/v14/v15 inference and archive identities are unchanged.
The next decision can differ from v14 only if the entire observed prefix
matches v14's original decisions and contains exactly one actual correction
relative to the plain table. A skipped/foreign first action cannot arm the
second. After the extra deviation the same check disarms all further ones.
The first response (actual previous action pair and returned state/freshness),
current finite class and exact remaining reads are the only keys. A separate
erased control ignores the first response but enforces the same arming and
budget. No environment identity, hidden timing, future outcome or authority
is a runtime feature. Missing evidence falls back to v14.

Reuse all 86 actual v14 first-only TRAIN receipts from v15, not composed
single-fork receipts or recreated episodes from scores. New TRAIN allocations
Journal 80–95, Source/Target 112–127, excluding duplicate no-effect family5,
produce 42 actual new v14 and 42 table control resets. Across 128 cases
(127 unique effective configs), 96 actually take the first correction,
with 251 eligible subsequent sites. Freeze the complete legal non-Stop
sibling plan (cap 2048) before executing every second branch, in an actual
new owned reset with exact prefix including the first response, one extra
choice and frozen v14 continuation on the branch's own observations.
422 second forks actually run. Support groups include shadowed and adverse
visits, require at least two strict independent configurations; costs are
credited only for the same verified outcome, and any loss, censor, cost
regression or measured same-site sibling domination vetoes the rule.
Multiple qualified alternatives abstain. Full replay must equal a measured
branch or the actual first-only trajectory. All evaluated actual prefixes
are checked again for authentic first and at most one extra deviation;
contradictory verified outcomes across controls abort.

Six second rules qualify with response history versus three erased rules.
256 additional TRAIN replays preserve every verified table/v14 outcome,
restore Journal55/63/95 (cancelled→confirmed) relative to v14 and erased,
and yield 15 matched cost wins without regressions. For Journal55, the
actual first correction waits, then an alternate observation at 880 ms is
still pending. Rather than wait to 1140 ms (then cancel at 1760), the second
correction reads the alternate at 1500 ms and independently confirms.
The actual prefix is identical; this is not a predicted or composed outcome.

Novel-family evaluation-only Journal HOLDOUT240–271, Source/Target240–255
excluding family5: 60 configs × five arms (table/v14/v15/erased/second).
Resolution is identical to v14 (20/32,4/14,5/14) with four matched cost
regressions in Source/Target. No broad-transfer or speedup claim. Reserved
familiar-family validation-only Journal96–111 and Source/Target128–143
excluding family5: 42 configs × five arms, completely held apart from fit.
Two independent Journal103/111 recover cancelled→confirmed against v14 and
erased (10/14→12/14), no added resolution loss or matched cost regression
in any domain; table/v15 already resolve these cases. This is a genuine
history-dependent second-step recovery signal within familiar fixture
families, not a new task success over the plain table or a qualified
replacement. 1272 additional physical starts in total (84 controls/baselines,
422 forks, 256 TRAIN replays, 300 novel + 210 reserved evaluations). No Game X,
activation, external evidence, new training admission or third action.

## Independent challenge distributions and forgetting counterexample (v17)

New internal ChallengeTrain and ChallengeHoldout splits exercise the same
three actual owned readback adapters under independent scenario families and
crossed per-action latency profiles. The three delays are actual simulated
action costs for each configuration, not fixed properties of a domain;
training and held-out schedules use distinct profiles and eight distinct
family templates each, covering delayed correct/mismatching commits,
primary obstruction, alternate health, cancellation, no effect and read
budgets. The policy sees only observations and completed action history.
The existing legacy Train/Holdout generator, identities, public CLI and
sealed recipes are unchanged. Effective config SHA includes actual timing
parameters, not a salted suite label. The split-specific receipt issuer
rejects held-out acquisition and the ordinary sealed training verifier
still accepts only Train; raw descriptive legacy fit rejects genuine
challenge families. This is a new synthetic dynamic distribution, not a
new game or actual host latency measurement.

Before execution the challenge manifests check effective-config disjointness
against the **entire** bounded legacy generator (Journal 7340, Source and
Target 7170 distinct parameterizations each), against the entire bounded
opposite challenge split, and against each other. New TRAIN 0–15 per domain
= 48 configurations; challenge HOLDOUT 0–31 (96), further HOLDOUT 32–63 (96)
and old-family/old-novel retention (42/60) are reserved for evaluation only.
No past or new held-out receipt enters the learner.

Reuse 128 actual v14 first trajectories, 128 actual v16 controls and 422
measured second branches. Acquire 48 new first and 48 table controls, all
223 legal second forks at actual matching post-first sites, then compare
new-only versus pooled prior+same new acquisition and frozen incumbent on
400 new full TRAIN replays. The new-only/pooled learners qualify two/five
rules, but pooled forgets three earlier Journal resolutions and loses a
challenge Journal resolution relative to v16. This is a concrete negative
transfer counterexample: do not activate or evaluate the failed candidate
on held-out cases.

An additional TRAIN-only refinement uses the first completed action's
observed elapsed class (<250, 250–349, 350–499, ≥500 simulated ms), not the
adapter or hidden latency schedule. Keep the unique qualified coarse row
when sufficient; otherwise learn disjoint qualified latency bins from all
same actual contrasts. Unknown bins fall back to v14; no mixed disjoint/coarse
rows for a key or extra action beyond the already qualified second. It
learns six/nine new-only/pooled rules, using 352 further actual TRAIN replays
and no new acquisitions. Journal55/63/95 retention is restored (36/44, no
resolution losses across legacy TRAIN), but five prior matched cost wins
are lost and challenge Journal12 remains cancelled vs incumbent confirmed.
The refined candidate also fails TRAIN qualification; neither failed
candidate runs on challenge HOLDOUT32–63 or old reserved retention.

The independently frozen **table/v14/v16** diagnostic executes all 96
challenge HOLDOUT0–31 configurations in 288 starts. Table resolves 70;
v14 resolves 78 (9 gains, 1 loss paired), v16 retains those 78. Within
Source and Target, v16 performs four strictly cheaper matched resolutions
than v14 with no outcome or matched cost loss (4 fewer decisions, same
charged reads, 1090 simulated ms saved). This is a relative cost signal
for the already frozen v16 in a shifted dynamic distribution; it neither
proves a safe replacement of the original table nor improved resolution
from the newly learned candidates. Total additional 1359 starts including
all failed candidates and the baseline-only independent challenge test.
No automatic activation, Game X, accepted external evidence, new training
admission or execution authority.

## v17 performance pass (unchanged benchmark evidence)

The second-correction arming check previously recreated and revalidated every
prefix and scanned the parent policy history again. It now authenticates the
already validated v14 contextual prefix in one linear pass (first actual
correction and last real primary reading). Static current-row conditions are
checked before history work; a foreign or skipped first action still disarms
the second, after a second deviation no third is allowed, and normal
one-shot fallback semantics remain independent. Other internal policy types
retain their prior fallback. Differential tests compare the old reference
against the linear guard on arbitrary continuous legal histories, including
veto/permission empty sets and later responses. No mutable history cache.

Corpus digests validate once, then serialize into a bounded compact buffer
with the original length-prefixed SHA-256 framing. Internal arm construction
can consume a freshly validated corpus and its computed digest together;
there is no stale imported hash cache. Actual forks verify the locally
computed revision without hashing the same immutable baseline again in that
same call. Metadata IDs share the actual config computation when both case
and config are needed; no result/readback caching. The 8 MiB corpus bound,
duplicate rules, archive identity/verification and independent owned file
opens, `sync_all`, cancellation, cleanup and simulated time are unchanged.

Independent owned resets may use bounded ordered worker waves via
`REFLEXCORE_TRANSFER_WORKERS=1..4` (no global `Policy: Sync` change, only
known immutable research policies). Successful results retain exact original
ordinal/spec ordering and denominators. A failed wave is joined and aborts
the study, never returning partial evidence or retrying; up to the current
bounded wave's other started work may complete. Nested workers fall back to
serial. Default is **one worker** because the measured cloud executor has
roughly one effective CPU despite wider affinity; four workers are optional
for genuine multicore hosts. Serial vs four-worker full reports matched
byte-for-byte, and a small actual receipt regression covers memory, file,
journal and both challenge splits plus ordered error handling.

Paired debug executable runs on the same cloud, same frozen benchmark,
no parallel test/build during timing, redirecting compact JSON to disk:

| Version | Wall time (s) | User CPU (s) |
|---|---:|---:|
| a3b7d9e original, run A | 20.942 | 20.524 |
| optimized serial, run A | 14.520 | 14.034 |
| a3b7d9e original, run B | 23.374 | 22.728 |
| optimized serial, run B | 13.982 | 13.567 |
| optimized four workers | 15.453 | 15.066 |

Mean wall time 22.158→14.251s (35.7% less, 1.55× throughput); this is actual
host benchmark elapsed time, not simulated task delay, phone, Windows
latency or a new training/quality result. Both original reports were
byte-identical to each other; both optimized serial reports and the
four-worker report were byte-identical to one another. Cross-version JSON
comparison differs at exactly 12 scalar fields: issuer implementation
fingerprints and their enclosing recipe checksums. Every actual episode,
case/config/corpus/capsule ID, candidate decision, counterfactual, manifest,
metric, and start count is otherwise identical. Archived recipes still
re-execute real fixtures before admission. No successful benchmark reset
was removed. The duplicate *full benchmark* unit test was replaced by a
small typed cross-domain rejection test; every original full-report
assertion is now applied to the same actual CLI integration benchmark
result. Complete test workflows no longer need to run that full study
twice. Real independent process/archival replay tests remain unchanged.

### v17 resource pass: reuse actual control receipts and release scratch

The positive-permission study already measured the old TRAIN original and
first-history controls in earlier stages of the same benchmark. Reuse those
actual in-process immutable receipts only after checking ordered allocation,
domain, split, policy revision, full corpus digest, per-case configuration,
episode identity and outcome metadata. The 42 new configurations and both
candidate/control variants still execute independently. Its physical TRAIN
control/candidate replay counter is now 256 rather than 344, with 88 reused
actual control starts explicitly counted; the logical case denominator and
all earlier historical measurements remain unchanged. No imported receipt or
cache from a previous invocation is accepted.

Report-only arms release duplicate decision vectors after the final paired
and cost consumer; absence is distinct from an actual zero-decision episode.
Any later attempted comparison of released traces fails closed, including
intervened cases. The full serialized fork evidence is retained. The v14,
v15 and v16 temporary receipt corpora are released only after the next
dependent study; independent recipe reconstruction still executes and
verifies the entire recipe before its duplicate scratch is released.

Paired single-worker cloud debug executable runs, same frozen benchmark,
on this later host-load interval: prior 25.708 s wall / 18.947 s CPU /
27.92 MiB peak process RSS; resource pass 25.180 s wall / 17.148 s CPU /
26.43 MiB peak RSS. Observed CPU -9.5%, RSS -5.3%, wall -2.1%; single pair,
not a stable wall-time estimate or a measurement on Windows. The full JSON
comparison changed only the 12 expected implementation/recipe fingerprint
fields and the two physical replay accounting fields (344→256, +88 reuse).
All serialized episode, fork, configuration, policy, outcome and quality
evidence remained identical. No new qualification or activation.

### v17 internal compute pass: exact subset scores and corpus bytes

The frozen 16-row subset search still enumerates every admissible mask.
Precompute the original per-case admissibility, cost vector and resolution
recovery for each actual measured option once. Selecting a mask retains
first-match trajectory order, including a rejected first option (never fall
through to a later legal option). Repeated occurrences of the same row
cannot win after their first occurrence. Group minima, recovery conjunction,
mandatory rows, strict support thresholds and the tie-break remain exact.
Actual candidate replay still uses the original complete measured episode.
The differential test compares the original scoring algorithm against the
precomputed one for all 65,536 masks in both recovery modes, including
configuration aliases, invalid alternatives and shadowed rows.

CorpusV1 now emits its fixed compact two-field envelope using each validated
episode's compact bytes once, checking both episode ID and digest uniqueness
against precisely the appended bytes. The encoding test compares the full
bytes against normal typed serde serialization. Aggregate 8 MiB and per-item
bounds, field order, domain-separated length framing and rejection of
duplicate/invalid episodes remain unchanged. Validate-only callers retain one
bounded reusable episode scratch instead of the full corpus. Fixed contract
and binding comparisons no longer allocate temporary identity strings; table
cohort digest acquisition no longer validates/serializes the identical corpus
twice. No physical fixture reset or independent check was removed.

Single-worker cloud debug executable, interleaved old/new/new/old sequence
with no concurrent local test or compilation during timing:

| Version | Wall time (s) | Total CPU (s) | Process peak RSS (MiB) |
|---|---:|---:|---:|
| 99e762b old A | 31.250 | 22.605 | 26.44 |
| compute pass A | 24.246 | 16.482 | 26.57 |
| compute pass B | 24.577 | 16.752 | 26.60 |
| 99e762b old B | 28.163 | 19.237 | 26.61 |

Mean elapsed 29.707→24.412 s (17.8% less); mean CPU 20.921→16.617 s
(20.6% less). Peak RSS remained essentially unchanged. Host workload varies;
these are separate measurements from previous speed and resource passes, not
a combined speed estimate and not Windows runtime data. Both old and both
new reports were respectively byte-identical. Across revisions exactly 12
implementation/recipe fingerprint fields changed; all other serialized
evidence, decisions, policy/corpus/case IDs, quality, and physical replay
counts matched. No new qualification or activation.

### v17 validation reuse: exact borrowed corpus and capsule identities

Report-only Arm construction now consumes the actual owned episode vector
through the existing new-and-digest path rather than validating a newly
constructed corpus and then digesting/validating that same corpus again.
Explicit sparse ordinals, exact revision and fixture identity checks remain;
the ordered-worker path still executes its original actual resets. The
sparse-panel differential test compares full report bytes and hidden traces
with the former constructor, and rejects reordered ordinals, wrong revisions
and malformed episode fields. Dataset construction also avoids its duplicate
whole-corpus validation while retaining the same panel identity checks.

Table fitting binds the once-validated digest to an immutable borrow of the
actual corpus, retains the raw fixture allowlist and sealed-admission
separation, and reuses the fully loaded parent for both prior counts and the
unchanged retention comparison. The raw admission and eligible-only audit
digests are produced once at construction, not inferred from metadata.
Logical attempt keys use the same domain-separated tuple over the locally
computed exact case ID; no trust in imported evidence is added.

Each backend still validates the complete capsule envelope before parsing.
The loader reuses the exact revision derived from that immutable capsule and
the separately fully loaded parent's revision, preserving the required
backend/version, canonical artifact, support, parent hash and mode checks.
No digest flag or cache persists across calls or changes to public capsule
fields. A newly constructed capsule hashes the owned artifact exactly once;
external validation and digest still independently rehash its artifact.
No physical fixture reset, terminal verifier, replay, or training criterion
was removed.

Single-worker cloud debug executable, interleaved old/new/new/old sequence
with no concurrent local test or compilation during timing:

| Version | Wall time (s) | Total CPU (s) | Process peak RSS (MiB) |
|---|---:|---:|---:|
| 587945f old A | 25.177 | 16.990 | 26.46 |
| validation reuse A | 22.182 | 14.131 | 26.63 |
| validation reuse B | 23.093 | 14.907 | 26.54 |
| 587945f old B | 24.700 | 16.360 | 26.66 |

Mean elapsed 24.939→22.638 s (9.2% less), mean CPU 16.675→14.519 s
(12.9% less). Peak RSS essentially unchanged. These are separate paired host
measurements, not a combined speed estimate, not Windows data. Both old and
both new reports were respectively byte-identical. Across revisions exactly
12 expected implementation/recipe fingerprint fields changed; every other
serialized episode, case, policy, evidence, count and quality field matched.
No new qualification or activation.

### v17 shared evidence serialization

History, permission and second-correction variants now encode their identical
ordered immutable TRAIN inventory once within paired candidate construction.
The inference input is the same borrowed typed value as the encoded fragment;
mode-specific support/audits, protocol identity and parent revision remain
separate. History freezes both artifacts before its original independent
TRAIN replays; the serialized scratch is dropped before either replay.
Challenge new-only and pooled variants share per-cohort fragments, with
old cohorts preceding new ones and the same original presence flag.
Optional refinement rebuilds its stage-local fragments only if the original
coarse TRAIN gate fails. No serialized buffers persist across actual TRAIN
execution. None of the actual case/branch receipts is removed or replaced.

The private tuple digest hashes the original compact JSON bytes with exactly
the existing domain and body length framing (LE64), including brackets,
commas, nested array order and every individual typed element. Fragments can
only be constructed by typed serde serialization, never from imported JSON
or a supplied digest. Fragment encoders reject writes beyond 64 MiB of
encoded data; grouped challenge inventory shares that byte budget, and the
tuple total and integer arithmetic are checked before hashing. This is a byte
bound on scratch content, not a claim about allocator capacity. Generic
legacy canonical_digest is unchanged. Differential tests compare the old
typed tuple digest and the streamed digest including escaped Unicode,
duplicate and reordered elements, empty nested arrays, skipped fields,
None, invalid domains, overflow and strict fragment/aggregate byte limits.

On the fixed v17 successful benchmark, static count of elided full episode
serializations is 206 (history) + 327 (permission) + 550 (second) + 542
(challenge's two executed phase pairs) = 1,625. Both distinct evidence hashes
still consume the actual shared bytes, not a hash-of-hashes. Candidate
inference and actual replay remain independent, with identical frozen
denominators and no new qualification or activation.

Single-worker cloud debug executable runs interleaved old/new/new/old:

| Version | Wall time (s) | Total CPU (s) | Process peak RSS (MiB) |
|---|---:|---:|---:|
| 01beb3d old A | 22.105 | 15.004 | 26.77 |
| shared evidence A | 19.657 | 13.766 | 26.97 |
| shared evidence B | 22.659 | 13.960 | 26.94 |
| 01beb3d old B | 20.554 | 13.107 | 26.59 |

Mean elapsed 21.330→21.158 s, mean CPU 14.056→13.863 s. The difference
is small relative to observed run-to-run variance (no strong elapsed or RSS
improvement claim); peak RSS ranged 26.59–26.97 MiB. The structural reduction
in repeated serialization is independent of host timing. Both old and both
new reports were respectively byte-identical. Across revisions exactly 12
expected implementation/recipe fingerprint fields differed; full ordered
evidence, all actual episode/policy/corpus identities, outcomes and counts
otherwise matched. This is not a Windows or installed runtime benchmark.

### v18 TRAIN-only repair preflight: finite rule-family obstruction

After the coarse and latency retunes failed their TRAIN gate, retain all
already measured v16/v17 TRAIN controls and the complete actual v14
one-second-correction fork inventories. Group the old and refined rows by
coarse second key. Each group may be dropped, retained from v16, or replaced
by the entire qualified refined group; identical row behavior deduplicates
to the inherited choice. Enumerate all assignments up to 4096. Predict the
first permitted measured second fork on the actual frozen first-policy
trajectory, not the fork with the best future outcome. Match original
incumbent and refined runtime choices against the measured trajectories;
old actual incumbent corpus digest, ordinals, revision and original control
identity must agree. Keep the original measured episode ID in a projection,
never mint a candidate receipt. No evaluation outcome enters selection.

The fixed TRAIN inventory has 176 cases, 175 distinct configurations, nine
coarse groups, 1152 assignments (202,752 case projections). The preflight
finds 32 assignments that preserve incumbent outcomes and costs; zero
preserve every independently resolved table/first/incumbent terminal and
incumbent costs simultaneously. Zero qualify. The best incumbent-relative
assignment keeps all six old rows and adds only class189/read6 latency3.
It projects two distinct challenge matched-cost wins (Journal8 and Target9,
250 simulated ms each, same step/read counts), but inherits two verified
resolution losses against table/v14 on challenge Journal7/Source7. No
candidate is exported or promoted, no actual additional TRAIN replay, no
holdout opened for this repair family. Existing benchmark results and
artifact identities remain exactly unchanged.

Minimal obstruction: legacy Source48 has 384 individually admissible
assignments; challenge Journal7 has 768; intersection zero. The same coarse
key class42/read4, baseline Wait, first Wait→Reobserve with Pending/Fresh
response, must use incumbent option for Source48 and absent or refined
latency option for Journal7. Both have first duration in the <250 ms bin
(180 and 210 ms), but current observable pending ages are 710 and 810 ms.
The already measured Reobserve branch confirms Source48 in 4 steps, 3 reads,
890 simulated ms; it leaves Journal7 unresolved in 8 steps, 1650 ms instead
of the v14 confirmed 7-step path. Source challenge7 at 840 ms gives the
same adverse contrast. This proves an obstruction within the finite
existing rule family, not that no future representation can work. A uniform
current-observed-age feature, trained only on frozen TRAIN, is a next
hypothesis; independent qualification on a new disjoint panel remains
necessary. Timing is simulated, not host latency.

### v18 observable-current-age negative guard experiment

A private fixture-only guard tests exactly one predeclared feature family:
current observed `pending_ms / 100`, evaluated uniformly across every
measured eligible v16 second-correction site (including shadowed visits).
No hidden scenario, domain identity, future response, age offset or width
search is used. It may suppress a frozen incumbent second action and choose
the frozen v14 action; otherwise v16 is unchanged. For training, a skipped
site compares against the *next measured incumbent hit*, or the actual v14
baseline when none exists. All visits enter distinct-configuration support
with sticky adverse/censored veto. Require at least two strict configs in
two domains. The age-erased support aggregation is a structural control,
not a new executed policy. The immutable research plan/revision binds
v14/v16/table identity, full acquired cohorts, actual control digests,
support and the predeclared fresh allocation. No public backend or
executable capsule is added.

Across the existing 176 TRAIN cases, 38 eligible visits yield 10 age groups.
One group qualifies (class42/read4, Wait→Reobserve after actual
Wait→Reobserve/Pending-Fresh, current bin 8 = 800–899 ms); age-erased
aggregation qualifies zero. Three strict configs across all three domains:
challenge Journal7 and Source7 restore verified confirmations, Target15
saves one decision, two reads and 30 simulated ms on a matched confirmed
result. Full projected TRAIN has no table/first/incumbent resolution loss,
matched incumbent cost regression, unresolved drift or intervention.
The separate actual candidate replay runs all 176 TRAIN cases and matches
every measured path exactly, retaining all legacy results: 104→106
confirmed, 131→133 independently resolved, 859→855 decisions, 624→619
charged reads. Total simulated time rises 350 ms from the two restored
resolutions; matched verified savings are [1 decision,2 reads,30 ms].

Only after this gate passes, four frozen arms (table, v14, v16, guard)
execute 96 novel configurations (ChallengeHoldout64..95 in all domains,
metadata-checked disjoint from all legacy, challenge TRAIN and earlier
reservations). All 96 actual incumbent/candidate traces coincide. **Zero
guard activations**: this panel does not exercise the learned context, so
the verdict remains `not_proven`, not a portability win. Restorations
from existing controls are distinguished from novel resolutions; unmatched
unresolved traces must also stay unchanged. No tuning on this panel,
no candidate in Core, no admission. The historical v17 additional-starts
counter remains 1359; the new study independently charges 176 TRAIN +384
fresh starts = 560, combined counter 1919. A future independent coverage
panel should predeclare a broader configuration allocation without
selecting cases using hidden truth or prior outcome.

### v18 conditional crossed-clock coverage panel

The e9d545c research guard remains exactly frozen. Its broad 96-case
ChallengeHoldout had no actual activation. To measure conditional behavior
without choosing favorable terminal outcomes, reserve a separate
ChallengeCoverage evaluation-only split: all 16 previously declared
scenario templates (eight from each ChallengeTrain/ChallengeHoldout
template family), crossed with nine fixed wait/read clock combinations
Wait={310,410,510}, Reobserve={160,200,245} ms, per each of the three
physical adapters. Novel jitter is fixed per adapter/template across all
nine clock combinations, as are scenario parameters, alternate latency and
journal gate. This is crossed-duration coverage of known template forms,
not unseen-family generalization. For the observed two-read/one-wait
prefix, three clock cells have age 800,810,830 ms; this arithmetic is not
a predicted activation. All 144 effective configurations per domain must
be unique and disjoint from the entire legacy and prior challenge
universes, including reserved but unopened cases. Coverage is not admitted
as TRAIN or issued a training counterfactual receipt; old identities and
CLI fixture access remain unchanged.

Screen every frozen v16 incumbent episode (432 starts). The screen
selector uses only the validated actual prior prefix and current
pre-action observation/intent; it records every first matching applicable
guard opportunity and selects all hits plus fixed sentinel ordinals
0,37,106,143 per adapter (union once). No result, current future response,
terminal or cost is used to enroll cases; the full screen is retained
and charged, and the selection is frozen before opening candidate or
other control outcomes. The original exact incumbent screen receipt
is reused for the selected subset; the frozen table/v14/age-guard
comparators each execute an independent reset. Every selected opportunity
must reproduce the exact observable prefix and actual veto; nonhit
sentinels must remain exact incumbent traces. Report authentic-first,
second proposal, trained coarse-key and actual age activation counts,
conditional verified outcomes, restored vs new resolutions/cost and all
starts. No claims extrapolated to cases without additional comparators;
no outcome-driven extension, retraining or activation.

Actual frozen-policy result: 432 incumbent screens, 324 authentic first
prefixes, 63 incumbent second proposals, 24 opportunities with the trained
coarse key, 9 exact age-guard opportunities (three per adapter). All nine
selected activations reproduced the exact pre-action prefix and veto.
Twelve predetermined nontrigger sentinels remained identical to incumbent.
21 selected cases x three fresh comparator resets = 63 new starts, 495
total for the conditional study, 2414 combined with the historical challenge
and age experiments. The e9d545c policy SHA remains
de0d2930256776ae38eb452ae16ed546b9028429acbc7d154b59f2266904c11d.

One independently verified restoration (Source71) and three matched-cost
Pareto wins; no novel resolution beyond all controls, no verified outcome
loss, but four matched-cost regressions. Safety gate therefore fails.
Two alias groups have the exact same canonical full observable prefix
digest (not just the same age bin) and opposite measured preference:
at 800ms, Journal39 and Source39 save one read but add 65ms, while Target39
saves one decision, two reads and 180ms; at 810ms, Source71 restores an
unresolved result while Journal71/Target71 add 10ms despite reducing steps
and reads. These are actual independent selected comparison runs, identified
by original policy-salted episode IDs. No deterministic rule using only
that identical pre-action prefix can discriminate these cases; a new
observable signal or a genuinely legal information-gathering probe is
needed. This is post-evaluation diagnostic evidence, not new training or
a license to retune the guard on the evaluated cohort. No population
generalization or activation claim.

### Wire ingestion: one canonical pass (2026-12-24)

The legacy inactive `validate-corpus` and `fit` wire paths did one complete
validation/serialization pass before independently computing the exact
validated corpus digest. `fit` also checked the supplied parent envelope
before the backend loader checked it again. The new path returns only a
freshly decoded validated corpus with its digest, or the result of the
existing fitter; the decoded raw request does not escape. The 8 MiB corpus
and 9 MiB fit-envelope limits, per-episode validation, duplicate detection,
ordered canonical framing, backend/lineage checks and independent owned
admission are unchanged. Release the wire buffer before canonical encoding.

Reproduce on Linux with two `cargo build --locked --release --bin reflexcore`
binaries (base `b9b4050`, candidate this change):

```
python3 -B src/skill_transfer/fixtures/measure_wire.py /path/to/old/reflexcore /path/to/new/reflexcore
```

Rust 1.101.0, same lockfile, alternating order after one warm-up, exact stdout
bytes checked on every run. Results in the cloud on prewritten stdin files;
median wall/child CPU milliseconds, not a population-wide performance claim:

| Workload | Canonical / wire bytes | Episodes / decisions | Pairs | Wall old → new | CPU old → new |
|---|---:|---:|---:|---:|---:|
| Structural import | 7,044,965 / 7,044,965 | 180 / 23,040 | 18 | 108.76 → 67.62 | 108.10 → 67.23 |
| Owned compact import | 143,145 / 143,145 | 64 / 356 | 25 | 6.42 → 4.53 | 5.79 → 4.01 |
| Same import, whitespace padded | 143,145 / 7,044,965 | 64 / 356 | 18 | 22.55 → 19.53 | 21.25 → 18.16 |
| Owned scratch fit | 143,145 / 143,208 | 64 / 356 | 25 | 5.50 → 5.52 | 5.09 → 4.71 |

Large import report SHA-256 `f0143a6dc955de81376942290116d649da7646541650b2be62470fefe90e6ba6`;
compact/padded report `1ade8fb0b48d44d86e599ee45984bc19255fbe48217fa84b49cafe39fb55bdbf`;
fit capsule `f7eb51ca8affbe45f23933090d8167952339bdc5514a0599022bfac180b93261`
are byte-identical across old/new. Additional raw scratch and adapted capsule,
reordered-corpus and nine paired refusal controls passed (including the late
invalid record, duplicate, corrupt parent, holdout and separate wire caps).
Both versions passed the 100 module tests; candidate passed all four CLI
integration tests. Only import of the large unresolved corpus was measured,
not training on those invented labels. Whitespace-control and small-fit
wall times vary between runs; no p95 or peak-RSS improvement is claimed.
No policy behavior, new training claim, live adapter or activation is added.

### Bounded capsule decoding and inspected identity (2026-12-24)

Before this change the 64 KiB artifact limit was checked only after serde
had decoded the entire byte array. A nested parent in a 9 MiB fit envelope
could therefore request decoding of millions of bytes before rejection.
A minimum counterexample places a string after 65,537 valid bytes: the old
fit replies `invalid type: string ... expected u8`, proving it decoded past
the declared limit. The bounded visitor now refuses the first extra byte
before that string, with `transfer artifact exceeds size bound`. The
constructed-value limit, digest, backend and lineage validation remain.
The inspector also reuses the loaded backend's already validated capsule
revision instead of recomputing the canonical capsule digest.

Reproduce using the locked Linux release builds of base `b6e5a96` and this
candidate: `python3 -B src/skill_transfer/fixtures/measure_capsule.py OLD NEW`.
The seven actual exported benchmark backends (artifact sizes 5,614–40,375
bytes) produced identical `inspect-capsule` and `run-fixture` stdout in
14 positive pairs; 14 corrupted-hash pairs refused without stdout. The
separate exact 65,536-byte decode boundary and malformed nested oversized
parent are covered by tests. Native Linux: 101/101 module, 4/4 CLI tests.

Median wall/child CPU milliseconds, same compiler/lockfile and prewritten
stdin, alternating pairs after one warm-up:

| Workload | Wire bytes | Pairs | Wall old → new | CPU old → new |
|---|---:|---:|---:|---:|
| Largest valid inspect (second correction) | 133,018 | 25 | 6.22 → 4.85 | 5.99 → 4.54 |
| Base valid inspect | 18,623 | 25 | 3.35 → 3.08 | 3.10 → 2.57 |
| Oversized nested parent refusal (2,000,000 bytes) | 4,030,074 | 18 | 36.42 → 6.16 | 36.15 → 5.29 |

Both versions refuse the oversize request; this is cheaper refusal, not
successful training. All accepted output identities remain unchanged. No
extra fixture authority, policy change, live deployment, p95 or peak-RSS
claim. The measurement harness shares the prior paired wire runner.

### Shared collection limits at decode time (2026-12-24)

The corpus and decision limits were previously applied only after decoding the
full arrays. In `fit`, put a malformed object after 256 episode objects or
128 decision objects: the old parser reports the extra object's unknown field,
while the candidate reports the corresponding count limit before decoding it.
An excess element may itself be large; the shared `DeserializeSeed` refuses
at the start of that element, without decoding it or allocating a value.
Exactly-at-limit arrays still decode, and the original semantic checks (e.g.
duplicate IDs, chain order, aggregate byte caps, manifest matching) remain.
The same helper replaces the capsule-only visitor and applies the existing
limits to the legacy diagnostic events and causal manifest/attempts/events.
Diagnostic schema detection still scans the bounded JSON; only typed array
work is bounded earlier. No change to attribution, training admission, or
Game X actions is made.

Reproduce with locked release Linux builds of base `ffab94a` and this candidate:
`python3 -B src/skill_transfer/fixtures/measure_collections.py OLD NEW`.
Same compiler, alternating prewritten stdin files, median of pairs after
one warm-up. CPU and elapsed milliseconds:

| Workload | Wire bytes | Pairs | Wall old → new | CPU old → new |
|---|---:|---:|---:|---:|
| 6,000 episode refusal | 3,455,008 | 18 | 20.29 → 8.08 | 19.90 → 7.75 |
| 20,000 decision refusal | 6,069,592 | 18 | 22.64 → 5.92 | 21.80 → 5.60 |
| Valid 64-episode import | 143,145 | 25 | 6.73 → 5.67 | 5.93 → 5.25 |
| Valid 64-episode fit | 143,208 | 25 | 5.45 → 5.79 | 4.60 → 5.39 |

Both rejected requests are under the outer 9 MiB wire cap but exceed the
existing inner count limit; neither produces an artifact. Valid report and
capsule stdout are byte-identical to base. A 100-pair repeated valid-fit
control gave wall 5.66 → 5.50 ms, CPU 4.94 → 4.65 ms; a separate 18-pair
valid 7 MiB structural import gave wall 94.99 → 99.17 ms, CPU 94.32 → 97.73
ms. No general accepted-input speedup or peak-RSS gain is claimed; the
measured gain is earlier refusal, and small valid workloads vary between
runs. The seven supported backend capsules passed 14 exact positive and 14
corrupted-hash refusal pairs. Native Linux: 105/105 module + 4/4 CLI tests.

### Immutable admitted corpus: reuse the checked identity during refit (2026-12-24)

Once the owned issuer verifies actual readback and seals the eligible subset,
the old fitter performed two additional full canonical corpus passes: one
before fitting and another to compare its output corpus identity. Both
repeated per-episode validation, serialization, uniqueness and hashing.
`SealedCorpus` now owns the exact validated typed corpus and its computed
digest. Its fields are private, it has no deserializer or caller-supplied
digest, and only an immutable corpus reference can leave it. The sealed
admission path reuses its digest both before and after refitting, checking that
the audit refers to precisely that evidence. The raw JSON fitter still
validates from scratch and still cannot admit Journal or held-out data.
Independent readback, duplicate-config refusal, lineage, parent checks and
the adapted candidate's behavioral retention check are unchanged. Recipe
preflight derives the case/configuration and attempt IDs from the same
computed configuration rather than hashing it three times per case.

Native Linux locked release test `sealed_fit_matches_full_validation_in_all_three_domains`
compares the old full-validation fitter and sealed path byte-for-byte, with
and without a parent, in Source, Target and Journal (six pairs). It also
refuses tampered audit digests on both a verified and an unresolved batch.
The original archived v9 table recipe (72 actual starts) and v12 contextual
recipe (248 actual replay starts) requalify, including fresh-process controls.

Reproduce the isolated fit measurement with:
`cargo test --locked --release --bin reflexcore measure_sealed_fit -- --ignored --nocapture --test-threads=1`.
The actual owned batch has 256 Source TRAIN starts, 160 eligible unique
configurations and 772 eligible decisions; the adapted arm uses a frozen
Target parent. After sealing, 15 alternating pairs of 100 fits each, with
identical candidate bytes, yield median wall ms per fit:

| Fit and post-fit corpus identity check only | Old | New |
|---|---:|---:|
| Scratch | 4.2394 | 0.0760 |
| Adapted | 4.5415 | 0.7972 |

These timings exclude acquisition, admission sealing and the remaining
lineage accounting; they are not whole-agent or training-quality gains.
For the complete existing benchmark, compare locked release Linux builds at
base `8243195` and this candidate:
`python3 -B src/skill_transfer/fixtures/measure_admission.py OLD NEW --pairs 15`.
Single-worker, one warm-up pair, 15 alternating measured pairs. Median
whole-study wall **999.59 → 914.26 ms** (8.5% less), child CPU
**972.24 → 900.43 ms** (7.4% less). An initial three-pair control measured
902.11 → 798.03 ms wall and 882.55 → 786.05 ms CPU. All reports within a
build are byte-identical; between builds exactly twelve expected
implementation/recipe fingerprint fields change. Every measured outcome,
policy capsule, evidence/corpus/lineage identity, physical start and
qualification result is unchanged. No peak-RSS or installed Windows claim.
Linux: 106 module tests passed, one opt-in timing test separately passed,
4/4 CLI tests passed.

### Retain a validated table with its admitted capsule (2026-12-25)

The previous sealed-corpus refit still decoded the immutable parent table
twice and the newly fitted table twice during one adapted admission:
the fitter loaded the parent and checked the new table for untouched-class
retention, then the admission ledger reloaded both to check support.
Collection, behavior comparison and recipe export also decoded or hashed
the same capsule repeatedly. The owned in-process candidate now retains
an immutable fitted capsule/table pair, including the revision computed
by the actual loader. A newly fitted child is loaded once; its checked
table is reused for ledger validation and ordinary subsequent collection.
A no-final batch shares the exact same pair, but its charged attempts
and lineage are still updated separately. Identical capsule bytes do
not grant another lineage's collection rights.

The raw import still loads and validates the caller's capsule, rejects
preference overlays for imitation fit, and validates all corpus inputs.
No mutable cache, caller-selected digest, deserializer for the admitted
pair, serialized admission authority, new runtime activation or changes
to the independent verifier are introduced. Recipe replay still resets
and reissues every requested allocation and checks exact actual manifests.
Tests compare six scratch/adapted fits across Source, Target and Journal
with the raw fitter, exact capsule bytes, separately loaded table counts,
eligible IDs, digest and unchanged partition behavior. The no-final test
checks shared table identity, new ledger/lineage and refusal of a batch
issued by the previous lineage even with the identical policy. The v9
table and v12 contextual archived recipes requalify as before.

Locked native Linux release comparison against d3d55b8:
`python3 -B src/skill_transfer/fixtures/measure_admission.py OLD NEW --pairs 21`.
Single-worker, one warm-up pair and 21 alternating measured pairs. Median
whole-study wall **457.264 → 440.062 ms** (3.76% less), child CPU
**454.148 → 437.164 ms** (3.74% less). Within each arm every report byte
is identical (old SHA-256 7bbb18b2587fcda47f97a70cce7e4591651f0c840a8514716859fc0937a75cfa,
new c212fb7286e1d50f850eb69a5eef862b6c655314ee7c2e3dd41f8653652521d3).
Between arms only the twelve expected implementation and recipe fingerprint
fields differ; policy/evidence identities, verification outcomes, decisions,
physical-start counts and all qualification results are unchanged. This
is a separate paired measurement on the current host, not a comparison
of absolute times to the previous measurement. Retaining a parsed table
adds bounded in-process state alongside the capsule, and avoids repeated
validation work and the no-fit deep copy; peak RSS and Windows timing
were not measured. No policy-quality or real-world transfer gain claimed.
Native Linux 106 module tests passed (one opt-in older timing test ignored),
4/4 CLI tests passed.
