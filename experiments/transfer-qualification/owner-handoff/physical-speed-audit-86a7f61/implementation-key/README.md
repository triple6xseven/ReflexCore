# Reuse the immutable skill-experience implementation digest

Base: `86a7f616e5687d5d364f6625624a842770183b58`. Owner candidate, not integrated or installed. Target only `src/skill_registry/experience.rs`. Patch SHA-256 `b8682c240745f4f9ac1c6fd72b88ffe00c07762c04fa82392e76d01a70c1e8ea`.

## Why

Every call to `Identity::current` hashes the same embedded source sections and normalized source files. In SDK bundle inspection this happens up to eight times in a single process, once per package. The hash includes only data compiled into the executable; changing an external file cannot change this expression. The candidate memoizes that immutable result once per process, including the immutable missing-section failure. The original component hashes, separators, section boundaries, normalization, SHA-256 and public error text remain unchanged. The caller still receives its own owned string.

This is not a cache of trust. Live fixture validation, environment detection, executable provenance hashing, admission records, per-run authorization, independent effect verification and Stop are untouched. A different executable containing changed effect code computes a new digest on first use. A process restart also starts a fresh cache. There is no global/disk cache and no new authority.

## Qualification

Run `bash qualify.sh /path/to/ReflexCore` with the base commit and locked Rust dependencies available. The runner extracts exact original and candidate digest functions and exact normalization code, with their original compile-time relative source inputs, into isolated temporary fixtures. `extract.py` adds only import and wrapper glue. It deliberately creates separate embedded-source variants with a missing section anchor, one changed source input, and CRLF line-endings. The base dependency versions are preserved in the small harness lockfile. No Windows functionality is called.

- Both original and candidate produce the same SHA-256 `c032fdee4b77d509dfa10e5cc45588f07af2f8bfc332cdcf4de714b29d50201a` across 32 repeat calls and 16 concurrent warmed callers.
- In a separate fresh process, 16 simultaneous first accesses agree on successful digests and on the missing-section error. Repeated failure is not treated as a successful identity.
- One changed embedded source input changes the digest identically before and after. Converting embedded lines to CRLF retains the exact digest.
- Allocation regression guard for eight calls: old needs 952 allocations/reallocations, new needs eight; the one allocation per call bound holds in all 65 alternating release measurements. The published `measurements.csv` gives 1/8/64 warm-call groups. For eight calls cumulative requested bytes are 2,709,248 → 512, and local pure-component median 1.403 ms → 0.15 µs. Requested bytes are cumulative allocator requests, not peak memory.
- First use still hashes all inputs. Sixteen fresh-process measurements in alternating order (`cold-measurements.csv`) gave medians 222.210 → 222.055 µs (no meaningful cold speed gain); 119 → 120 allocation calls and 338,656 → 338,720 requested bytes. The single extra allocation is the immutable retained result's cloned return value.

Timing is only the cached SHA-256 component on the cloud host, not full SDK catalog or Windows desktop latency. Separate CLI processes cannot share the cache. Integrator should apply and cross-check Windows target, then run ordinary SDK/admission and skill-experience tests, retaining all runtime environment and live authorization checks.
