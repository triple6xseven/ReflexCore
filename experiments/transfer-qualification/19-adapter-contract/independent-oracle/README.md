# Cross-adapter capability negotiation: independent negative oracle

Run `python -m unittest -v test_qualify.py` with the Python standard library. The fixtures are synthetic declaration/receipt shapes, not a real adapter, ACL, runtime, or source-of-truth implementation. Nothing in this directory executes a task or grants authority. A digest is only a deterministic equality key here, not a signature, credential, or protection against a hostile issuer. The fixture harness supplies the independently admitted request, fresh permit, trusted live capability registry, and independent verifier lane. An untrusted caller cannot establish origin by supplying a matching string or a boolean. Production must implement that trusted boundary; this oracle does not.

## Required distinctions

| Profile | Domain / operation / effect | Required guarantees | Independent evidence |
|---|---|---|---|
| Observation | file / read / read-only | no mutation; snapshot; stop without effect | read-snapshot-v1 |
| Exclusive create | file / create / exclusive-create | no clobber; identity readback; stop before publication; unknown if publication is unsettled | file-identity-v1 |
| Atomic insertion | sqlite / create / transactional-insert | effect+receipt in same transaction; separate committed-pair readback; abort before commit; read committed pair | committed-pair-v1 |

Guarantees are independent typed dimensions. No scalar "more capable" fallback. Every required guarantee and the declared evidence semantics must match. Independent observer identity is different from executor identity and comes from a separately trusted configuration. A stronger capability in a different resource domain does not satisfy the desired effect. A domain/operation/effect-only baseline deliberately selects the first `db-unbound` adapter even though it lacks atomic effect/receipt and independent proof; the qualified selector refuses it and selects `db-txn` only if present.

## Boundary decisions

- Plan exact admitted request (scope, action, effect, guarantees, expected-result predicate) plus adapter/version/capability epoch and permit reference. Plan is not permission. Recheck exact current capability fingerprint, exact independent permit covering scope, active generation, and owner-admitted request immediately before effect. A change to version or epoch invalidates an old plan even with unchanged advertised features. Do not silently reselect an adapter after admission.
- Preflight cancellation interrupts before effect. File cancellation after unresolved publication is `Unknown` even with matching bytes; do not replay, adopt, or delete. For a SQLite mutation cancelled before commit, `Interrupted` requires independent readback of the absent pair and known same-transaction/abort guarantee. A committed pair can be independently verified, regardless of lost response. Historical classification grants no new mutation or rollback authority.
- Only `Completed` at the declared settled boundary plus independently observed exact plan/attempt/adapter/resource/result/schema with fresh observation ordering qualifies `Verified`. Same-byte replacement, foreign or replayed witness, fabricated result echo, wrong digest, and unavailable witness fail closed. A reserved/unsettled operation is never upgraded solely because output matches. The oracle's observation sequence is a declared logical ordering, not a deployed clock or verifier attestation.
- A stale/unknown/blocked/incompatible outcome gives no automatic re-execution permission. A later action, including retry after verified cancellation, must pass fresh preflight and its own effect-specific recovery policy. The fixture does not test revocation racing the actual effect, real I/O, crash durability, or deployed verifier trust.

## Reproducible checks

`test_qualify.py` contains 15 grouped deterministic tests: three allowed profile controls; shape-only baseline failure; removing each individual guarantee; non-interchangeable domains/effects; no independent permit or revoked/replaced/scope-mismatched permit; forged capability/domain/scope in a plan; stale version, epoch, proof semantics, adapter identity and ambiguous registry; preflight cancellation; before/after file publication distinction; SQLite rollback proof; unresolved receipt; absent/untrusted verifier; equal-byte different identity; foreign/stale/replayed evidence; and matching-but-wrong bytes and plan substitution. Negative status outcomes are separate from expected successful controls. Tests assert classification only, not Windows integration, real data integrity, performance, or product activation.
