# Study 32 — can a neutral scalar use a targeted read?

**Conclusion.** Not as a replacement for the existing owner-admitted reading. There
is useful raster preparation work to avoid *inside one already admitted frame*;
the current protocol/field review does not give a new cropped observation the
same identity, context or authority. Keep this as an engineering control and an
owner handoff, not a feature already available in Game X.

Source pinned to ReflexCore main
`876a17c52a0aea6b606e592926479a16480b7e88`. No Studio/controller change, no game
session, capture, physical Windows OCR, task input, tactical data, model training,
or action. All inputs are generated, generic neutral "Progress" labels and
arbitrary BGRA pixels. Zero live observations and zero outcome labels.

## Owner boundary on current main

- **Only full-frame live binding exists.** `docs/REFLEXVISION.md:25–39` and
  `src/world/visual/labels.rs:317–337,373–384,410–439,451–468`: ROW1 contains
  a 32-byte session identifier, the filter bit and one RVF1 packet. It has no
  crop origin, ROI, or durable field-selection identifier. `src/world/visual.rs:110–157,214–279`
  reads the entire declared payload, rejects same-generation geometry changes,
  requires advancing capture/sequence IDs and applies the capture age gate again
  at readback. A smaller image with the old generation is invalid; a new generation
  breaks the association. Declaring the old dimensions but writing fewer bytes
  is not an allowed optimization. A crop origin appended to ROW1 is not parsed
  as metadata (the next consumer expects RVF1). Do not reissue the same frame
  sequence as fresh work. `ui/WindowTextReader.cs:680–699,724–773,1127–1154,1198–1210`
  owns one pending task, exact reply binding, expiry, failure and Stop.
- **A privately focused recognition primitive already exists.**
  `src/world/visual/labels.rs:289–307` receives a separate crop of an already
  owned same-frame image, recognizes it with its own raster parameters, wipes
  the crop, accounts phase duration and refuses clipped/rejected results. It
  explicitly forbids carrying a crop or clipped words forward. It is not a
  public neutral ROI operation and has no independent global field identity.
  No domain-specific focused recognition internals were needed for this review.
- **Reviewed field is not a durable ROI authorization.** `ui/OracleFieldReview.cs:28–48`
  requires the full group and visible supporting words and includes original
  anchor identities and their observed spelling in each identity. `:72–87`
  binds the session, exact reader, capture instance, generation, dimensions,
  goal and the entire ordered field identity list. A changed value changes that
  identity. `ui/OracleFocus.cs:103–119,122–162` requires fresh/current presentation
  and withdraws a changed review. Existing approval of a prior visible choice
  cannot establish an unseen scalar's identity in a later frame.

## Evidence A — crop only is not full-context neutral field evidence

The actual generic native grouping path is tested, with generated labels as an
OCR test double (no recognition quality claim). `spatial.rs:75–146` withholds
duplicate or shared names among *eligible repeated fields*, `:293–336` cuts
association on geometry, gaps, prompts, partial input and significant visual
changes. A valid numeric shape alone does not establish a field.

Two full frames each contain one stable pair `Progress 4`, or each contain that
same pair plus a distant `Progress 9`. Both crops are identical in the selected
region and yield one possible stable field when falsely represented as complete
crop-space readings. Full grouping yields 1 vs 0 fields. Marking the crop
partial yields zero fields as it should. This is a counterexample to **using
read-only local recognition as a substitute for full semantic context**.

A second sequence tests an earlier unique review becoming ambiguous outside the
region later. First two full observations contain one pair; the later two add
the other pair. Native eligible-field counts are `[0,1,1,0]` versus crop-only
`[0,1,1,1]`, all selected region labels unchanged. On the first new duplicate
frame the new pair is not repeated and therefore not yet an eligible group.
The full grouping rule itself is conservative local evidence, **not proof** of
global semantic uniqueness. Unchanged pixels in the selected crop alone cannot
preserve an old global identity. Generated labels mimic hidden contextual
changes and the synthetic BGRA carrier here is constant; these are not real OCR
results or actual frame images.

## Evidence B — bounded raster preparation

The extracted exact native `labels.rs:120–171` prepares a full Gray8 plane.
The non-light path is pointwise grayscale/nearest-neighbor expansion. The
light-text path reads a local cross of original neighbors after expansion. A
plain crop introduces artificial borders and changes that filtering. On
constructed small frames with dimensions 1..8, all nonempty integer rectangles,
factors 1..3, and both light modes, **86,400** paired results showed:

- Plain light-text crop disagreed with full-plane inner slice in 35,637 of
  43,200 controls. Plain non-light crop matched all 43,200.
- Same scale, a one-native-pixel halo on each available side clipped at the
  *true frame edge*, and removal of that halo from the prepared plane produced
  exact inner Gray8 equality in all 86,400 cases. One native pixel covers the
  one-expanded-pixel stencil at each factor >=1. At the true edge both
  preparations retain the original boundary rule. This is conditional on the
  current function, complete same-frame BGRA, correct stride, unchanged filter
  and exact scale; a different filter/scale/context requires requalification.
- Example with dimension limit 4,096: full 1280x720 bright input chooses factor
  2 (3,686,400 gray samples); a 128x48 content crop plus available 1px halo yields
  130x50, 26,000 samples at fixed factor 2. Calling normal `scale()` on that
  small raster independently chooses factor 3 (58,500 samples). These are
  **plane sizes**, not measured latency or memory savings of the owner pipeline.
  Full frame transport and capture still occur in the existing contract.

Projection coordinates likewise bind to the exact raster size, scale and
local text angle (`labels.rs:39–109`). An isolated region must be projected
in its own coordinate system, rotated about its own center, rounded outward
and translated by the origin **once**; substituting the original scale or
rotation center changes rectangles. A box straddling a boundary is not wholly
supported. That conditional transform does not prove that the cropped Windows
OCR will emit the same words/angle as the full raster; layout/recognizer context
may differ even with exact preparation. No native OCR equivalence or CPU/GPU
claim was attempted.

## Smallest next operation for the existing owner

Retain Study 30 attempt ordinals, complete attempt seal, scope and exact capture /
availability time, and Study 31's single-owner/cost boundary. If the owner later
experiments with a generic **same-frame** quality follow-up, it should stay on
the existing privately borrowed frame after the current admission checks. It
may record a neutral **local hypothesis** for review if the owner defines its
meaning and lawful scope, never present the result as complete field evidence.
Use only owner-supplied scope and already reviewed neutral scalar; no
coordinate- or game-directed authority follows. Crop coordinates or selected
labels need not leave this private ephemeral path.

Unknown/refuse on loss of owner/session, generation or geometry, a retired/read
expired frame, a missing or partial reading, ambiguity/identity drift,
unconfirmed transformation or lack of current whole-context support. A small
region with no matching OCR word is **not** absence or zero. Do not infer the
state of the application outside the crop. Do not extend reading cadence, add a
poller/worker, reuse old ROI as later complete context, activate a learned policy,
or mutate the game. A general trustworthy narrower observation would need a
separate typed owner contract and an independently defined scalar, resettable
safe verification, and measured cost; none is currently in ROW1.

## Reproduction

```sh
python3 run.py /path/to/ReflexCore
```

Local Git repository must contain the pinned commit. The script checks SHA-256
of the source files, extracts exact generic label preprocessing/projection,
ROW binding, RVF1 reader, geometry gate and native spatial functions into a
temporary library, appends the local tests and runs Cargo offline. Only the
generic identity/stream carrier is mocked; no production files are edited,
and no external dependency beyond the already cached locked Serde crates.
The generated library is removed with its temporary folder. Test result:
15/15 passed (7 new, 8 existing spatial tests), including exact 650ms ±1tick
readback, truncated body, same-generation geometry, replay and new-generation
break. There are no timings from a real Windows session.
