# Owner integration series on protected main 876a17c (#360)

Four prior resource passes contain individually tested recommended and
review-only patches. This manifest gathers only the **21 recommended
patches (22 distinct source files)** into a single reproducible *isolated*
candidate; it does not merge or modify a checkout. All were applied in
order against source 876a17c52a0aea6b606e592926479a16480b7e88 and the
full Rust Windows GNU target `cargo check --offline --locked --tests`
passed (15.04s). The complete archive was then recreated from the
manifest with exact patch-byte and source endpoint SHA-256 verification.
Native Windows runtime/NTFS/COM/WinForms, installer and full end-to-end
measurements remain for Codex. The C# ModelPanel patch's exact reader
methods were previously compiled and tested on the .NET host; this is
not a WinForms build.

The Bridge revision/compaction patch and earlier cursor snapshot patch
touch distinct functions but both append native tests at file end.
`bridge-after-snapshot.patch` is a mechanical composition: preserve
all runtime hunks, append the exact new tests after the existing
snapshot tests. Both test modules remain. Do not separately apply
the original combined Bridge patch to the assembled source.

Excluded: condition-only Unicode and WebP, DOM browser host unqualified,
Observer and IPC low-priority variants, rejected SQL cache and model
HTTP pooling. Earlier experiments outside these four resource passes
are not silently included. The source manifest lists all selected
patches, hashes, before/after file digests. Nothing under a game path
is touched.

Reproduce in a new folder (source repository must already hold base commit):
```
python assemble.py --repo /path/to/ReflexCore --out /new/empty-name
```
This creates an isolated archive; no branch/ref/checkout is changed.
If current main changes, re-fetch and reconcile independently; never
force a patch across another owner's modification. Re-run native
acceptance per the original handoff READMEs and use a separate PR/CI
rather than assuming combined source check is production deployment.

## Extra falsification: first 16 content files, not exhaustive search

The [previous Content fixture](../production-resources4-b604223/content-sample/)
was extended with two dedicated owned-file cases using the exact same
old/new source extractions and POSIX descriptor witness. Eligible IDs
1000 through 17000, deliberately using DB entry order. All 17 files
exist and are independently read; metadata and file IDs are pinned.

- Only the 17th eligible file contains the search term: **0 matches,
  16 sampled, 16 verified, truncated=true**.
- Move the only term to 16th eligible file: **1 match, ID 16000,
  16 sampled, 16 verified, truncated=true**.

Old/new full responses and physical witness vectors match in both cases.
This is a positive falsification boundary, not a feature change; it
prevents presenting the earlier dense latency as exhaustive search.
Results and the exact replacement main fixture are under
[content-boundary](content-boundary/).

Reproduce: use the previous Content handoff's `qualify.py` to generate a
new fixture folder, replace its `src/main.rs` with
`content-boundary/main.rs`, copy the included lockfile, then run
`cargo run --release --locked -- <new-owned-fixture-folder>`.
No private files, models, real UI data or game code used.
