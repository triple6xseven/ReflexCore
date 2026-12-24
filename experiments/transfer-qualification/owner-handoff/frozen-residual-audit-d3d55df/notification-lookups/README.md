# Memoize SQLite notification expansion lookups, preserve every physical witness
Owner proposal against d3d55df1daa354382b0588237f1b29afb360080b, only src/file_intelligence/live/reconcile.rs. Exact patch SHA 169736854ea8bb0ebf19ff1cd0f1cffc9984906e607955c8218ef461ddf2c66f.

Within the unchanged IMMEDIATE transaction, parent and child indexed-row lookups cannot change while the planner expands hints. Cache those exact SQL lookup keys only (relative directory text and parent-ID/name text). No raw event deduplication: fresh physical observations remain in original order, including when multiple hints for one path see distinct identities. Cache lives only for the current expansion. Check Stop before and per raw event. No schema/protocol/FIDX changes. The rejected earlier broad deduplication prototype would discard potentially meaningful intermediate physical observations; do not apply that approach.

The portable harness extracts exact production functions before/after, uses actual locked SQLite and actual generated file/hardlink metadata behind a limited portable handle adapter. 2,048 combinatorial cases matched. Controlled alternating-object observation retained both discovered IDs and the same two physical reads. Nine paired runs: 2,048 duplicate same-path hints, 4,096 SQL queries → 2, all 2,048 scope and 2,048 file-open operations retained; all-distinct case 4,096→2,049 SQL, same physical observations; mixed 3,910→11. Already-stopped case now refuses after zero SQL/physical operations. Median synthetic expansion 14.81→4.18ms for duplicate case; no Windows/NTFS/real-time monitoring latency claim, no unbounded cache. New cache at most bounded batch entries.

From a disposable baseline checkout preserve original reconcile.rs, apply notification-plan.patch; then in a disposable copy of this handoff generate and run:
```sh
python extract.py /path/to/original/reconcile.rs /path/to/patched/reconcile.rs src
cargo run --offline --locked -- /path/to/new-owned-fixture
```
The extraction was verified byte-for-byte against the agent's paired fixture. Native Windows acceptance belongs to the owner: real notification bursts, hardlink changes, rename, cancellation, and reconciliation with queued subsequent events.
