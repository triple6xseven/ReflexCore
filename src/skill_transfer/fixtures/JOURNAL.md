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
