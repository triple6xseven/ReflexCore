# Two legal orderings of a conjunctive folder inspection

This is a read-only POSIX laboratory harness, not a change to the Windows runtime.
It measures two *different first results*. It cannot show faster user-visible
completion, universal scheduler superiority, or learned transfer. The production
host publishes its verified payload only after all required tools and a final
inventory check. The conditional fallback grammar is not reorderable.

## Reproduce

Use the main source at 19b58d11fc9af0db6e2caa791a28786d5d174c85, git blob
4037c42de4746a7d24bde9e2c46d62c3b567212d, and its archived Handoff v2 patch
on 5930100abbe77557d5f43f70e0c64ebd9849ee05 (#396, archive directory
experiments/transfer-qualification/owner-handoff/terminal-witness-68c574d/handoff-v2-7279fb3).
Apply only the src/handoff/owned_agent/inspection.rs part of that archive patch
in disposable scratch. The runner refuses a resulting source with any blob ID
other than aa1723bf663581ada837829d233e1cb81398a8f0. With Python 3 and an
edition-2021-capable Rust compiler, run:

    python3 bench-handoff-order.py /path/to/inspection.rs raw.jsonl > results.json

The optional raw output must not already exist. The runner builds an executable
in temporary storage from the exact inspect, duplicates, and singleton_groups
functions, plus two POSIX lab shims. No crate/third-party library dependencies.
Example observations supplied were measured with x86_64 Linux Rust 1.85.1,
in an unisolated cloud environment and a warm filesystem cache.

## What runs

Physical disposable regular files (no symlinks). For each of two immutable
16-file fixtures, require (duplicates AND empty) or (duplicates AND largest).
Run both orders in alternation, 1 warmup + 24 measured repetitions per cell.
The raw path performs initial and pre-tool inventory, unmodified candidate
inspection (its own byte verification and re-enumeration), and final inventory.
The online-verification path additionally reopens the fixture independently after
each tool, using a structurally different metadata/whole-byte grouping oracle.
A separate Python oracle enumerates files, reads all nonempty file contents, and
checks the complete returned names/groups for every tool in every run. Results
are compared by tool, not by serialized order. No oracle labels or timings
feed the ordering; orders are forcibly assigned experimental conditions.
Timing starts inside the Rust process, before its initial inventory. Compiler,
startup, fixture creation, Python oracle, serialization/printing at the end,
inference, external control and Windows-specific native pinning are not timed.
This does not test actual owner cancellation, races, live gameplay or a model.

Content read bytes count bytes returned to the unmodified candidate via Read on
pinned file handles, not disk sectors, metadata bytes, page faults, or bytes
read by the independent oracle. Read call counts include successful zero-byte
EOF checks. A reported zero does not mean zero filesystem calls or no work.

Raw record fields: [fixture, cheap-tool, mode, first-order, repetition, samples].
Samples: first inspect ns, first result after optional checker ns, first
candidate content bytes, total candidate content bytes, total candidate Read
calls, final ns, duplicate result after optional checker ns. C = cheaper tool
first; D = duplicates first; E = empty; L = largest. Paired differences are
median(C minus D within repetition), not differences of independent medians.

## Interpretation

With 14 equal-length nonempty files, verifying the first *available* fact was
faster when the metadata-only tool ran first; verifying the *duplicate-specific*
fact was later in those same online checks. Both orders read exactly 3,670,016
candidate bytes / 126 calls by completion, and they produced identical named
facts. With 16 unique sizes, both orders read zero candidate content bytes.
Per-profile timings vary across runs; no global or end-to-end speed claim.
