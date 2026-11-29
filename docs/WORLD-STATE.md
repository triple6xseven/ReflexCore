# World State Engine

World State records bounded, timestamped observations from a named source.
Observation Foundation covers the owned, non-activating WinForms discovery
fixture. It uses the existing window observer, isolated UI Automation worker,
owned fixture script and saved-text verifier. The developer Intelligence
Bridge keeps its own source, checkpoint and evidence model.

## Checkpoints

A. Observation Foundation defines typed facts, identity, freshness and
independent fixture comparison.
B. Entity & State Tracking maintains a bounded process-local index for
appearance, temporary loss, replacement and confirmed disappearance.
C. State Reconciliation will bind conflicting observations to trusted
independent evidence and retain unknown states when evidence is insufficient.
D. State-Aware Planning will consume compatible current facts through a
separately reviewed planner input contract.
E. World State Qualification will validate coherent observations, privacy,
recovery and planner boundaries through end-to-end workflows.

These are internal 0.8.4 checkpoints.

## Inspect a synthetic fixture

Build the locked release and run from the source root on an unlocked Windows
desktop.

```powershell
.\target\release\reflexcore.exe world observe empty
.\target\release\reflexcore.exe world observe matching
.\target\release\reflexcore.exe world observe mismatching
```

Setup starts a source-pinned owned app and creates a private local NTFS scratch
folder. The optional synthetic file is prepared before observation and its path
is withheld from the fixture. The two samples then inspect only that generation.
They do not focus the target, send input, invoke the Apply button or alter the
artifact. The process and scratch folder are released at the end.

In all three profiles the UI comparison can read `expected`. Disk evidence is
independently absent, matching or the exact negative control, respectively.
`match` confirms a comparison against the prepared synthetic file. It supplies
no evidence that an action caused a save. An unrecognized readable file produces
`unknown` without exposing bytes. The CLI emits a bounded JSON batch to stdout
and stores no observation history.

## Contract

`reflexcore.world.observation.v1` identifies the schema. The envelope includes
an observation ID, process-local session, sequence, opaque logical entity
identity and generation, owned-fixture scope, source and adapter versions,
diagnostic UTC Unix milliseconds, capture duration, monotonic session offset,
age at reporting and per-property freshness limits. Its compatibility
fingerprint covers observation and verifier implementation, fixture source and
architecture. Provenance includes the synthetic setup profile and a build
source commit when supplied by the build. The process and window handles, program
paths, UI labels and values, and disk bytes are outside the serialized schema.

Each typed property carries `known` with a value, `unknown` with a
classifier, `unavailable` for a missing source, `ambiguous` for identity
refusal, or `stale` when a previously known value expires. No synthetic
zero, false or empty string substitutes for missing data. Independent disk
evidence is a separate property from UI comparison. Observed data is separated
from future inferred or predicted state.

The supervisor holds the actual child process handle and establishes a witness
on the unique owned HWND during setup. The process must remain live. Each
window read checks the current PID against that child, the generation witness,
and the existing unique-title ownership census. A foreign or ambiguous window
is refused. A reused numeric handle cannot retain a destroyed window's property.
A new fixture gets a new generation, even when it represents the same logical
entity. Retained handles protect the app/process lifetime, and a same-user
process with equivalent access to the fixture and binaries remains outside the
trust boundary.

The store accepts only the current process-local session and generation, the
next sequence and a newer capture start from its own monotonic clock. The
stream rejects captures older than five seconds. Facts age conservatively from
capture start. The defaults in milliseconds are 800 for process and window,
1600 for element presence, 1200 for compared UI value and 3000 for artifact and
disk finding. Internal settings accept 100 to 5000 milliseconds. UTC is
diagnostic and never controls freshness. A restart loses the stream and the
report has no import or execution‐eligibility path.

A command has one fixture generation, one latest frame in memory and two
reported samples in at most 8192 JSON bytes. Existing fixture setup has a ten
second budget. Each isolated worker gets a 64-node traversal budget, 650 ms
provider budget and the existing supervisor exit allowance of 1500 ms. Worker
timeouts and incomplete scans keep affected values unknown. The disk verifier
uses its existing 4096-byte limit. Scoped cancellation stops publication of the
batch. There are no background polling clocks or model calls.

ReflexVision can later contribute independently scoped capture sources with
separate provenance and freshness. The planner should consume source-compatible
observations via an explicitly qualified interface. Observation Foundation
exposes no planning, admission, verification-of-mutation or execution authority.

## Qualification

`cargo test --locked world::tests` exercises the deterministic contract.
Run the ignored `live_fixture_window_lifetime_and_independent_disk` Rust test
on an unlocked desktop for actual disappearance, generation replacement,
same-title ambiguity and fresh disk evidence. After a locked release build run
`tasks/Test-WorldObservation.py` with `psutil`. It captures the live
fixture, monitors the actual read-only worker request, stalls one owned worker,
and applies isolated cancellation to a second command. With `--baseline`,
it also exercises an admission made by the previous binary and reopened by the
candidate. Test decisions stay in disposable roots.


## Entity and State Tracking

Run `reflexcore world track` on an unlocked Windows desktop. The demonstration
opens fixtures sequentially. The index holds several logical entities, while
the existing unique-title ownership check still allows only one live fixture of
this class. It observes one entity twice, reads its value after freshness
expires, refreshes it, confirms disappearance, replaces its generation, and
then tracks a second logical entity. Fixture creation and teardown belong to
the demonstration setup. Each acquisition uses the existing read-only UIA
assertion and independent disk verifier.

`reflexcore.world.tracking.v1` is a bounded inspection report. Entries carry
opaque logical and generation IDs, a generation ordinal, the last accepted
sequence, time, typed facts and the latest blockage reason. Each logical ID
retains its slot for the life of the process. A fresh generation may replace a
confirmed disappearance and begins without facts. The supervisor issues
generation identities internally. A late frame cannot register or revive a
generation. There is no persisted index or report import.

- Only the current process-local session, trusted source compatibility key
  and current generation can update a slot. Checkpoint A's sequence, capture
  order and age checks apply per generation. Query time and application time
  are monotonic across the index.
- A held process exit or destroyed window confirms disappearance. Timeout,
  incomplete reads and ambiguous ownership cause temporary observation loss.
  The lifecycle state records the last accepted ownership observation, and
  property freshness is evaluated independently when queried.
- An unknown or ambiguous value holds onto the previous successful timestamp
  without exposing its previous value. Expiration remains stale across further
  failed samples. A fresh observed value or a conclusive unavailable result
  refreshes that property. Reading the clock alone does not create a history
  event. The latest provider blockage remains available in a separate field.
- History records appearance, property changes, temporary loss, recovery,
  disappearance and replacement. The property list compares effective facts at
  the update time. UI and disk remain separate properties.
- The index holds 16 logical slots and a 32-record transition ring. It refuses
  excess entities before fixture setup and evicts only the oldest history
  record on overflow. It retains one frame per slot and directly serializes
  the retained views to a report capped at 24 KiB. There is no database or
  background task.

Run `cargo test --locked tracking::tests` for deterministic transition,
capacity, session and stale-frame checks. On an unlocked Windows desktop run
`cargo test --locked live_ambiguity_does_not_retire_generation -- --ignored`
for the same-title ownership refusal. After a locked Release build run
`tasks/Test-WorldTracking.py` with the existing `psutil` and `pywinpty`
environment. It inspects real worker requests, stalls one owned worker to
test loss and recovery, and exercises scoped cancellation. The optional
`--baseline` argument verifies that prior controlled admission and compatible
experience survive the change in a disposable root.

`cargo test --locked --release benchmark_bounded_index -- --ignored --nocapture`
measures update and query costs for 1, 4 and 16 synthetic entries with the
same implementation used by the live demo. See [BENCHMARKS](BENCHMARKS.md)
for sample sizes and observed costs.

The next checkpoint is State Reconciliation. Define a typed verdict for
agreement, disagreement and insufficient evidence within one source,
entity generation and capture window. Bind each verdict to its exact
observations and the separate disk evidence.
