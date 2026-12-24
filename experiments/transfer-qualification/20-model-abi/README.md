# 20 — Preserving an existing learned skill across a feature ABI

This is not a new random model. Reconstruct the prior 16-goal-order-transfer source and adapted 13×8×1 utility models from its published, independently verified actual file/SQLite training receipts. The previously frozen manifest hash and both model-content hashes match exactly; 234 source labels ×40 epochs =9,360 updates and 78 target labels ×20 =1,560 updates, original seed/order. No held-out outcome re-fitting, no new physical trials. Rebuilt local envelopes and all heldout predecision inputs were byte-identical across repeats. The new Rust loader binds format, skill/action and utility semantics, every feature ID/unit/revision and order, artifact content SHA from independently frozen review data, exact weight shapes and bounded finite numeric values. Bounded file reading precedes parsing; malformed metadata and incompatible inputs refuse, not guess. Explicit bijection allows a reordered adapter only if exact descriptors match. No implicit unit conversion or action remapping.

## Existing learned models

80 unchanged heldout cases ×6 orders =480 predecision feature vectors per model. Compare Rust to prior Python scorer (absolute error below 4.5e-16), native order to explicit reversed mapping (bit-for-bit equal). Deliberately lying about column order without mapping is a diagnostic only, never proposed as a permitted adapter.

| Existing model | Rust/Python choice mismatches | Explicit reorder choice mismatches | Naive reverse changes choices |
|---|---:|---:|---:|
| Frozen source | 0/80 | 0/80 | 34/80 (11 source, 23 target) |
| Target-adapted | 0/80 | 0/80 | 65/80 (28 source, 37 target) |

960 scored rows; no change in any correctly mapped selection. Model content SHA frozen 5455b20b013ce152b805bd6df1fb4892fc22f0ea56daf60ef0ba8404370e2236, adapted fe8d32c0ba52e58d93904c5aa8668516eab97aeb1bc68b8fa64966d74b85c538. Envelopes and inputs have separately committed digests in reconstruction-manifest.json; no generated runtime weights stored in Git. Review identity binds an exact artifact and report, not replacement weights. Original study 16 remains REVIEW_ONLY: adapted model did not beat strongest deterministic baseline and suffered source retention loss. This study demonstrates compatibility, not a new transfer performance claim.

Independent 13-group semantic artifact oracle tests explicit unit transformation vs changed semantics; a separate 8-group actual-gradient synthetic record-cost study shows a misleadingly good fit under wrong feature order and rejects that candidate with correctly mapped heldouts. Its initial contrary metric result is retained; correctness of mapping does not imply a metric gain for every model. Its synthetic labels are not measured OS latency.

## Reproduce

From this directory (default prior path is sibling 16-goal-order-transfer):
    python reproduce.py --out generated-a
    python reproduce.py --out generated-b
    diff -qr generated-a generated-b
    cmp generated-a/manifest.json reconstruction-manifest.json
    cargo test --offline --locked
    cargo run --offline --locked --quiet -- generated-a > result-a.json
    cargo run --offline --locked --quiet -- generated-b > result-b.json
    cmp result-a.json result-b.json
    cmp result-a.json result.json
    (cd independent-oracle && python -m unittest -q test_abi)
    (cd independent-learning && python -m unittest -q feature_abi_witness)

Scope: generated/cooperative owner data, diagnostic/lab loader, not native runtime, real games, user files, cryptographic trust, hostile concurrent path replacement, model activation, or new authorization. The independently expected digest must come from the trusted owner review, not the artifact itself. ABI semantics must be provided truthfully by the actual adapter; a shape/digest check cannot prove the meanings of falsely labelled values. No runtime promotion; code owner must qualify new adapters and heldout retention independently.

Final checks: 28 Rust test groups (17 loader, 3 frozen-panel shape, 8 independent) plus 21 independent Python groups =49. Independent review caught unbounded file reads before parsing and the internal evaluator accepting arbitrary unique triples/mixed split; loader reads are now explicitly bounded, and exact case IDs, split membership and six lexicographic permutations are validated. Fixed input digest already prevented altered panels in the CLI; the new checks protect the internal diagnostic as well. The independent test source loads regenerated local artifacts using REFLEX_ABI_GENERATED (defaults to generated-a); no embedded weights. Final source SHA256 lib 4b50349203bc1f84148e3e512739bd90e1e92be2c7fd2bd2531d1632115241b5, main a5171b7aef75ab0749d1b8f38bd05d079238aec1d177922534c433adf6a813dd; result 9c1f5ebacdc8a7872b046c0189ac4bb3e0b2c379aeccb0612328b970e2781aef.
