# Study 34 — complementary, same-owner neutral observation questions

Current main `818ffb4a6892de26c8e8aa56ca924e1db98f4fa8` (#339); inspected
generic selected-window text and reviewed-field sources, unchanged from
`876a17c52a0aea6b606e592926479a16480b7e88`. This is a read-only handoff
and offline fixture, **not an implementation in Studio**, not a Game X
session, a task outcome verifier, a learning signal, or authority to
act. Public fixtures use only neutral generated "Progress" / "Loading"
labels, numeric values and synthetic BGRA. No crop/extra poller, user
frame, controller, game input, account data or model.

## Two complementary questions are not two independent sensors

Existing owner has enough fields to test two different *necessary*
properties of one admitted reading, **without another OCR request**:

1. **Identity candidate.** Is the owner-selected neutral field still the
   eligible, repeated group belonging to the current source, reader,
   capture, generation, goal and reviewed identity? Native
   `src/world/visual/spatial.rs:75–146,293–336` emits groups and ordinals.
   The owner validates the native layout
   (`ui/WindowTextReader.cs:1063–1120`); the actual
   `OracleFieldReview.Collect` / `Same` in
   `ui/OracleFieldReview.cs:28–48,63–87` count only whole field groups
   and bind the entire ordered identity including observed spellings.
   Here QuestionIdentity calls Collect with all validated receipt labels
   to form a *structural candidate*, deliberately **not** to claim those
   labels are currently shown. The actual field admission uses the shown
   list again at the joint fence.
2. **Fresh region value and completed read.** Is the current owner read
   settled (not a pending worker), within the original capture lifetime,
   and are the selected value and support-name regions still unchanged?
   The actual generic `CanReview()` (`ui/OracleFocus.cs:103–107`) checks
   selected display mode, drawn evidence, freshness and the presentation
   owner. `ui/WindowTextReader.cs:1177–1188` compares exact pixel regions,
   preserving the initial capture deadline. `VisionFrameInfo.IsFresh`
   (`tools/ReflexVision-WindowSession.cs:71–103`) uses the established
   QPC-in-100-ns clock. This second property says nothing about the meaning
   of a digit, global field completeness or task settlement. A raw
   current numeric region can pass even during ambiguous/partial layout
   or changed identity; that is why it is insufficient alone.

Both checks reuse **the same** OCR/capture stream, not independently
random observations. Their inputs and errors can be correlated. A
normal OCR supplies candidate groups, and the same owner validates both
properties. The existing display may legitimately corroborate unchanged
pixels on a newer frame while the older reading is still fresh;
that does **not** permit joining two distinct owner receipts into one
new measurement.

## Reproduction against production checker code

`run.py` extracts and digest-pins the actual generic Rust grouping functions
and managed `ValidateLayout`, `Collect`, `Same`, `CanReview`, `Unchanged`,
`VisionFrameInfo` constructor/AgeMilliseconds/IsFresh in a temporary crate
and .NET 8 fixture. Rust produces seven neutral reading objects using real
`Layout::compare` / `retain`; C# consumes their native serialized layout,
not hand-authored anchor groups. The generated owner carrier substitutes
the native selected-window presentation check with a synthetic
`FakeSession` (capture instance, generation, active bit), and fixes
`Now100ns` so exact freshness edges can be tested. The reader object has
only the generic fields used by the extracted methods, and receives one
synthetic receipt already passed through ValidateLayout. No WinRT OCR,
physical WGC, real PID/HWND/process-birth check, protocol admission, real
user approval, WPF concurrency or Windows session is qualified by this
host test. `Join` in Witness.cs is a proposed *fixture fence*, not a shipped
implementation. It compares process-local owner/reader/reading/approval/
frame references and scoped IDs/attempt, then rechecks both facts and the
actual complete shown field group at current cutoff.

### Results

- **9/9 Rust tests** (one neutral panel plus eight upstream spatial tests).
- **24 managed scenarios, 73 assertions**. Candidate identity alone or
  fresh raw number alone never sufficed. Naive conjunction accepted 13
  paired positives, but only 3 yielded an observation with the same
  current owner/receipt/frame and final corroboration. The other 10
  positive combinations were refused by the strict joint fence.

| Example | Identity positive | Fresh-region positive | Joint observed value |
|---|---:|---:|---|
| Same admitted current frame/owner | yes | yes | 4 |
| Locally changed numeric or support-name pixels | yes | no | Unknown |
| Fresh raw value but unrelated identity, changed value or ambiguous/partial group | no | yes | Unknown |
| Distinct owner, session or generation | yes | yes | Unknown |
| New displayed frame corroborates old pixels | yes | yes | Unknown for this *atomic observation* |
| Previously positive pair expires by 1 × 100 ns before cutoff | yes | yes (earlier) | Unknown |
| Matched pair, exact 650-ms capture deadline | yes | yes | 4 in synthetic clock |
| Previously positive pair loses owner/Stop or changed pixels before cutoff | yes | yes (earlier) | Unknown |
| New admitted normal reading, its own pair | yes | yes | 4 |
| Old/new receipts mixed despite same reader/owner/session/number | yes | yes | Unknown |

All 24 receipt rows explicitly mark independent task-settlement false,
execution false and training false. This panel is finite and adversarially
chosen, not population false-positive rates, model accuracy, hardware
performance or measured savings. Even the three positive cases prove only a
neutral **observation** in the synthetic owner scope. A completed worker
read is not an independently verified task effect. The app meaning of the
neutral scalar, progress trend and actual settlement remain separate.

## Minimal handoff — existing owner, no cadence change

Use the existing normal selected window (read-only) review. Studio already
reuses one owner worker, seals one submitted measurement at a time
(`ui/WindowTextReader.cs:680–699,724–735`), validates its header and
reading (`:747–802`), and clears unavailability/expiration/Stop
(`:1127–1154,1198–1210`). Keep Study 30's dense *attempt* ordinal and
predeclared scope/cutoff, not camera sequence as an attempt count. At
`ui/OracleText.cs:576–609`, the owner obtains the admitted reading support,
tests all words against actual live pixels, and updates shown. Project
a typed pair of claims from this **one** accepted reading and exact
presentation frame: locally chosen neutral scalar identity and checked
fresh value. Bind each to the same reader instance, capture instance,
session, generation, goal, full-frame sequence and exact original capture
clock, attempt ordinal and private receipt lifetime. This does not mean
numeric visible Progress is a task result.

The strict experimental admission requires that both refer to the current
admitted frame object itself (not just equal timestamps/number), current
reader and immutable reading snapshot, matching attempt and owner review;
test the actual shown field list again. Owner must carry out the final
check synchronously on the existing owning event/serialized snapshot,
including current selection, settled worker, freshness, actual
`CanPresent` / `IsCurrentFrame` and Stop, not trust imported metadata
or carry mutable reading object refs between agents. Ref equality in the
fixture is not cryptographic proof, nor a replacement for production
source checks. Old approvals may be revoked when displayed evidence changes
(`ui/OracleFocus.cs:109–119`). A changed value also changes the existing
identity string; do not extend approval automatically. A newer unchanged
display may continue to show the old reading within its original expiry,
but should not create a new measurement by joining unrelated facts.
At any unavailable/ambiguous/mismatched/pending point issue Unknown (not
zero, not absence, not failure, not a retry or training label). Preserve
every ordinal and no raw text/images in external evidence.

If independently qualified neutral task settlement eventually exists,
it needs its own readback and matching task scope beyond OCR and must be
verified separately. The owner can test this exact pair during normal safe
observation on an explicitly selected neutral screen; no new capture,
additional OCR schedule, game movement, actuation, model promotion, or
claims of learning transfer follow.

## Commands

From this directory, with a local repo containing the pinned commit, Rust
plus cached locked Serde crates, and .NET 8 SDK:

```sh
python3 run.py /path/to/ReflexCore /path/to/dotnet-sdk --out replay
cmp proof/native.json replay/native.json
cmp proof/managed.jsonl replay/managed.jsonl
```

Checked twice, byte-identical. Native evidence digest
`be9cd9d3bd9b6d38dd7c2356e9b242f59490a1129ab9d5b53f9b3135f5e80db3`;
managed evidence digest
`3b39a3ad73a027c64adc691d8ee3bf2032949457c223c432814509577d4d89d7`.
The SDK receives only extracted neutral pure functions; no Studio or
native build is launched. The replay removes its generated build sources
on exit.
