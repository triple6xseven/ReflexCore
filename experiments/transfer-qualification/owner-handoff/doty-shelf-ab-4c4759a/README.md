# Dot Y: isolated same-base Shelf preview A/B (experiment only)

This is a measurement-only handoff, not an installed runtime or a proposed new
required CI gate. Do not merge the branch-only launch workflow into main.

- A = exact main source `4c4759a50bac17a66f6dd79e4cfe92a64055e792` (tree
  `5e3f748ab141449b84e3a163a8f3a9d36340f04c`).
- B = the same source with **only** `src/batch/shelf/inventory/thumbnail.rs`
  from #406 head `fe5f9925c1ceea92a78479c08ab9a09a3a1f34c3`, blob
  `de9eaae4a1fa8a58177c74865b8e2ebe9586d726` replacing
  `d00131fb281b38d48d4fd49a9f079d35a164c999`. Expected staged tree
  `703f08e3ba35ddc1e272b949ad14a5d56dfa7bbb`.
- One ephemeral GitHub-hosted Windows 2022 runner, read-only token, no local
  user PC, no installation or deployment. Both clean, independent release
  builds finish before measuring. Same toolchain and lock, identical actual
  source hashes except the nominated file, exact binary SHA256 before/after.
- Three synthetic 3840×2160 files: opaque 4:4:4 JPEG (278213 bytes), lossless
  alpha WebP VP8L (5522 bytes), noninterlaced alpha PNG (42695 bytes).
  Output 224×126 premultiplied BGRA, independent Pillow+NumPy decoded scalar
  box reference. JPEG cross-decoder tolerance ≤2 per byte, alpha exactly 255.
  WebP/PNG lossless reference exact. Every actual A/B preview and all receipt
  fields are exact; same owner, item, revision, expiry, filesystem identities,
  shared read-only Shelf inventory. Fixture canonical LF SHA256
  `4c0394c6c5ddeac15e797c169478b1365d247aa01a5491ea50bad10f2965b993`.
  Generator is offline-only; runner does not install Pillow/NumPy.
- Four warmup and 30 measured balanced pairs **per format**, rotated case
  order, fresh processes each invocation, OS caches deliberately not flushed.
  Record process CPU-ms, launch→stdout/exit elapsed, peak working set and
  process peak commit, logical I/O read/write transfer bytes, headroom and
  paired p50/p95/deltas, order and wins/ties. Include every measurement; reject
  failure rather than omit. File source, journal and exact binary are checked
  before/after. Stale revision/foreign owner/missing item denied separately.
- Positive target ≥10% CPU median on JPEG/WebP without meaningful >5% p95
  regression where noise permits. Unchanged ordinary PNG is a **negative**
  control; significant systematic movement calls for investigation, not
  attribution to #406. Adam7, portrait and malformed codec paths covered by
  #406 CI, not timed here. Do not extrapolate to all images.
- Single native root is measured; source call path uses linked codecs and has
  no subprocess spawn, but no job-object/ETW dynamic proof. No claims for
  whole process tree, physical disk bytes, Studio rendering, GPU/VRAM, user
  Windows PC or installed runtime. Windows host availability/commit gate is
  independently sampled, never bypassed.

## Execute and verify

Portable: `python -B Test-MeasureShelfPreview.py` and
`python -B Measure-ShelfPreview.py --fixture-only` (these only verify
fixtures, references, validation and summary logic, not the native decoder).
Regeneration optionally uses `Generate-Fixture.py` with recorded
Pillow 13.0.0, NumPy 2.3.5, libjpeg 6.2 and libwebp 1.6.0; committed
fixture hashes are authoritative.

The additive workflow is explicitly restricted to one experiment branch;
existing required Windows CI is unchanged. The runner invokes
`Run-ShelfAB.py --repository . --output <fresh runner-temp directory>`.
This script refuses non-GitHub-hosted and non-Windows execution. It fetches
only pinned public source, verifies exact trees and binds the binaries and
harness with hashes; uploads only sanitized provenance and paired report.
No raw source pixels, capabilities, user paths or profiles are uploaded.

Local result as of preparation: portable 3 tests and fixture-only check pass.
Native A/B remains pending until the exact hosted workflow returns a passed
report with 180 measured samples and full parity. No product performance
claim before that. If workflow permission rejects creation/launch, do not
attempt to circumvent it; reusable experiment scripts remain available.


## First attempt and corrected fixture

The exact hosted run 51606986154 built both binaries successfully, but failed
before measurements at admission. Its sanitized artifact is
https://github.com/triple6xseven/ReflexCore/actions/runs/51606986154/artifacts/17777202551.
The fixture incorrectly expected every receipt to last 24 hours from its own
observation. Source `inventory.rs`, `View::create` and `Collection::insert`
establish a collection lease at creation and clamp each receipt to that
earlier lease. The corrected harness brackets creation and add independently,
requires the common expiry inside the creation-window plus 24 hours, checks
observation inside the add window, validates all public item fields, and
verifies the original file SHA. Distinct mocked creation/add times, overly
long/early lease, stale observation, wrong type/size, and content-change cases
now exercise the contract. The branch-only workflow runs portable tests
before building. No runtime, codec, #406 patch, fixture bytes, timing protocol,
mandatory CI or comparison baseline changed. First attempt remains a failed
measurement, with zero scored samples; retry must independently pass.

Before retry, a separate portable codec preflight compiled the exact locked
zune-jpeg 0.5.15 / zune-core 0.5.4 and image-webp 0.2.5 / byteorder-lite
0.1.0 / quick-error 2.0.1 (crate SHA256 verified against Cargo.lock), Rust
1.100.1, with the exact JPEG/WebP decode and old/new scale helpers extracted
from the pinned source. Both 4K fixtures decoded successfully. Each produced
112896 identical A/B PBGRA bytes; independent reference max absolute byte
difference JPEG 1 (limit 2), WebP 0 (exact). This is a portable correctness
preflight, not Windows file/lease/resource-admission or performance proof.
All four portable harness tests pass (including inconsistent common expiry
inside the correct creation window). No other files changed.

## Completed Windows result and targeted attribution follow-up

Run 51612398729 passed after the fixture fix, with 30 pairs per format and
180 measured fresh processes. Exact logs and artifact:
https://github.com/triple6xseven/ReflexCore/actions/runs/51612398729/artifacts/17779743173
(SHA256 `4fd47f70ad06ce178ea0e0cab333730d3e16e8eb1b0f94d6b65aeb2d0699879c`).
JPEG elapsed p50/p95 A→B 77.889/85.140→71.743/75.883 ms (30/30 paired
wins); WebP 102.291/107.699→96.334/101.212 ms (29/30); PNG control
53.509/58.806→52.843/57.772 ms. Exact pixels/receipts, source and journal
passed, peak RAM virtually unchanged, logical I/O exactly unchanged.
CPU-ms granularity was 15.625 ms; both positive paired median CPU differences
were zero, WebP p95 increased one tick. The original CPU-ms gate is therefore
partial/inconclusive, not an unconditional efficiency pass.

The follow-up preserves both frozen trees, fixture, runner scope, source and
receipt checks, and previous metrics. Collect native `QueryProcessCycleTime`
([Microsoft documentation](https://learn.microsoft.com/en-us/windows/win32/api/realtimeapiset/nf-realtimeapiset-queryprocesscycletime))
on the same retained process handle after exit; require successful nonzero
cycles as a separate unit, never convert to CPU-ms or clock frequency. Before
building, the Windows-only preflight measures a known short Python child after
its verified exit. Linux skips this platform test. The timer still ends before
resource sampling, so the added counter is not charged to process elapsed.

Add four read-only controls: actual inventory list and exact check of each
of the three admitted files. Rotate seven operations, four balanced warmups
and 30 AB/BA pairs per operation, 420 timed invocations. Every list/check reply
must exactly match the admitted state; previews retain pixel/receipt checks,
all negative selections, headroom and cleanup checks. The list includes
process launch, JSON, journal/DPAPI and reply transport. Check additionally
includes current source identity/content verification. These are comparison
controls, not pure startup timers or independently subtractable stages.
Neither an arbitrarily resident process nor a cache is justified by this
probe alone. The goal is >=10% reduction in process cycle p50 for both
positives without material cycle p95/memory regressions; unchanged PNG,
list and check controls must be stable enough to interpret. CPU-ms/wall/p95,
paired deltas and unchanged resource/functional evidence remain mandatory.
No automatic performance PASS. No code change to production runtime.
