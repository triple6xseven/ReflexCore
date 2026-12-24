# Disposable provenance qualification sketch

No repository is edited. This is a local synthetic in-process qualification sketch,
not an implementation of ReflexCore's future transfer data acquisition.

- `src/contract.rs`: exact copy of P0 at
  `fbf0894e501446ef4a9635080a7ce56482caf190`, unchanged.
- `src/lib.rs`: private fixture checker. One owner context, frozen case/panel plan,
  one in-flight decision, exact feature/observation bits carried by independently
  constructed fixture read-backs, monotonic sequences, explicit terminal closure
  and replay refusal.
- Locked offline release test: 15/15 passed (see command below).

Reproduce:

```sh
cargo test --release --offline --locked -- --nocapture
```

15 tests pass: 5 existing P0 shape/validation tests, 10 new evidence-boundary tests.
The latter include eight context attributes rejected at both opening and settlement,
nine decision/observation perturbations, four invalid post-sequence cases, two
malformed metrics and unknown/interrupted closures on both train and holdout plans.

Positive witnesses use the audited P0 example values (owned synthetic numbers);
the local read-back verifier's records are fixture-authored constants, not live
environment measurements. Trust in that component is assumed. The checker cannot
authenticate fabricated read-back metadata/outcomes from a dishonest upstream
verifier; there is no cryptography, durable storage, external-event integration,
permissions, scheduler or production authority here. It validates binding only;
it does not establish that the independently supplied readings actually represent
the outside world. No model fitting is performed.
