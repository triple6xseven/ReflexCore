# Fresh-main resource qualification for owner integration

**Source pin:** [a5e22de0](https://github.com/triple6xseven/ReflexCore/commit/a5e22de0a8e16011943443546e6662a2e673f021), after Transfer Lab P0 (#321).
**Scope:** 21 previously recommended resource patches, plus the two dependent Shelf thumbnail patches; 23 patches, 23 distinct production paths. This directory is a qualification handoff, not a production code change, release, installer, or authorization to activate a learned policy. Runtime files continue to belong to their designated integrator.

## Reconciliation and build

- GitHub blob identities at the exact source pin match **22/22** resource inputs and the separate thumbnail input. [endpoints.json](endpoints.json) records before/after SHA-256 and Git blob IDs. The 20 P0 paths independently match the remote pin as well.
- The previous archive series was reproduced independently; all 21 archive patch hashes, 78 hunks without offsets or fuzz, and 22 before/after path digests match. The composed Bridge patch touches the same file twice as intended.
- In an isolated source candidate, the 22 verified after-files were transplanted into the source reconstruction consisting of local main 818ffb4a plus exact staged P0 changes. #381 was archive-only and was omitted from the compilation. Full Rust Windows GNU x64 `cargo check --offline --locked --tests` passed (1m08s); adding both thumbnail changes and repeating the check passed (4.77s incremental). This is a compilation/type check, not execution on native Windows. Both checks produced only the existing unused `matches_site` warning.
- The original assembler always reads its old pinned source and checked only new-path headers. The new [qualify.py](qualify.py) verifies both headers, exact path union, actual changed path set and file modes, patch hashes and both endpoints while exporting the **requested** source revision. It refuses to modify enclosing Git checkouts or an existing output folder. Seven independent regression tests passed (including hidden deletion, wrong source/ref, path intrusion and mismatch). The preflight was run against the locally available 818ffb4a input with all 23 changes, separate from the reconstructed P0 candidate; [preflight-result.json](preflight-result.json) records that distinction.

## Six independent replay roles

Every role used isolated owned data or source-derived host fixtures, with no production writes. Times and allocator results are host measurements of the indicated work, not whole-product or Windows timings.

| Area | Representative fresh result |
|---|---|
| Files: Scanner, Delta, Storage, Content | 16 Rust tests; 1,113,492 differential scanner guards/folds; 4,243 row comparisons; 1,008 independent SQL comparisons. Delta now rolls back changed-but-same-ID receipt. Content dense bounded sample wall p50 367.960 to 0.642 ms; late p95 257.870 to 259.233 ms. |
| Experience, SDK, Goal memory, Shelf catalog | 20 Rust tests; 576 archival statistics independently recomputed; SDK dense digest calls 30 to 8. Shelf maximum payload temporary Rust heap 12,582,912 to 0 B (32 KiB stack), 230 paired full/readback sizes, 281 malformed refusals and three deadline models. |
| Ollama, evaluation ID, semantics, CLIP projection | 54 Rust tests. Ollama large catalog allocation calls 1,933 to 569; evaluation 244 identity peak 32,768 to 64 B; canonical ASCII 14,848 to zero calls per 4,096 queries; CLIP projection peak 3,145,848 to 1,572,864 B. |
| Flow, catalog, recovery, Bridge | Flow 220 response and 59 loop controls, 7,175 to 7 allocations for 256 attempts; recovery 633 to 1 allocations for 384 rows; Bridge 672 compact packet comparisons, 1,152 byte boundaries, 999 path spellings, and physical file revision controls. |
| UIA, privacy, WGC, CLIP pixels, ModelPanel | 90,464 selector comparisons; 1,026 snapshot controls; 206,746 WGC controls; 286 CLIP pairs plus refusals; 132 managed pipe controls and four physical concurrent pipe cases. UIA snapshot 20k nodes peak 71.69 to 22.03 MB; managed stderr flood cumulative allocations 201.85 to 3.70 MB. |
| Independent skeptical review | Independent exact 78-hunk replay; both header sets, before/after hashes and actual selected scope; challenged performance and checked ownership boundaries. |

## Newly confirmed boundaries

1. **ModelPanel's non-total deadline** is pre-existing, not a bounded pipe memory regression. A benign descendant merely sleeps for 750 ms while inheriting pipes. With `WaitForExit(250)`, the parent exits at about 42 ms, but the subsequent awaited EOF returns at 801 ms (old) / 813 ms (new). Both return the same `ok`. No child remains after the fixture's hard time bound. Reproduce on a Linux .NET PowerShell host with `timeout 8s pwsh -NoProfile -File bounded-descendant.ps1 -Source ./bounded-descendant.cs -Child ./bounded-descendant.py` from this directory. This uses the exact candidate reader methods, not a WinForms run. Owner should use a single deadline covering process exit and drain, without changing unrelated processes; this package intentionally does not implement that separate fix.
2. **Content sampling is not exhaustive.** A generated physical file with the only match at eligible ID 17000 (17th) gives zero matches, 16 sampled and verified, truncated=true; move to ID 16000 and it returns exactly one. This reproduces the earlier boundary output independently, so dense sample timing cannot be advertised as whole-volume search.
3. **Catalog invalid-schema resource counterexample.** Schema-1-shaped JSON containing 350 structurally valid schema-2 route objects (62,580 bytes) produces the same legacy dispatch in both versions, but 5,611 to 9,119 allocations, peak 374,635 to 538,532 B, CPU p50 approximately 448 to 822 microseconds. The file cap remains 65,536 bytes; valid schema-2 gains are not universal malformed-input gains.
4. **Other adverse tails.** In the fresh WGC test 1920 to 1280 p95 2.409 to 3.117 ms; mixed Unicode and tiny Shelf/ModelPanel cases do not uniformly improve. Do not equate array scaling with application FPS or complete CLIP package loading. 
5. **Compatibility migration.** `src/skill_registry/admission.rs` fingerprints `uia_actions.rs` and `flow.rs`; old admitted samples must not be made compatible by bypassing that fingerprint. Requalify Discovery, Qualification, Admission, Notepad, Handoff, Stop and ambiguity. No learned candidate was activated.

## Two dependent Shelf thumbnail fixes

Separate from the 21-patch stack, both patches matched the current thumbnail source and applied in order. Streaming PNG rows lowers the decoded-plane memory requirement and rejects hidden animated PNG markers. The follow-on fixes a pre-existing wire-limit failure: a valid 640x480 preview formerly produced 181,760 base64 bytes and was refused under the 160 KiB limit; the new 201x151 preview encodes a complete 162,120-byte reply. 640x360 stays 224x126. The [fresh physical fixture](thumbnail-run.json) reproduces 11 shapes, all exact, plus 25,628,662 valid dimension combinations (1,304,092 shrunk shapes), worst-case wire bound 163,530 < 163,840. The Media 96x64 geometry stays the same. No limit increase. The native Test-ShelfInventory regression patch stays with the owner and is not included in the 23 production paths.

## Owner action

On a fresh clean clone, run:

```sh
python3 qualify.py --repo /path/to/ReflexCore --ref origin/main \
  --out /new/empty/qualification-candidate --include-thumbnail
python3 -m unittest -v test_qualify
```

If any source differs, fail closed and reconcile only the affected patch. After reviewing proposal ownership, native Windows COM/NTFS, WGC/WinML, DPAPI, actual ModelPanel WinForms and process/pipe lifecycle, SQLite/Bridge recovery, supported runtime entry-point tests and the normal protected CI are required. No claim of whole-product speedup, new installation, or activated portable skill follows from this archive.
