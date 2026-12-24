# Review candidate: streamed Shelf catalog envelope verification

BASE: `b604223f92fa3badcb3fac6b9eb2aa2946b49032`.
Only `src/batch/shelf/inventory/store.rs` changes. Base SHA-256
`bcdd06f3a514447b32025e142b951d68ba340e506717221c8df59838d7b1f149`,
candidate `402ac774253680018e1fda62abf741b9c3984dbd7cdaf2eafe64e99022d9398d`,
patch `1bd531bc877ba2bc776623580891eae2ef7a66b5c00f2a832d1f213b627f81ca`.

## Finding and invariants

A catalog commit already has the DPAPI ciphertext payload (up to 4MiB minus
32). The existing write path concatenates its 32-byte checksum and payload
into another allocation, flushes it, then materializes a second complete
growing readback copy solely for byte comparison. The proposed phase writes
the exact same SHA-256 checksum and existing ciphertext separately, flushes,
rewinds the same owned staged handle and compares every required byte against
the original fixed checksum and payload slices with a fixed 32KiB stack
buffer, followed by exact EOF. A mismatch or short read fails before the
publication gate. Retry transient Interrupted at the EOF probe, matching the
existing read-to-end behavior; fragmented reads continue through read_exact.

The raw plaintext serialization is explicitly dropped once DPAPI returns its
ciphertext (no zeroization claim). No change to encryption, domain entropy,
full checksum, commit format, generation parity, state limits, stage file
identity, no-replace semantics, disposition, sync, deadline check after full
successful readback or predecessor cleanup. On failure, the same staged-file
cleanup path applies. This is not a cache or skipped integrity check.

## Reproduce

From this directory, prepare a new scratch directory from the exact BASE or
a checkout with the same original-file digest:
```sh
python3 prepare_harness.py --base /path/to/ReflexCore --out /new/scratch
cd /new/scratch/harness
cargo test --locked --offline
cargo build --release --locked --offline
mkdir /new/scratch/owned-files
target/release/shelf-envelope-audit /new/scratch/owned-files > results.json
```

Preparation verifies base, patch and candidate digests and applies only in
new scratch. The extractor wraps the exact old and new commit I/O fragments
and private error mapping around a physical File. The candidate byte
comparison helper and both source tests are copied verbatim (the wrapper
changes its visibility only to call it). The original readback-only
comparator reconstructs the original expected envelope and uses the exact
old `take/read_to_end` comparison statements. DPAPI, Windows handle sharing,
disposition and actual native publication are not emulated. Generated opaque
payloads and a fixture clock isolate the phase; no private catalog bytes
or encryption keys are used.

- 230 timed paired physical stage writes/readbacks: 460 full phase operations,
  plus 10 instrumented paired-arm resource operations. Each successful phase
  is independently reopened, same regular file identity checked on POSIX,
  SHA header, complete original opaque payload and actual EOF compared.
  Every paired size produces the same file SHA.
- 281 paired physical corrupted/truncated/extra-tail files rejected; 1 exact
  edge file accepted. 13 selected corruption boundaries, 10 truncation
  boundaries, two extra tails and 256 deterministic damaged positions.
- 3 paired fixture deadline cases (two invalid clock intervals and one valid).
  The expired phases still wrote/flushed/checked the whole file, then failed;
  the modeled caller created no final name on either failure. Previous
  committed synthetic bytes remained untouched. The valid case's final
  link used a fresh name. This is the phase/gate model, not an NTFS crash or
  actual DPAPI qualification.
- 2/2 extracted source tests, including malformed checksum/payload/EOF,
  partial 3-byte reads and transient interruption on initial read and EOF.

## Local resource results (final interrupted-read-safe candidate)

Interleaved equal source-data runs including sync_all, paired with a separate
physical readback-only timing. The allocation counter begins after payload
allocation and records extra live heap for this phase, not total process
memory, DPAPI, or the pre-existing ciphertext. The candidate uses fixed
32768-byte stack scratch plus digest.

| Payload bytes | Peak extra heap old→new | Full phase p50/p95 µs old→new | Readback-only p50 µs old→new |
|---:|---:|---:|---:|
| 64 | 224→0 | 322.40/480.80→326.12/521.09 | 0.84→0.68 |
| 4096 | 12320→0 | 310.32/493.88→332.44/591.95 | 3.74→2.71 |
| 262144 | 786464→0 | 591.35/1426.88→613.26/891.87 | 137.90→132.32 |
| 1048576 | 3145760→0 | 1566.88/2030.96→1267.91/1914.13 | 786.28→564.90 |
| 4194272 | 12582912→0 | 5351.48/8240.15→4261.68/5218.10 | 4012.69→2326.59 |

At maximum envelope size (4194304 bytes), 21 dynamic allocations/reallocations
requesting 20,971,520 bytes become zero. Peak extra heap drops by 12MiB while
retaining full byte comparison. Large full phase median decreases about 20.4%.
No decrease in actual bytes read/written; largest procfs read syscall count
23→134 due fixed scratch, write syscalls 1→2. Procfs rchar includes the
instrumentation read and is not physical storage throughput; equivalent
before/after bytes are observed. Small full phase times show mixed overhead,
so no claim of general latency improvement. `initial-eof-probe-results.json`
retains measurements of the same approach before the EOF transient-interrupt
retry hardening; final results above come from `results.json`.

Review-only owner text patch. Native Windows target and actual NTFS/DPAPI
runtime qualification remain to the owner; existing native restart/deadline
tests are unchanged. No production modification, commit, deployment or merge.
