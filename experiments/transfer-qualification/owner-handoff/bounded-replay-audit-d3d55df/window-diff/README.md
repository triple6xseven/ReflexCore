# Borrow window observations during snapshot comparison

Owner candidate, not an installed or activated change. Base: `d3d55df1daa354382b0588237f1b29afb360080b`. Only target: `src/window_diff.rs` (`index_windows` and `compare`). Patch SHA-256: `cf09f9a9979c2a1e2e49a9fed521331ec40657246664a186b0f10c56ee715050`.

## Why

When comparing snapshots of 32 identical eight-field window records the original comparison needs 791 allocations to emit **zero changes**. Both ordered indices own a fresh string and a deep JSON tree for every record; added, removed and changed records are materialized again for the output. Borrow both indices from the immutable, already sanitized input snapshots. Represent changed rows by borrowed records and serialize only the result once. HWND string ordering and duplicate rejection are unchanged. Same HWND with a changed PID remains a changed record, not evidence of process or object identity.

## Qualification

Run `bash qualify.sh /path/to/ReflexCore` with the base commit and locked dependencies available. The runner extracts exact original and candidate modules and original privacy sanitizer, compiles both in one executable, and never invokes the unavailable native observer. It strips only inner documentation comment markers in the included privacy module. No source checkout is written. Use an owned TMPDIR and CARGO_TARGET_DIR for isolated runs.

- Nine unit tests: three production comparison tests per implementation plus the three original privacy tests.
- 6,561 pairs of four-window subsets/states, byte-identical serialized reports. Ten malformed/duplicate cases with the invalid input on either side match error text. Independently assert redaction of fixture labels, retention of unknown fields, and unchanged handle/PID semantics.
- Allocation guard: with 32 unchanged windows the budget of 128 allocation calls fails before (791), passes after (23). Cumulative requested bytes: 51,359 to 4,383. With one changed window: 854 to 56 calls. All 32 changed: 2,748 to 1,020 calls. With 512 unchanged: 12,467 to 179 calls.
- See `measurements.json` for all eight workloads, median of 65 alternating release comparisons. Allocator counts include report construction, not fixture setup. Bytes are cumulative requested sizes, not peak resident memory. Timings are local CPU only; 512 is a stress case. No Windows GUI/capture, process reuse or live responsiveness claim. The comparator remains read-only and the baseline is never overwritten.

Integrator: apply the one-file patch and run a Windows `snapshot` then `diff` smoke; verify that an unchanged desktop yields no spurious entries and window titles remain masked.
