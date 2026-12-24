# Prepare UI Automation request selectors; compare common UTF-16 strings without Rust allocations

Base: `65b6f6cc73829d8c43834f1a9244beb88e55a288`. Owner candidate, not integrated or installed. Target only `src/uia_actions.rs`. Patch SHA-256 `02ee5aa077a13dd55966e5a0e91e2f5a80e1768c2ae2616c39184f712b5c1dc0`.

## Why

Every scanned UIA element currently converts provider BSTRs to owned Rust strings and repeatedly lowercases both the provider string and the unchanged requested name/type. The candidate prepares the immutable request once per scan. ASCII requests are borrowed; non-ASCII request text is lowered once with the same full-string Unicode operation. Exact automation IDs compare the same lossy UTF-16 scalar sequence as BSTR Display, including isolated surrogates becoming U+FFFD. ASCII provider names/types compare lowercase bytes directly; if any provider unit is non-ASCII, the full UTF-16 lossy decode and full-string Unicode lowercasing remain. For borrowed ASCII request strings only, lowercase the requested ASCII bytes during comparison so the same exact equality holds even with Unicode-to-ASCII lowercase mappings. No locale, approximate matching, normalization or Unicode case-fold substitution is introduced.

All live provider reads remain fresh; path → ID → name → kind checks, property short-circuit order, provider-error refusal, ambiguity/uniqueness logic, tree traversal, node/deadline budgets, foreground/owner checks, mutation permission, Stop, output privacy, independent effect verification and reports are unchanged. `extract.py` proves that restoring only the matcher and one setup/call change reproduces the exact original source text. The existing source-bound admission compatibility rules still apply after building a changed UIA binary.

## Qualification

Run `bash qualify.sh /path/to/ReflexCore` with the exact base commit and locked Rust dependencies available. The runner extracts exact original and candidate matcher functions from Git in isolated scratch with a small deterministic provider shim. The shim returns borrowed UTF-16 arrays and implements the exact `windows-strings 0.5.1` BSTR/Decode Display behavior (char::decode_utf16 and U+FFFD on error); it records ordered property calls and injected errors. No native COM, real screen, input or external account is contacted.

- 90,464 paired Boolean and ordered getter-call comparisons across malformed request fields, missing selectors, all eight provider error subsets, direct path mismatch, mixed case, contextual Greek final sigma, dotted I, Kelvin sign (Unicode-to-ASCII lowercase), Cyrillic, astral characters, embedded NUL, isolated high/low surrogates, explicit U+FFFD and 8,192 randomized wide strings. Same prepared selector rechecks a changed live provider value without caching the result.
- 20 workload configurations, 65 alternating samples per configuration, three separate runs; equal hit counts and ordered getter-trace fingerprints in every pair. Allocation-call counts, cumulative requested bytes and peak additional live heap match exactly across all three runs. Dependency lock versions match base.
- Timings measure only the extracted local matcher including selector preparation and modeled getter invocation, not native COM, OS BSTR allocation, tree discovery, window interaction, or end-to-end latency. Cumulative requested bytes and extra peak live heap are allocator-accounting quantities, not peak process RSS. CPU uses the Linux process clock. p95 uses nearest-rank over 65 samples.

### Example results (third run)

| 1,024 owned synthetic nodes | Rust allocator calls before → after | Cumulative requested bytes | CPU p50 before → after | CPU p95 before → after |
|---|---:|---:|---:|---:|
| ASCII name mismatch, last matches | 4,100 → 0 | 53,302 → 0 | 154.861 → 5.188 µs | 215.632 → 16.444 µs |
| ASCII same-name kind mismatch, last matches | 8,192 → 0 | 110,590 → 0 | 302.041 → 21.302 µs | 363.211 → 23.115 µs |
| Exact ID mismatch, last matches | 1,030 → 0 | 8,298 → 0 | 54.080 → 3.105 µs | 65.848 → 3.656 µs |
| Unicode name mismatch, last matches | 5,125 → 4,101 | 116,856 → 83,040 | 905.190 → 443.562 µs | 1,230.656 → 505.654 µs |

For 8,192 same-name ASCII kind checks, Rust allocation calls fell 65,536 → 0, requested bytes 884,734 → 0, CPU p50 3,211.050 → 297.043 µs, CPU p95 5,660.352 → 442.019 µs in the third run. Peak additional live heap for these ASCII cases is 66 → 0 bytes; cumulative bytes saved do not all coexist. Unicode extra peak was 130 → 114 bytes. Native COM allocations are not measured and still occur. Full results: `measurements.csv`, `measurements-repeat.csv`, `measurements-third.csv`.

Adverse/qualification boundaries: 1-node path mismatch is effectively neutral (no allocations, approximately 10 ns extra elapsed); production direct-path matching does not perform 8,192 path mismatches. Unicode one-node p50 is approximately neutral. The second run's 1,024 Unicode candidate p95 had a noisy high tail (CPU 696.208 → 2,336.685 µs) while p50 improved; the other two runs improved p95. No universal p95 or live Windows speed claim. The actual provider may dominate latency, so transparent local text-work gains are the result.

Integrator: apply the one-file patch and cross-check normal Windows target, then run UIA read-only and owned-fixture identity/ambiguity/timeout/Stop/permission and independent readback tests. Native Windows qualification remains pending.
