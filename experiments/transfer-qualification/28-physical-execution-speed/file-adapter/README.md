# File adapter physical read and layout cost

Research-only generated owner-controlled file fixtures, pinned to the study16
`FileAdapter` and study24 same-session runner/independent verifier. No changes
to production runtime, data authority, learning policy, or durability contract.

## Findings

Two implementation candidates were tested on the same fixed workload, without outcome-based row filtering:

1. **Openat2 root resolution** replaces the component walk with one Linux x86_64
   `openat2` call using the kernel UAPI `RESOLVE_NO_SYMLINKS`, directory-only
   no-follow and close-on-exec flags. The existing device/inode and entire fresh
   layout checks, every leaf check, EOF read, effect and independent read
   remain. No fallback on denial or symlink errors; only ENOSYS, unsupported
   architecture or original component-walk long-path semantics. NUL bytes
   rejected before C ABI. Actual syscall available on the cloud, but median
   complete session and p95 were not improved on the usual shallow /tmp roots.
   **Do not promote this candidate by default.** Lower root-open API count is
   not an end-to-end speed improvement.
2. **Prepared immutable names/layout** computes the fixed names and expected
   set from the admitted 8–16 record schema once. It does not cache actual
   directory entries, file identities or contents. Each root walk, witness,
   fresh actual layout and every leaf operation remains.
   `PreparedLayoutFileAdapter` additionally avoids an unconditional
   bytes→bytearray→bytes copy on each read. A short read still loops, exactly
   65-byte cap/EOF query and identity checks remain; the names-only ablation
   keeps the original `_read` and retains most of the gain. Prefer the
   minimal names/layout change if adopting; neither is a production patch.

## Same physical workload

192 file cases from the study26 generator, all six orders, plus 48 preselected
stale/reread controls (1,200 paired trials per phase). Both implementations
run against distinct freshly created owned fixtures and use the exact same
measured prior, order, fault schedule and independent reader. Each candidate
run contains 2,400 timed physical sessions and 2,400 separate instrumented
sessions (4,800 counted), plus untimed warmup and prior measurements. Four
runs are reported: openat2, prepared, prepared repeat with pair order reversed,
names-only ablation. The input manifest and complete per-session receipt/audit
digest are identical across every arm and run; no content or weights included.

Measured in Linux cloud on temporary /tmp (tmpfs, shallow path). Timing
includes fixture materialization, independent checks, task operations and
cleanup. Probe and repair method times are instrumented symmetrically with
the same wrapper; API counters measured in a separate replay. `strace` was
unavailable in the sandbox; these are actual adapter-invoked Python API and
direct openat2 call counts, not a full kernel syscall trace. No timing
instrumentation in the separate API-count replay. Neither original nor
candidate fsyncs, so this is not persistent-storage/crash durability evidence.
The existing staged atomic replacement path is covered by targeted tests.

| Candidate/run | session p50 us before→after | session p95 us before→after | probe p50 us before→after | repair p50 us before→after |
|---|---:|---:|---:|---:|
| openat2 | 760.14→771.04 | 1345.03→1426.66 | 17.376→17.306 | 20.110→20.290 |
| prepared names + read copy | 733.24→664.41 | 1200.26→1085.10 | 17.666→13.540 | 20.671→16.694 |
| prepared repeat | 896.50→818.71 | 1278.21→1181.33 | 23.695→17.997 | 26.099→20.641 |
| names-only | 719.89→649.13 | 1197.73→1099.48 | 17.946→14.101 | 20.270→16.685 |

Prepared variants improve median complete session ~9–10%, median probe
~21–24%, and median repair ~18–21%. The second prepared run had slower mean
session latency (901.60→937.60 us), driven by tail variability; do not claim
universal mean throughput. The ablation does not establish a separate speed
gain from read-copy avoidance. Openat2 reduces descriptor open/close API
calls from 100,220 each to 65,892 each (48,728 original open calls + 17,164
openat2 calls), but no defensible speed gain at default path depth.

All 1,200 matched receipts and full audits equal, including 978 Verified,
72 Unknown, 78 Revoked and 72 Blocked. Each timed arm performs 8,606 logical
probes, 3,043 effect reads, 3,115 writes. Each separate counter arm checks
52,826 fresh adapter reads (1,690,432 bytes), 22,315 writes (1,428,160 bytes),
70,207 fstat, 78,256 stat, 17,164 scans; independent verifier reads 21,408
record pairs (2,740,224 bytes) in 3,504 calls. All these counts remain exact
in all variants. All prepared variants' adapter API counts are identical to
the baseline, including opens/closes.

18 test groups (9 per candidate), including actual root replacement,
symlinked ancestors pointing at same identity, leaf hardlink/symlink/FIFO
and foreign layout, direct/staged writes, post-write tamper, descriptor
close-on-exec, NUL path/denial fallback controls for openat2, every admitted
8–16 record size and injected short-read syscall traces for prepared layout.
No physical Windows qualification.

## Reproduce

From this directory, set PYTHONPATH to study16 directory for unit tests.

```sh
PYTHONDONTWRITEBYTECODE=1 PYTHONPATH=../16-goal-order-transfer \
  python -m unittest -v test_fast_file_adapter test_prepared_file_adapter
PYTHONDONTWRITEBYTECODE=1 python bench_file.py --studies .. --candidate openat2 --out OUT1.json
PYTHONDONTWRITEBYTECODE=1 python bench_file.py --studies .. --candidate prepared --out OUT2.json
PYTHONDONTWRITEBYTECODE=1 python bench_file.py --studies .. --candidate prepared --reverse-first --out OUT3.json
PYTHONDONTWRITEBYTECODE=1 python bench_file.py --studies .. --candidate names --out OUT4.json
```

Adjust `--studies` and PYTHONPATH for an extra directory level. Outputs
contain only aggregate metrics and synthetic manifest/receipt pins. All
temporary workspace materializations are removed by their owning trial.
