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
C. State Reconciliation compares scoped expected-value predicates across
fresh UI and independent disk observations and preserves both findings.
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

World fixtures keep the NTFS directory handle returned by exclusive creation
through the first write and use the original file identity for later readback.
The temporary path components deny directory rename while the fixture lives.
Once the source is ready, ordinary sibling publication can proceed. Cleanup
removes its witnessed file and marks the matching empty directory by handle.
Unrelated contents and replaced leaves survive. Windows validation covered
an occupied name, rename refusal, independent contents, equal-byte replacement
and normal copy publication. Other fixture types retain their existing contract.

In all three profiles the UI comparison can read `expected`. Disk evidence is
independently absent, matching or the exact negative control, respectively.
`match` confirms a comparison against the prepared synthetic file. It supplies
no evidence that an action caused a save. An unrecognized readable file produces
`unknown` without exposing bytes. The CLI emits a bounded JSON batch to stdout
and stores no observation history.

The explicit `world visual-fixture` diagnostic uses the same World State
stream across separate owned WinForms and WPF processes. A fresh change in
captured geometry requests one new read. The WPF status variant uses a small
pixel sample to trigger the same read and corroborates the logical state with
UI Automation. The visual sample carries its own source and frame identities.
See [the ReflexVision fixture](REFLEXVISION.md#read-only-world-state-refresh-fixture).

Studio uses the same source, generation and age boundaries when it
rechecks the current Dev test preview. The selected camera's logical
identity and the detached surface's current frame remain separate
observations. Its presentation verdict is local to the status view. It
has no admission or replay path into the saved-text World State index or
the Skill Runtime outcome store. See [the practical capture workflow](REFLEXVISION.md#selected-window-capture).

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
refusal, or `stale` when a confirmed value or absence expires. No synthetic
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
diagnostic and never controls freshness. Direct observation reports also
advance a process-local assessment watermark: a previously accepted
frame cannot be reassessed at an earlier time or resurrect an expired fact,
and a later capture cannot be accepted at a backwards time. The raw report
checks exact profile verifier, receipt binding, paired findings, observed
presence and ordered read intervals before projecting TTLs. Contradictory
raw evidence is refused even after expiration. Independent disk evidence
can remain valid after window loss, and slow or unsuccessful UI reads
remain diagnostic; the tighter reconciliation quality budget is separate.
A restart loses the stream and the report has no import or
execution‐eligibility path. An isolated exact-source negative panel rejected
all 20 contradictory publications (ten raw counterexamples, fresh and
expired) previously admitted. Valid failed and slow readback cases and all
13 deterministic direct-stream tests passed; the live desktop case is
separate. Two five-round release samples of 20,000 repeated valid report
constructions per arm retained identical projected facts; median local
round time varied (old 216.2/173.2 ms, candidate 185.8/154.3 ms). This is
JSON construction in an extracted Linux harness, not a desktop speed claim.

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

A UI result can arrive while the fixture is still owned and then lose its window during the independent disk read. At the final ownership check both UI properties inherit the loss or ambiguity; the separately witnessed disk finding remains independent. A report request dated before this last check is rejected, not assigned an apparent age of zero.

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

Checkpoint C applies the separate State Reconciliation contract below.


## State Reconciliation

`reflexcore world reconcile [matching|mismatching|empty|unrecognized|unreadable]`
runs two read-only assessments with one isolated fixture generation. The
profile provisions the synthetic artifact before observation. The unreadable
profile keeps an exclusive read handle in the fixture supervisor, so the
independent verifier cannot open the file. All collection uses the existing
read-only UIA assertion and the existing independent verifier.

`reflexcore.world.reconciliation.v1` compares the predicate
`equals_fixture_expected`. An agreement means both sources establish the same
truth value for that predicate. Two different values can both fail the
predicate. Neither agreement nor disagreement identifies arbitrary contents
or establishes that any action caused a save.

The only evidence input is the latest frame accepted by the same process-local
entity index. Frame acceptance still checks source compatibility, session,
logical entity, generation, increasing sequence, and freshness. Private
capture tags bind the UI finding and the independent disk finding to the same
frame. A retired generation cannot establish agreement. The schema is a
diagnostic output. It provides no import or replay path.

UI and filesystem reads are sequential. The frame records when UIA was
invoked and returned, when the disk comparison started and finished, and
when the owner witness was rechecked after disk collection. Witness checks
occur before UIA, after UIA and after disk comparison. An agreeing or
disagreeing verdict requires ordered intervals with a maximum 750 ms
capture span, the same checked fixture generation, an exact verifier identity
and fresh properties. The checks establish bounded temporal coherence
for the predicate comparison. The report preserves the individual intervals.

The verdict includes the exact sequence, session, entity and generation,
source compatibility and adapters, verifier identity and version, freshness
limits, interval bounds, outcome, and reason. It keeps observed UI and disk
facts alongside the availability of each at assessment time. Missing
artifacts, unreadable artifacts, unrecognized readable bytes, expired
properties, lost ownership, and provider timeouts yield insufficient
evidence. In particular, a timeout remains distinguishable from conclusive
absence.

A conclusive absence refreshes its property's clock just as a present value
does, then expires under that property's TTL. A later failed read leaves
that last conclusive timestamp intact. Expired absence is stale, and the
original observation remains inspectable in its historical verdict. An
assessment is tied to the checked monotonic time. Reassessment uses the
current accepted frame and cannot rewrite an earlier output. Lifecycle
retirement remains terminal even when the property report that documented
the disappearance becomes stale.

The 16-slot index and 32-event history are unchanged. The latest frame
retains timing and capture tags inline. The CLI directly serializes two
diagnostic samples within 8 KiB. There is no separate verdict store,
inference, polling, admission, execution or mutation-verification authority.

Run `cargo test --locked reconcile::tests` for deterministic cases,
including identity change between reads, cross-generation mixing, timestamp
refusals, expiry, old-verdict replay, and cancellation. After a Release
build run `tasks/Test-WorldReconciliation.py` on the unlocked desktop with
`psutil` and `pywinpty`. The Windows run reads all five fixture profiles,
observes the non-atomic intervals, and stalls one owned worker to check
recovery on the next read. It also cancels one isolated job. The intraframe
owner-change case is a synthetic contract test. Passing `--baseline` runs
a paired acquisition comparison and checks the prior binary's admission
and compatible experience in a disposable root. See
[benchmarks](BENCHMARKS.md#084-state-reconciliation).

Checkpoint D consumes the current reconciled predicate through the
read-only planner input described below.


## State-Aware Planning

`reflexcore world plan` evaluates the registered `editor.derive_copy` goal
against a live matching fixture. The route is a preview of the existing
WinForms background composition. It creates a **new owned fixture** under
its separate execution contract. The observed preview artifact only
gates the proposal and is never passed to the composition as an input.

```powershell
.\target\release\reflexcore.exe world plan matching derive-copy
.\target\release\reflexcore.exe world plan matching confirm-expected
.\target\release\reflexcore.exe world plan mismatching
.\target\release\reflexcore.exe world plan empty
.\target\release\reflexcore.exe world plan unreadable
.\target\release\reflexcore.exe world plan lifecycle
```

A planner input is constructed only from the latest accepted frame in the
process-local index. It binds session, logical identity, generation, source
and verifier, exact sequence and private capture tag, evaluation time, and
the earliest required freshness deadline. Time offsets are monotonic and
relative to the index session. The frame supplies the reconciled Boolean
and current artifact presence. The goal and available workflow capabilities
come from the closed demo contract. Capability descriptions in the report
are adapter support, and independent execution grants remain a prerequisite.

The bounded goals use the following rules.

- Confirm expected returns a satisfied empty route only when fresh agreement
  establishes that the predicate is true. Agreement that both comparisons
  are false yields no compatible route for that goal.
- Derive copy requires fresh agreement that the predicate is true plus known
  presence of the owned artifact. It projects the existing four-step
  composition contract and verifies its port chain, skill IDs and versions,
  required capabilities and background adapter binding. The deterministic
  Goal planner selects the route, and the selected chain must match the
  registered contract. Preview uses unit costs for this fixed chain.
- Conflict and ambiguity block the proposal. Missing, unreadable and expired
  evidence request a fresh observation. The structured decision carries the
  reconciliation reason for a future router.

`reflexcore.world.plan.v1` reports an inspection-only result. It has no
decoder that converts it into planner input, a Goal manifest or a queue
request. No step is dispatched by the demo. The report's applicability is
evaluated against the exact frame and the earliest required TTL. A newer
sequence supersedes it, even when the new findings agree. It also expires,
becomes unavailable after loss of ownership, and is refused after
cancellation, retirement or replacement. The lifecycle demo checks these
transitions with a held prior proposal and a fresh capture after expiry.

For future pre-dispatch integration, recheck live owner and generation,
source and verifier compatibility, current sequence and reconciliation,
the deadline and workflow preconditions, and cancellation. Obtain the
independent operator approval and matching capability grants for the exact
request. The existing executor must still check the fresh execution target,
honor cancellation and obtain an independently verified terminal effect.
An applicable preview carries no execution consent.

Run `cargo test --locked planning::tests` for the deterministic
truth, scope, capability, tie-break, expiry, cancellation and replay
tests. Both-false agreement and the equal-cost branch are synthetic.
`tasks/Test-WorldPlanning.py` checks the native WinForms cases,
foreground and read-only worker requests on an unlocked Windows desktop.
The optional baseline executable checks retained admission and experience in
a disposable root. See [benchmarks](BENCHMARKS.md#084-state-aware-planning).

The next checkpoint is end-to-end World State Qualification. Qualify acquisition
through proposal on the live owned fixture, including stale, conflict, ambiguity,
replacement and cancellation refusals. Separately approve the existing owned
WinForms composition through its normal execution boundary and independently
read back the terminal artifact. Verify that the observed preview grants no
authority, the real executor owns its distinct fixture and outputs, and
historical reports cannot cross the approval or dispatch boundary.

## End-to-end qualification

The [World State qualification guide](WORLD-STATE-QUALIFICATION.md) documents
the live Windows preview, separate exact queue approval, owned composition,
recovery and independent byte readback. The fixture and report remain private
and process-local. The scope covers the registered WinForms copy workflow.

### Coherent evidence and monotonic planning checks

An accepted stream requires both its expected next sequence and a strictly
newer capture identity/time; gaps in the global capture counter are allowed.
An assessment cannot precede the accepted capture, and a valid plan
applicability query in the same index session advances its monotonic
watermark even if the answer is expired, superseded or retired. Thus a
backward-time query cannot revive an earlier plan. Cancellation, foreign
session and no-proposal refusals retain their existing priority.

The final ownership check after independent disk readback also bounds the
published UI facts. If the owned window no longer has a current witness, the
earlier UI result is replaced with the existing explicit unavailable,
ambiguous or unknown ownership refusal, not retained as a fresh Known
value. The independently observed disk fact remains independent. A Known
UI value requires a Known element in the raw capture; a Known disk finding
requires a Known artifact in the raw capture. Inconsistent pairs are
insufficient evidence with `evidence_binding_mismatch`. A newer raw
ambiguity remains explicit in the planning refusal even if an earlier
successful value has expired. TTLs, read intervals, executor permissions,
and the existing inspection-only planning authority are unchanged.

In the semantic registry, whole-utterance matching keeps the prior bounded
control-character/Unicode whitespace and lowercase rules, but normalizes
directly into one string and lowercases ASCII in place. It does not expand
the catalog, infer an operand, discard negation or admit execution.

A capture is accepted only after the recorded UI/disk read intervals and
final ownership check have finished, so an incomplete receipt cannot acquire
valid evidence merely as time advances. Incompatible verifier/receipt binding
takes precedence over ambiguity inferred from that untrusted receipt.
Tracking preserves the latest raw independent-disk blockage in the optional
`latest_disk_blockage` field even after its projected fact becomes stale;
it does not alter UI lifecycle state or refresh the confirmation timestamp.
A missing artifact remains a conclusive absence.

Visual field grouping checks uniqueness against structural candidates in the
current reading even when a changed value no longer has a repeated anchor.
A competing label or shared word can veto a confirmed field; the competing
unconfirmed value itself is not promoted, and ordinary labels remain available.
Canonical lowercase ASCII semantic requests borrow their input without allocating;
all other requests retain the same bounded normalization.

The World State producer compatibility key now also binds the files providing
fixture setup, local artifact identity/readback, task-integrity receipts and
fixture admission. This is conservative file-level source binding, not a
complete executable or platform attestation; separate WPF profile binding
is described below. Existing admission/experience implementation
files are unchanged.

### Profile-bound acquisition and assessment

An owned WinForms or WPF fixture establishes its typed source profile when
bound. The stream inherits that profile; reports derive their existing scope,
source and compatibility fields from it rather than accepting a caller's
label. Profile fingerprints have separate domain tags and source-file
manifests. WPF includes its actual visual fixture script and setup source;
WinForms includes its discovery fixture script. Shared producer changes may
invalidate both. The WPF artifact path probes presence/absence only and has
no qualified saved-text verifier; the WinForms tracking index and planner do
not accept WPF observations.

Each acquisition issues a fixed 32-byte process-local receipt binding before
the UI, disk and final ownership reads. It covers the actual profile
compatibility key, session, logical entity, generation, sequence and capture
number with length-framed identifiers. Acceptance verifies the original
source-read envelope and separately typed UI/disk receipts before updating
any tracking facts, even if a foreign receipt has the same numeric capture
ID, value and time. A report cannot assess a receipt before its final recorded
read completed. No receipt is reissued from an imported finding. This is
internal mix-up protection, not cryptographic authentication of hostile
producers, persisted identity or a permission grant. A serialized verdict can
only be built from one immutable assessment of its own evidence; an earlier
decision cannot be supplied to a current report.

For visual evidence, a logical Ready claim requires the WPF source profile,
a matching native Expected value and present element in addition to the
selected marker.
The current native predicate cannot positively verify Waiting from
Different, so that logical status is not qualified. Rendered-marker evidence
remains independent, including deliberately obscured logical states.

### Spatial correspondence and relation continuity

For larger OCR lists (at least 32 labels on both sides, bounded at 64),
reciprocal correspondence groups original exact spellings in bounded stack
arrays before measuring box overlap. The original 75% integer IoU rule,
uniqueness in both directions and current ordinal order remain unchanged.
Small lists and densely overlapping repeated words use the original early
ambiguity test; a group of indistinguishable duplicate boxes cannot provide
a reciprocal match. No strings or match cache survive a reading.

The existing reciprocal mapping also establishes a separate transient bitmask
of repeated neighbor relations. A repeated number at the same box does not
confirm a changed neighboring caption. An equally near competing predecessor
is explicitly ambiguous inside the comparison rather than mistaken for a
caption root; such a chain cannot yield a confirmed field. The old serialized
`right_of` and `fields` shapes remain unchanged. A changed value still needs
another independent reading; the correspondence is not an authoritative
control identity or a learned action.

Duplicate/backward sequence, nonpositive or non-increasing capture time,
out-of-bound capture gap, or non-increasing observation time break the local
continuity even if a future adapter bypasses the surrounding frame gate.
Skipped sequence numbers are permitted when the measured time is still
fresh. Row-motion hints require independent names; ASCII case variants of
one label cannot count as two witnesses. They remain diagnostic only.

### Retained layout integrity

Spatial comparison now checks the same RVF1 header limits and exact packed
BGRA length before sampling, bounded OCR label count/text/half-open boxes,
and valid source-local capture ordering. A malformed or replayed observation
cannot seed another comparison. A legitimate forward gap or fresh geometry
generation is distinct from a refused input.

The returned delta has a private, non-serialized retention seal: exact frame
metadata, observation/acceptance time, lighting mode and a SHA-256 digest
over the ordered label rectangles, length-framed UTF-8 text and sampled tile
values. Retaining a mismatched delta, label order, frame, mode or tile set
quarantines the history. No extra label or raster copy is kept. A correct
subsequent reading starts fresh and must be corroborated again. This is
local consistency protection, not a source signature or proof of scene truth.

The [Windows reader](../src/world/visual/labels.rs) checks
`Delta::input_valid()` before updating its temporal Study or publishing an
observed receipt. An invalid delta returns an empty `unavailable` reading,
breaks continuity through the existing gap path and leaves no layout to
reuse. Valid deltas still require a fresh frame at final readback. These
checks use the existing wire statuses for labels, counters and routes.

### Selective reobservation of semantic fields (diagnostic)

A field caption can remain structurally stable while its numeric OCR token
changes. Confirmed fields still require exactly the previous repeated-word
and repeated-edge checks; a changed numeric token does not inherit a numeric
track or its confirmation. In a valid Compared pair the optional
`pending_field_reobservations` list can now suggest which current numeric
region needs a bounded independent reread.

Each entry has current one-based `words` and `value` ordinals, a unit, the
`previous_value_ordinal` of the exact prior accepted reading identified by
`spatial.previous`, and reason `numeric_reading_changed`. The latter means
different exact OCR spelling, not necessarily different arithmetic magnitude
or actual UI state. The previous region and caption need not have been a
confirmed field. No old value text, absolute old number, persistent field ID,
new confidence score or authority is carried. Consumers must not use a prior
ordinal without the corresponding trusted previous receipt.

The candidate requires a repeated, unambiguous exact caption chain, the same
unit, reciprocal unique numeric box overlap at 75% IoU among **all** numeric
regions in both readings, and no competing caption (including a duplicate visible caption with a
missing numeric token) or shared word in either.
A numeric track reused elsewhere is not available as a donor. A globally
refused confirmed list or combined list over six fields withholds pending
hints rather than truncating. Missing values, partial/prompt/geometry/gap
boundaries, invalid retention, changed unit and ambiguous matches create
no continuity. The list is never saved in Layout; it cannot reappear across
an observation gap. On stable readings the old candidate list is never built.

This is a diagnostic first step toward selective observation. It does not
perform a reread, confirm a field or effect, train a policy, alter the Studio
review/plan path, or authorize an action. Existing consumers of
`spatial.fields` remain unchanged; empty hints are omitted from the wire.
Observationally identical screens can still conceal different underlying
controls. A later authorized consumer must bind actual readback to a fresh
receipt, cap retry costs, and demonstrate paired verification gains before
automatic use.

#### Owned synthetic verification study (test-only)

`visual::spatial::semantic_reobservation_study` pairs the same ten
predeclared synthetic display cases with two independent readback methods:
owned memory values and separately reopened small owned files with exact
field/generation/sequence records. Neither readback reads the OCR strings.
The old comparator checks all six registered fields. The selective study
checks only pending candidates when the complete known caption set is
accounted for; otherwise it falls back to all six. This adapter mapping is
test-owned, not permission to read arbitrary application fields.

Each environment executes 60 full reads versus 28 selective reads (53% fewer).
Both find 11 of the 13 independently witnessed changes; the two losses are
deliberate hidden-state aliases absent from OCR. No selective change exceeds
the full comparator on its checked fields. Missing readback remains unknown.
This **fails full-world coverage**; the selector must never label the
unprobed remainder unchanged.

A second fixed study uses the same unchanged visible layout and all six
hidden field positions crossed with six onset phases. One extra oldest
attempted field per cycle preserves bounded coverage of persistent hidden
changes without importing the hidden target. Per environment: 36 cases ×
12 cycles, 432 independent reads versus 2592 executed full-polling reads (83% fewer),
all persistent hidden changes found within five additional simulated cycles,
no false changes on these fixtures. Unsuccessful reads update attempt
fairness but never confirmation time; a failed-read control preserves
unknown/stale status and the other fields' turns.

These are controlled owned fixtures and a test-only scheduler, not native
OCR timing, global semantic identity, a proof for changes that vanish between
probes, or a policy activated in the product. A real integration needs
source-bound independent readback, freshness windows and a time/attempt
budget; the profile that owns the reader must connect it and verify native
controls. Use the paired evidence to choose a budget, not to assume a
universal polling interval.

#### Mixed visible traffic, reserved coverage and batching (test-only)

The idle 83% reduction above must not be interpreted as a mixed-load or
native desktop speed result. A further fixed panel crosses six hidden field
positions, six onset phases, three visible hint workloads (zero, one recurring,
five concurrent), and a simulated unavailable read of the hidden field for six cycles from
change onset (no real timeout wait). It executes four
arms on the same immutable test-owned memory/file source: all six individually,
a real separately reopened batched full snapshot, two-field bounded
targeted-only, and two-field bounded targeting with one oldest-attempt
coverage slot reserved **before** hint traffic. The selector never reads the
hidden index or any comparator result.

Each workload/failure combination has 36 cases × 18 cycles per provider.
Full individual polling executes 3888 field reads; the independently
reopened full batch executes 648 acquisitions of six fields each. Reserved
coverage executes 648, 774 or 1296 field reads for 0, 1 or 5 visible hints.
Targeted-only cannot discover the persistently hidden field on these
complete displays. Reserved coverage discovers it within 5, 5 or 3
additional simulated cycles, or 11, 11 or 9 when its provider is unavailable
for the initial six cycles. Failed attempts never refresh verification.
A separate pause/rebind control explicitly resets the caller's coverage and
refuses the prior generation despite equal sequence. No pre-gap result becomes current again.

Local actual file readback timings distinguish per-field calls from
batched acquisition. A three-run release sample for five visible hints had
median accumulated readback times of 11.879 ms (individual full), 1.515 ms
(batch full), and 3.175 ms (reserved). The batch can be faster even
while returning more fields. These are aggregate in-process local file
reopens of just-created files on the cloud, including parsing but excluding
provider creation/stimulus/OCR and not native UIA latency or CPU. Alternating
arm order reduces but does not remove cache bias. Prefer the actual adapter's cheaper qualified acquisition
when available; otherwise reserve coverage under saturation, do not claim
unknown observations fresh, and report deadline/budget tradeoffs. These tests
do not qualify transient hidden actions or activate the scheduler.

#### Candidate bounded readback contract (qualification-only)

The previous study's local Coverage counter accepts caller-supplied step
numbers; replaying a previous successful result at a new step can renew
freshness. A backwards freshness query also saturates to zero age. The new
isolated `reobservation_budget` candidate replaces those assumptions for
the next owned-source qualification: one in-flight plan, unique owner/session/
registration generation binding, strictly increasing dispatched sequence,
exclusive monotonic deadline, and a complete disjoint verified/unavailable
partition of the exact selected field mask. A foreign, duplicate, malformed,
future or expired receipt cannot refresh evidence. Attempts preserve fairness;
a latest failure or pending reread marks that field unknown even if it has
historical verification. Freshness uses the independent observation time,
not the time the result arrives. Even a rejected proposal advances the
trusted clock and retires an expired plan; a later backwards query cannot
revive a prior confirmation.

The adapter must create a non-reused binding and supply trustworthy monotonic
time, actual independent readback receipts and source freshness. The binding
is an opaque identity, not authentication, and a copied plan alone is not
proof of value or authority. The scheduler does not execute calls, validate
the adapter's raw observations, or guarantee a blocking call's deadline.
Costs are declared admission estimates, not measured per-call resource
usage: reserve an oldest-attempt field, fill spare addressed slots from
visible hints, and choose a qualified full batch only when its estimated
cost is no worse (or addressed work is unaffordable) and the separate field
and cost caps allow the entire registered snapshot. A one-call batch cannot
bypass the field cap. No unrequested field is read.

The new paired test uses actual reopened owned files and OCR-derived masks
for all six hidden positions and six onset phases under five competing
hints and a six-cycle simulated hidden-field outage. Both configurations of
the same file adapter execute 648 cycles: full-batch admitted at cost
one (six-field cap) uses 648 acquisitions / 3888 field reads, detects every
persistent hidden change within six extra cycles; addressed cap two uses
1296 acquisitions / 1296 field reads and maximum nine extra cycles. Counts exclude
the full comparator's additional 7776 field reads across both arms. Each
successful classification agrees with the full comparator on its selected
fields. A batch reading extra fields is not faster by definition; the
configured cost contrast is synthetic, not a native timing claim. This
module is compiled only in tests pending an authorized reader integration
and exact source-bound native qualification; there is no runtime activation.
