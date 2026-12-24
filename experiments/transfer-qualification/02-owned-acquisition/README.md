# Owned acquisition, no product activation

See the [P1 report](../P1-REPORT.md) for the frozen fixture and scope. This crate uses the exact P0 model and contract with an in-process trusted owner fixture. One-shot dispatch and a read-back witness are confined to generated, disposable Linux files. There is no live Windows or Game X provider, no public adapter, no durable state and no security guarantee under concurrent external interference.

```sh
cargo test --release --offline --locked -- --nocapture
```

35/35 passed in the reviewed portable version, including 14 verified real-file labels fit with the same deterministic SHA on repeat, plus separate skeptical 4/4 controls after owner hardening. The two `.rs.txt` files document pre-hardening counterexamples, are not built or production code. Earlier counterexamples and separate classifier source are in `../owner-handoff/independent-skeptic/`.
