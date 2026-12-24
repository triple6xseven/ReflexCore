# Encode typed, already-private UIA Explorer snapshots directly

Base: `65b6f6cc73829d8c43834f1a9244beb88e55a288`. The source files and Cargo manifests/lock are byte-identical at b604223f92fa3badcb3fac6b9eb2aa2946b49032 (checked before combined qualification). Owner candidate, not integrated or installed. Target paths: `src/uia_explorer.rs` and the small shared mask helper in `src/privacy.rs`, one self-contained patch. Patch SHA-256 `467d34cd37ff8e79592b625768a7f4a031e2d9443a21d53470ec66969b171008`.

## Why

A UI Automation Explorer observation currently retains up to 20,000 typed node descriptions by default, copies them all into a JSON Value tree, clones even sensitive name and automation-ID strings, then redacts that tree and allocates the final pretty JSON. The candidate retains only the original null/empty/present distinction for the two private fields: successful nonempty BSTR and the password marker become the same shared `[private]` label without allocating or retaining their raw text. Empty remains an empty string, failed getter remains null. A nonempty BSTR, including malformed UTF-16, always yields at least one scalar or replacement character in the original lossy Display, so this preserves the original 2,048-character clipping-plus-redaction outcome. The other fields are still captured and clipped exactly as before. Password values remain unread, and the name getter is skipped for a known password element as before.

The already-private typed node slice is serialized directly in the same alphabetical field order as the locked serde_json Value map. There is no second full tree. The final pretty byte buffer is still written through the unchanged worker file-write boundary, and the parent still reads and validates the same file. The report's field names, presence/null rules, timestamps, stop reason, ordering and complete bytes (given the same timing inputs) are unchanged. The two scalar numeric Value fields preserve the previous JSON numeric conversion. No disk format change, asset, permission or new input scope is introduced.

The traversal, frontier, deadline, worker timeout/termination, parent report publication, ownership and readonly nature are unchanged. No native getter caches, effects, mutation, extra private capture or unsafe shortcut. The original sanitizer now uses the same shared helper; other sanitation rules and mask string remain unchanged. This is separate from previous UIA frontier budget and private-error diagnostics patches.

## Qualification

Run `bash qualify.sh /path/to/ReflexCore` with the exact base commit and locked Rust dependencies available. The runner extracts exact original and candidate node structs, description function, snapshot encoding and shared privacy implementation into isolated scratch. It asserts exact source restoration outside these blocks. The old encoding lines are reproduced with supplied timestamps and a returned byte vector in place of writing to disk; namespace selects the original sanitizer. A provider shim mirrors Windows BSTR Display (UTF-16 lossy decode) and returns owned-fixture values while recording the ordered original getters. No native COM, real screen, input or external account is contacted; native OS BSTR allocation is excluded.

- 1,026 exact serialized-byte and sanitizer controls: null/empty/private/nonempty, invalid high/low UTF-16, 4,097-unit long names, password states, all twelve individual provider failures and all-failed, NUL/quotes/non-ASCII structural values, three views and complete/partial stop causes. Identical getter traces (including no name getter for known password field). Explicit privacy assertions for both private fields.
- The original shared Value sanitizer versus patched Value sanitizer returns exactly the same results for string, null, array, object and number fixtures including private error handling.
- Each benchmark builds the same owned synthetic provider rows and checks byte equality before measuring. Five workloads × two scopes, 33 alternating release samples per workload. Capture+encode covers the extracted description and serialization functions; encode-only covers already-retained nodes. p50 and nearest-rank p95 elapsed and Linux process CPU clocks. Allocation counts include reallocations; cumulative requested bytes are not peak. Additional live heap is relative to already-prepared benchmark inputs and includes the final output buffer but excludes allocator-internal transient copies. Not process RSS.
- Exact dependency lock versions match base. The old Value-map field order is proved by complete byte equality, not merely parsed JSON equality.

### Example first-run results

| Scope | Output length | Additional live heap before → after | Process CPU p50 before → after | Process CPU p95 before → after |
|---|---:|---:|---:|---:|
| 1,024 nodes, 64-unit labels, capture+encode | 515,230 B | 3,333,078 → 791,470 B | 3.909 → 0.909 ms | 4.606 → 1.270 ms |
| 20,000 nodes, 64-unit labels, capture+encode | 10,120,684 B | 71,685,991 → 22,026,110 B | 135.866 → 20.209 ms | 219.354 → 33.713 ms |
| 20,000 nodes, 64-unit labels, encode only | 10,120,684 B | 63,727,105 → 16,777,220 B | 104.331 → 7.634 ms | 157.794 → 16.138 ms |
| 1,024 nodes, 2,048-unit labels, capture+encode | 515,230 B | 10,456,828 → 791,470 B | 19.374 → 1.033 ms | 69.962 → 1.543 ms |

For 20,000 capture+encode allocator calls fell 1,096,430 → 280,020 and cumulative requested bytes 99,625,185 → 41,332,088. Encode-only calls fell 555,649 → 19, cumulative bytes 82,894,193 → 33,554,308. The 1-node case improved in both scopes. Full measurements are in `measurements.csv` and `measurements-repeat.csv`. These are **local description/encoding measurements**; native getters, COM/RPC, actual capture timing and disk-write latency may dominate on Windows, so no complete desktop-speed claim.

Integrator: apply the one patch and cross-check normal Windows target, then run ordinary native UIA Explorer snapshot tests for privacy, ordering, timeout, and bounded frontiers. Native Windows acceptance remains pending.

Independent repeat reproduced every output length, allocation count, cumulative requested byte and additional live heap peak across all ten workload scopes. The repeat 20,000-node capture+encode process CPU p50/p95 were 136.807/187.552 → 19.978/33.969 ms; encode-only 126.378/199.923 → 6.685/13.176 ms. Both p50 and p95 CPU improved in all ten measured scopes in both runs.
