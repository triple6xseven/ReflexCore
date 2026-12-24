# Stream independent Handoff report readback

Base: `86a7f616e5687d5d364f6625624a842770183b58`. Owner candidate, not integrated or installed. Target only `src/handoff.rs`. Patch SHA-256 `a623ca8cfbf8ec53f3a866611a2539ee9e99a44ef551d5d23aa386c2e236e215`.

## Why

Handoff retains the expected serialized JSON while independently reopening its staged and published files. The original byte comparison loads each entire reopened report into a second heap buffer, bounded to 4 MiB. On an exact power-of-two report size, the original read-to-end also grows that buffer again while probing EOF. The candidate compares the separately reopened file in fixed chunks of at most 64 KiB, checks expected length and final EOF, retries interrupted reads, and rejects a different byte, short or extra content, or any real read error. The same file object identity and the original open/share arguments remain mandatory before the byte check. This is not a digest-only or metadata-only shortcut.

The patch leaves the original bounded input reader intact. The original report serialization, expected bytes, first-stage check and final published check, durable writes, publication identity, owner path restrictions, and both pre-publish Cancelled and post-publish CancelledUnknown handling are byte-for-byte unchanged. No writes or effects are added.

## Qualification

Run `bash qualify.sh /path/to/ReflexCore` with the exact base commit and Rust available. The runner extracts exact original and candidate byte/identity comparison functions plus original bounded reader in local temporary scratch. An assertion verifies that everything outside the replacement readback function (including normal publication, Stop, counts and receipt logic) remains byte-identical. The harness uses actual Linux files and a small POSIX inode/device identity shim; the shim asserts the unchanged production read/share arguments. It cannot prove Windows file sharing semantics, NTFS identity, actual UI/Stop timing or native publication behavior.

438 matched accept/refuse controls: real owned file reads (including sizes 0, 1, chunk−1/chunk/chunk+1, 4 MiB−1, 4 MiB, 4 MiB+1), foreign object with identical bytes, same object with mutated content, missing file, truncation, appended byte and first/last mismatch. A real POSIX stage-to-published rename retains the pinned identity; replacement by another identical file fails. Generic readers exercise short reads, interrupted reads and errors before, during, and at EOF. The old generic oracle uses the same bounded-read-to-end expression as production, changing only the Reader type for injection. New readback never reports success from incomplete or mismatched bytes. Native existing cancellation and identity tests are still required.

## Resource measurements

Two independent warm runs of eight sizes (64 bytes through 4 MiB), each with 65 alternating samples of **two independent reopens/comparisons**. The benchmark excludes file creation, publication, report creation, expected byte allocation and other effects, which are unchanged. Allocator records cumulative requested bytes and peak additional live heap, not process RSS or allocator-internal transient copies. The candidate has zero extra heap allocations in these successful readbacks and uses a fixed 64 KiB stack buffer, so tiny-case total memory should not be claimed to improve. All allocator medians reproduced exactly. The second pair of runs also measured Linux process CPU clock; its own resolution/overhead is included symmetrically.

| Report size | Peak temporary live heap before → after | Allocation calls before → after | Repeat median elapsed before → after |
|---|---:|---:|---:|
| 4 KiB | 8 KiB → 0 | 18 → 0 | 8.703 → 5.368 µs |
| 512 KiB | 1 MiB → 0 | 32 → 0 | 49.975 → 43.004 µs |
| 4 MiB−51 | 4 MiB → 0 | 36 → 0 | 394.526 → 321.418 µs |
| 4 MiB | 8 MiB → 0 | 38 → 0 | 377.722 → 311.363 µs |

For the CPU-instrumented repeat, process CPU per two readbacks was 52.708 → 44.827 µs at 512 KiB, 414.809 → 342.561 µs at 4 MiB−51, and 361.980 → 294.780 µs at 4 MiB. The 64-byte stress case was effectively neutral CPU, and fixed stack memory overhead is larger than the previous tiny heap allocation. No universal end-to-end speed claim. See `measurements.csv`, `measurements-repeat.csv`, `measurements-cpu.csv`, `measurements-repeat-cpu.csv` (the first two are the same comparison before adding CPU-clock instrumentation).

Integrator: apply the one-file patch and cross-check normal Windows target, then run ordinary Handoff native identity/publication/Stop tests including changed, cancel_read, cancel_publish, and cancel_published. No Windows task was executed by this qualification.
