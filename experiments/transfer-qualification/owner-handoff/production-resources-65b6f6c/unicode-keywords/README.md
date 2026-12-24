# Review candidate: bounded document-local Unicode keyword fold memo

BASE: `65b6f6cc73829d8c43834f1a9244beb88e55a288`

Only `src/file_intelligence/keywords.rs` changes. Its original SHA-256 is
`993e13cf72a9b4838caa3c81bfdaa3d4c1de987255c837b44550683babca0116`;
candidate `86f7a1d653ca027ae8e92f906d5c6a9efea280d6e2c70e48bdf8d5a9c9fa1a6c`.
Patch `6751eb125eec7e6a7cf68ecb998822a32f929224212a15546942d915123f5891`.

## Finding and change

The current keyword count path has already eliminated per-word allocation
for ordinary ASCII. Non-ASCII raw tokens still allocate on every eligible
whole-string lowercase conversion, even repeated misses. The proposed bounded
memo has 64 direct-mapped slots per document; exact raw-string equality is
required for every hit, and only matching lowercase query keys are retained.
Collisions invoke the original `str::to_lowercase()` including contextual Greek
sigma. Misses retain no allocated lowercase string. After 32 consecutive cache
misses, bypass memo for 256 non-ASCII words, then retry. No global, cross-file,
persistent, or private-data state; slot vector is allocated only after a
non-ASCII token reaches fold processing. ASCII matching code, original upfront
UTF-8/control refusal, normalized input term rules, digest over exact source
bytes, error/result serialization, and evidence ordering remain the same.
A previous ASCII byte-loop hypothesis was tested and rejected for inconsistent
performance; this candidate addresses the measured repeated Unicode allocation
problem instead.

The caller `content.rs` and every independent file identity, handle, size,
link, scope, snapshot, cancellation/deadline and post-read check are unchanged.
No browser queue, journal durability, Stop/publication, authorization, scope
read, or model behavior changes.

## Reproduce

From this directory, prepare a new scratch directory from the exact BASE or
another checkout with the same original-file digest (not already patched):

```sh
python3 prepare_harness.py --base /path/to/ReflexCore --out /new/scratch
cd /new/scratch/harness
cargo test --locked --offline
cargo build --release --locked --offline
mkdir /new/scratch/owned-files
target/release/keywords-ascii-bench /new/scratch/owned-files > results.json
```

The extraction script verifies base, patch and candidate digests and applies
the patch only in new scratch before compiling the exact two modules. Harness
dependencies match BASE's serde 1.0.229, serde_json 1.0.154 and sha2 0.10.9,
pinned by the supplied lockfile.

- 6/6 Rust tests (two originals for each module plus two candidate tests).
- 16,384 exhaustive ASCII byte-pair cases and 4,096 deterministic mixed/malformed
  byte/Unicode cases; same serialized success evidence or same error kind/text.
- Ten generated 64KiB owned files, independently reopened for each arm,
  actual bytes and output SHA verified, unchanged bytes after read. Two runs,
  same parity and allocation counts. This harness qualifies the exact
  content analysis source functions, not native Windows file identity or GUI.
- Bench 400 interleaved calls per arm/pattern, cloning the same normalized map
  as the real caller. Counts include allocation/reallocation calls and requested
  bytes for the analysis+hash only, not the physical file read or output encoding.

## Results (first run / repeat)

| Pattern | Allocations old→new | Requested bytes old→new | p50 µs first | p50 µs repeat |
|---|---:|---:|---:|---:|
| Mixed script | 5706→19 | 35914→3398 | 1025.40→655.66 | 1148.46→725.80 |
| Repeated Unicode | 8746→19 | 57321→3149 | 1977.23→1132.47 | 1390.89→842.75 |
| Unique then repeated | 8825→3760 | 57238→32444 | 1159.05→881.07 | 1145.64→871.57 |
| Unique Unicode | 7291→7292 | 58663→61223 | 1020.73→1024.88 | 897.47→908.26 |
| ASCII lowercase | 11→11 | 793→793 | 412.57→460.50 | 249.85→252.64 |
| ASCII uppercase | 12→12 | 801→801 | 486.03→509.92 | 308.81→319.89 |
| ASCII dense words | 11→11 | 545→545 | 334.48→336.95 | 342.60→348.48 |
| ASCII long words | 9→9 | 409→409 | 117.84→127.02 | 115.86→113.50 |
| ASCII punctuation | 9→9 | 409→409 | 147.22→170.73 | 151.76→188.08 |
| Late invalid control | 11→11 | 453→453 | 35.69→39.45 | 35.72→47.07 |

Repeat mixed p95 1601.26→1060.06 µs, repeated Unicode p95
2095.87→1245.22 µs; full denominators and p95 measurements in both JSON
files. The resource reduction is substantial for repeated non-ASCII text.
Unique text uses one bounded 2560-byte cache allocation, with modest
latency cost. ASCII-only punctuation and invalid-control controls had a
repeatable latency regression despite unchanged allocation counts and same
semantic path; general speedup and regression-free status must not be
claimed. Review-only proposal: owner should weigh the measured allocation
improvement against ASCII measurements and run the native content workload
before promotion. No merge, production modification, installation or activation.
