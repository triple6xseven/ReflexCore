# Preserve keyed observer correlation across retention

Owner proposal against `d3d55df1daa354382b0588237f1b29afb360080b`. Only `src/dev_context.rs` changes. Patch SHA-256 `1ddc742d4f311fcd498833ca41362ccf4669fe352ebc5281da9435878571fbca`.

The observer uses the hashed tool ID and exact tree/session/component/operation to correlate returned and started observations. Its resume query accepts the matching return regardless of which row was inserted first. The maintenance query previously only recognized a later return. On out-of-order delivery (or a duplicate start delivered while the old return is still retained but its former start has already aged out), the old return eventually falls outside the 1024 eligible-event retention window while the start cannot be pruned. An already observed return becomes falsely unresolved; the unmatched row can consume the bounded observation capacity indefinitely. The history describes observed arrivals, not proved effects. Do not retry an uncertain effect based on this evidence alone.

The candidate recognizes exact keyed pairs independently of arrival order when selecting old rows, and uses the frozen expiration set to also remove a late matched start when its return is expired. It retains the latest return if only its start needs to age out and preserves unkeyed chronological semantics. The matching join uses tree, session, component, call key and exact start/return event class; the existing unique index is unchanged. No schema migration, checkpoint/session selection, protocol, tool outcome interpretation or global installation change.

## Paired witness

`witness.py` extracts actual schema/index migrations, keyed/unkeyed INSERT, retention and resume queries from each production Rust source and exercises a new synthetic in-memory SQLite database. SQLite 3.55.0 in this environment. No hooks or native Windows execution involved.

- One valid chronological start→return; 1023 newer eligible rows trim only the original start; duplicate start with the same tool ID arrives; two newer events trim the original return. Baseline: one false `build` pending, 1025 rows; candidate: no false pending, 1024 rows.
- Return before start similarly results in a fabricated unresolved build on the old algorithm; candidate retires the pair with the expired return.
- Negative controls: genuine pending retained; no cross-tree, cross-session, cross-component or cross-operation correlation; overlapping unkeyed classes retain order; normal pair and duplicate return behavior unchanged.
- 15/21 before, 21/21 after. The proof does not claim that a real Codex client delivered a duplicate, or that a returned build/test succeeded. Calls delivered after *all* evidence about them already expired are outside the 1024-event retention window and remain unknown; this change adds no unbounded tombstone ledger.

In a disposable checkout at the pinned baseline, preserve original `src/dev_context.rs`, apply the patch there, then execute:

```sh
python3 witness.py ORIGINAL_DEV_CONTEXT_RS CANDIDATE_DEV_CONTEXT_RS
```

Native observer type check `cargo check --offline --locked --target x86_64-pc-windows-gnu --bin reflex-observer` passed (warm candidate checkout; pre-existing unused-method warning). This is only a Windows-target compile check, not execution.

Windows integration next action: rerun `tasks/Test-DevResume.ps1` with a pinned rebuilt observer, including the late replay/retention boundary. Ensure actual MCP recovery remains effect=unknown and normal receipt qualification has not changed. The portable witness runs no editor, model, install or hook.
