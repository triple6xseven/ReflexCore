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
