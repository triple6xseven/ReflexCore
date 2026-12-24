# Review candidate: pinned large WebP streaming verification

BASE: `65b6f6cc73829d8c43834f1a9244beb88e55a288`.

Only `src/browser_media/photo.rs` changes. Base SHA-256
`d425b8d8b0b0eaf33bbbf818b98eae97c13031cdcebb07fd0a36ec3ed34943ee`,
candidate `3dbe528dfab5a2154726f12943a72f8071b5977f9b3036844c0af5caa81366b5`,
patch `ab77f45c6aa5db6e3ca2d81c9045d467e78921984dd1003583ae0ff7f0e30b58`.

## Finding and scope

The existing caller verifies identity, exact length, SHA-256 and EOF on the
same pinned reader, rewinds it and hands that file to `check_image`. The current
WebP branch then copies all compressed bytes, up to 8MiB, into a separate
growing vector to parse RIFF extents and decode the image. This can temporarily
double the compressed buffer allocation; arbitrary allowed EXIF/ICCP/XMP
metadata need not be held in RAM a second time after the independent digest.

The proposed large-file branch (>128KiB) retains the same reader through a
bounded preflight and full real codec decode. No path or new handle is
introduced. RIFF size, chunk lengths, exact padding and the frame/canvas rules
remain checked. Every advance is bounded by the pinned file's actual end;
metadata/frame payload bytes skipped in the header pass were already read
and checked by the independent SHA witness. The actual frame must still
decode, with the original dimension check and identical memory limits.
The preflight checks Stop at entry and per chunk, followed by before/after
decode checks. No change to synchronous codec interruption guarantees.

Small files retain the bounded buffered path; after 256 stream chunks, a
single bounded read falls back to the same buffered validation, preventing
the original unsuccessful approach's seek-heavy latency on densely chunked
files. The buffered and streaming walks share one semantic chunk validator
and codec implementation. The buffered parser still checks every extent
and zero pad. The existing native JPEG and PNG branches, output bytes,
source binding, authorization, destination pin, SHA witness, queue Stop,
durability, seal/publication and post-rename recovery paths are untouched.
No change to how many file identities or digest checks are required.

Review-only low-memory candidate: use the measurement tradeoff in deciding an
explicit low-memory mode; do not promote the patch by default based on this
harness. No production modification, install, release or merge.

## Reproduction and limits

From this directory, prepare from the exact BASE or a checkout with the same
source digests. Source extraction verifies patch, base/candidate photo,
unchanged caller, and exact local-files witness hashes. It applies the patch
only in new scratch.

```sh
python3 prepare_harness.py --base /path/to/ReflexCore --out /new/scratch
cd /new/scratch/harness
cargo test --locked --offline
cargo build --release --locked --offline
mkdir /new/scratch/owned-files
target/release/webp-pinned-stream-audit /new/scratch/owned-files > results.json
```

Actual before/after `photo.rs` modules are copied without changes. The harness
uses exact native `verify_sha256` source from BASE (matches EOF, digest, rewinds,
cooperative Stop check), and the same locked codec versions (image-webp 0.2.5,
zune-jpeg 0.5.15). All files physically materialized and independently reopened
for each arm, read and hashed completely before each decode, verified same
regular-file identity and length on the local POSIX host. Native Windows
parent/handle share modes and host resource headroom are not exercised by
this harness; all generated image dimensions are below the UHD headroom gate.
Unmeasured URL/Png entry stubs fail if invoked. No browser, network, external
media, real user file or UI input.

- 6/6 Rust tests (two original tests against each module; two added tests
  covering odd pad, oversized chunk, chunk-heavy fallback validating later
  malformed input, and mid-preflight Stop).
- 288 small-file bit flips and 632 above-threshold streaming bit flips
  (RIFF, chunk header, actual compressed frame, tail, odd padding and ignored
  metadata bytes), on distinct physical fixture files with exact same result
  including failure reason. 51/288 and 209/632 respectively still accepted by
  both arms; arbitrary mutations are not assumed invalid.
- 12 small/general malformed containers and 3 streaming malformed/wrong-
  dimension fixtures rejected equally. Pre-cancel on small and large, both
  arms (4) returns the identical cancel reason.
- Positive fixtures: tiny static, two normal sized high-entropy encoded
  frames, large allowed metadata, small dense metadata and above-threshold
  dense fallback, each verified by actual decoder, same receipt, file hash
  and unchanged output bytes. Timed pairs alternate first arm.
- Allocation measurement reports peak *extra live heap* and requested bytes
  during photo verification after the witness. The separate full timer
  includes the independently reopened complete digest pass, not just decode.

## Measurements

Latest qualified run (full large mutation controls); full per-case p50/p95
and allocation details in results.json, earlier same-source measurements in
results-repeat.json.

| Fixture | Bytes | Peak extra heap old→new | Decode p50/p95 µs old→new | Full witness+decode p50 µs old→new |
|---|---:|---:|---:|---:|
| 7MiB metadata on tiny image | 7340096 | 8389875→9459 | 323.32/556.59→10.79/23.44 | 4274.38→3895.08 |
| 1280×720 high-entropy | 2764894 | 10648320→6462208 | 9774.71/28184.78→9636.55/19133.65 | 11244.53→11145.02 |
| 640×360 high-entropy | 691294 | 2664176→1623792 | 2355.39/2943.36→2379.77/2870.95 | 2728.33→2771.73 |
| Above-threshold dense fallback | 262198 | 525555→532492 | 727.64/922.37→758.34/834.16 | 878.86→902.51 |
| Small dense metadata | 65590 | 132339→132339 | 172.05/192.73→179.99/205.12 | 206.88→214.49 |
| Tiny static | 36 | 1395→1395 | 1.21/1.51→1.44/1.90 | 3.27→3.47 |

Largest metadata verification saves approximately 8MiB live heap and about
0.38ms end-to-end with the full preceding SHA unchanged. Two normal
high-entropy frames reduce peak ~39%; decoder-only/runtime timings are mixed
(in the earlier run high frame p50 9183→9275µs, normal p95 regressed).
Dense fallback and tiny inputs gain no memory and retain a modest overhead.
The original unconditional streaming experiment's negative results remain in
rejected-unconditional-stream-results.json (small input heap 1395→9459 and
dense decode p50 166→242µs). This prevents presenting selectively favorable
resource results. The patch is only a low-memory review option;
do not infer uniform speedup, native Windows qualification, or unchanged
latency for every WebP encoding.
