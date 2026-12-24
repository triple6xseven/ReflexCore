# Avoid the second count for exhausted, path-filtered preview pages

Owner proposal against f47efd375dbeb8a7f0d00d98043e0bd40dc2b3de. Only proposed production change: src/file_intelligence.rs. No change to protocol, index schema, navigation, regular one-shot searches or FIDX.

## Proof
The query already collected the entire ordered page in the same read transaction. A positive non-full page therefore ends at offset + returned; an empty first page proves zero. Empty later pages, full pages, and queries without a path do not use this shortcut. Path filtering specifically makes the count and page domains coincide: the legacy path predicate selects joined directory rows, and the indexed path predicate requires parent IDs in this scope. The schema has separate foreign keys to scope and parent; generic COUNT without path can omit the directory join, so the proof must not assume equivalent domains for arbitrary metadata. A deliberately inconsistent legacy fixture confirms the no-path behavior is unchanged; it is not evidence that the official index writer creates such rows.

A late empty page is the minimal counterexample to simply returning offset + row_count: offset 17 against two matches yields total 2, not 17. An exactly full page can hide more matches. The existing final cancellation and deadline checks in search_preview_request remain after the page, whether or not a count statement still runs.

## Qualification
Native portable Rust extraction directly compiles the baseline and candidate search_page, request validators, SQL count planner, row decoding, schema, Unicode fold and actual preview cancellation wrapper. Only an unused Windows monitoring enum is represented minimally. SQLite is the project's locked bundled engine, running in WAL mode on generated local metadata. Two directory schemas, 50,002 entry rows initially, Unicode, path/name/range sorts, empty and late pages. A second connection inserts a third match upon first-page publication: terminal total remains 2; next transaction sees 3. Stop immediately after publishing a short page refuses terminal success. An elapsed deadline also refuses. No real user names, logs, network or installation involved.

After publishing a short two-result substring page, progress callbacks at intervals of 100 SQLite VM operations fell from **3000 to 0** (legacy schema) and **2333 to 0** (parent index). Combined path/range query **4310 to 0** with the parent index. This measures VM work post-page, not first-page latency, entire desktop performance or exact OS time. Full and ambiguous late-empty pages performed the same measured work. All 22 paired request results and 2 Stop/deadline checks agreed across binaries, including all returned IDs. Numeric counters can vary by SQLite build and query planner.

## Reproduce
From a fresh isolated copy of this handoff, set SRC to a disposable checkout of the baseline. Ensure cargo can resolve the locked deps. Generated DB paths must not exist.

```sh
cp "$SRC/src/file_intelligence.rs" before.rs
git -C "$SRC" apply --check "$PWD/short-path-total.patch"
git -C "$SRC" apply "$PWD/short-path-total.patch"
python extract.py "$SRC" before.rs src
cargo run --offline --locked -- "$PWD/before.db" > measured-before.jsonl
python extract.py "$SRC" "$SRC/src/file_intelligence.rs" src
cargo run --offline --locked -- "$PWD/after.db" > measured-after.jsonl
cargo test --offline --locked
python compare.py measured-before.jsonl measured-after.jsonl
```

Codex: run the existing Windows file preview/search-session acceptance tests and benchmark the pinned count-plan fixture before integration; preserve the timed/Stop terminal gate.
