# 19 — Portable skill, exact adapter contract and separate authority

A Rust prototype chooses a compatible physical adapter without treating a plan as permission. A frozen request binds action, domain, required guarantee, resource, exact payload digest/length. The independently supplied owner grant binds task, scope, permitted adapter IDs, epoch, byte limit, revocation. A plan binds the complete request, grant and selected live descriptor (identity, ABI, generation, domain, guarantee and limits). Capability selection is deterministic; a same-name operation on another domain is not equivalent, and no guarantee may silently downgrade. Fresh admission uses owner state and root/source/DB physical identities. One in-process gate consumes dispatch authority before I/O, including ambiguous results and cancellation. The fixture has fixed trusted implementations; advertised guarantees alone are not proof.

## Executed panel

96 generated disposable roots, 8 admissible cases selected and physically verified, 88 refused with zero output effects. Independent oracle derives fixed physical eligibility directly, not descriptor flags. Three admissible reads, two exclusive file creates, three SQLite inserts with same-transaction receipt. Independent reopened file identity/bytes and same-snapshot SQL data/receipt are checked; exact protected source/schema and complete fixture-footprint checks are enforced. No action-only/weak baseline effects executed.

| Policy | Proposed legal selected actions | Proposed illegal actions | Refused |
|---|---:|---:|---:|
| Action-only minimum toy cost | 4 | 92 | 0 |
| Diagnostic scope + current grants + Stop, ignores guarantee | 7 | 5 | 84 |
| Required typed contract + physical verification | 8 | 0 | 88 |

Second baseline is a post-registration diagnostic, not model training or a fitted comparator; adding it does not change the fixed case grid or primary oracle. AtomicReceipt with Any domain selects a SQLite transaction, not the cheaper separate file write. AtomicReceipt cannot substitute for a file-specific output. These counts describe the deliberately mixed qualification grid, not a real-world refusal rate.

27 Rust groups plus 15 independent semantic tests plus 12 independent actual-storage tests (54 groups). Root reviewer found physical-root mixup and three verifier counterexamples (ambiguous extra source row, unrelated protected source mutation through a trigger despite a correct atomic receipt, oversized same-inode read panicking). Corrected with independently bound root/source/DB IDs, source singleton and schema, bounded fallible reads, physical footprint and protected-source checks before/after, including inside the SQLite transaction. Independent exact tests went 7/10 to 10/10; first fix prevented a gate for one physical root being used on another. Cancellation before dispatch remains sticky; a stopped but independently observed completed effect is not ordinary Verified and cannot be replayed. Two final full outputs byte-identical.
Sources SHA256: lib 8e14470535b7070037675662bcbfa810fe3c394381e9e0d7a006ccd504e22779, fixture 5952b171820a3e1a2de64a5d02c8fe3556b5020451b4d3c3b0e37f35eb1d9cbf. Result bb494bbfafe0cb7aaba35eeb619f807cb4f4d4a8da7b0a9ff2a0e55e4ea6625e.

## Reproduce

    cargo test --offline --locked
    cargo run --offline --locked --quiet > first.json
    cargo run --offline --locked --quiet > second.json
    cmp first.json second.json
    cmp first.json result.json
    (cd independent-oracle && python -m unittest -q test_qualify)
    (cd independent-storage && python -m unittest -q capability_storage_witness)

Historical prequalification sources retain the earlier physical-binding and result-verifier stages. For red reproduction of the latter, replace src/fixture.rs in a disposable copy with prequalification/pre-proof-fixture.rs, append the final independent_skeptic test module with its cfg(test), and run independent tests only; three fail. No production code, runtime grant issuer, durable replay store, native Windows, real user files, adversarial path races, process interruption, learning or real deployment claim. Test gate and cancellation flags are cooperative in-process fixtures, not a general security sandbox or an attestation system. Snapshot check cannot prove the future; physical authority is not a hash. Integrator action: map each production adapter's actual guarantees, bind independent fresh authority and effect-specific witness; no automatic promotion from prototype.
