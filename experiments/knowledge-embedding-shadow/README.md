# Knowledge embedding shadow study (not a product feature)

This isolated study tests an optional multilingual retrieval hypothesis against
the repository's existing committed engineering evidence. It does not configure
Studio, register MCP tools, use a remote inference service, train or install a
model, change ranking in the product, or publish a receipt. **No promotion.**
Negative results are retained. The model weights, token vectors, package cache
and generated SQLite files are intentionally outside Git.

## Observed experiment (2026-12-24)

Source snapshot `fd2cfaea84ae6c16e0b7089b9d213d921c6a7760` contains 73 routes,
105 individually admitted records (52 bridge, 1 mcp, 52 universal). The corpus
reads only committed directory/shard blobs (each ≤64 KiB, ≤4 per scope), not
dirty files or private state. Query records were independently constructed
from disjoint hash-partitioned topics before any model result: 44 calibration
and 44 holdout cases, each 12 English and 16 Russian/mixed positive cases plus
16 negatives. Gold checks require exact record IDs, not just topic relevance.
These deliberately difficult paraphrases are not representative of the whole
existing exact lookup workload.

The 124 score-gap combinations (score .65–.95 by .01, gap 0/.01/.02/.03) were
calibrated only on the first panel; all 16 negatives had to abstain. Maximum
exact record hits selected .82/.01; 55 combinations were feasible. The
configuration was frozen (see observed-config.json) before opening holdout.
No final-panel tuning. Cosine ranking returns at most two distinct topics in
the requested component. This is a research scorer, not evidence authority.

| Exact record hit@2 | Calibration EN/RU | Holdout EN/RU | Holdout negatives abstained |
| --- | ---: | ---: | ---: |
| Portable exact current Rust/SQLite reader | 0/12, 0/16 | 0/12, 0/16 | 16/16 |
| E5 calibrated scope-only scorer | 10/12, 6/16 | 5/12, 0/16 | 15/16 |

All 88 requests returned empty through the old reader on these deliberately
hard panels; known exact-ID/topic controls and 15 Rust unit tests passed.
A descriptive empty-result fallback is therefore identical here, not a
general improvement or a deployed hybrid. The E5 holdout returned ten
incorrect records across positive queries and accepted a negative query.
The quality gate failed, despite six corpus tests, six pooling checks and
seven evaluator tests. Do not select or recalibrate on these opened panels.

CPU quantized batch 8 initially altered the same text by max absolute
0.0115103 depending on its neighbors/padding. Batch 1 yielded zero observed
drift in the same witness, fixed before scoring. On isolated Linux
x86-64 AVX512-VNNI CPU with ONNX Runtime 1.23.2, tokenizers 0.22.1 and NumPy
2.5.5, cold load 3.183s, 105 passage encodes 4.468s, 44 calibration queries
0.246s and 44 holdout queries 0.376s in a separate process (cold 2.512s).
Peak observed RSS 686272 KiB; no truncation. These are cloud measurements,
not native Windows latency or a claim that the user's PC supports the ISA.
Model and tokenizer together occupy 135429554 bytes on disk; not peak memory.

## Reproduce in an isolated cloud/dev directory

The upstream [MIT model](https://huggingface.co/intfloat/multilingual-e5-small/tree/614241f622f53c4eeff9890bdc4f31cfecc418b3)
is revision-pinned. Obtain its `onnx/model_qint8_avx512_vnni.onnx` and
`tokenizer.json` yourself, preserve leaf names in a separate model directory.
The reader checks size and source-declared LFS SHA-256 for both. It uses
CPU-only ONNX, local tokenizer, E5 query/passage prefixes and masked mean pooling.
No auto-download by these scripts. For reproduction only use pinned Python
packages above in a separate environment. Use a fresh output directory outside
the checkout.

```sh
python corpus.py --self-test
python evaluate.py self-test
python prepare.py calibration --repo "$REPO" --model-dir "$MODEL" --output-dir "$OUT"
python evaluate.py calibrate --catalogue "$OUT/catalogue.json" --panel "$OUT/calibration.json" --out-config "$OUT/frozen.json" > "$OUT/calibration-report.json"
python prepare.py holdout --repo "$REPO" --model-dir "$MODEL" --output-dir "$OUT" --config "$OUT/frozen.json"
python evaluate.py evaluate --catalogue "$OUT/catalogue.json" --panel "$OUT/holdout.json" --config "$OUT/frozen.json" > "$OUT/final-report.json"
```

The portable lexical comparison compiles the three verbatim production Rust
knowledge modules at the exact source SHA rather than copying source into Git.
Use an isolated clone at the snapshot (shallow history may report uncertain
provenance), copy portable-lexical/Cargo.toml, Cargo.lock, main.rs into a separate
project with main.rs at src/main.rs, and copy these exact source files into
src/dev_context/engineering_memory/: repository_knowledge.rs,
repository_knowledge_query.rs, repository_knowledge_rank.rs. Build/test with
Rust 1.100.1 `cargo test --locked --release` and `cargo build --locked --release`.
The 29 registry dependency entries match the actual source Cargo.lock.
Run the paired comparison with `python compare.py --repo "$BASELINE_CLONE" --binary "$BINARY" --output-dir "$OUT"` after both panels finish.
This harness calls the actual repository lookup and reads real committed
Git/SQLite content, but is not the Windows observer entry point.

## Next architectural gate

A different independently preregistered hypothesis is needed, e.g.
translation-to-English followed by committed route lookup or record-level
reranking on lexical misses only, with fresh calibration/holdout. Retain the
legacy exact precedence and scope, and reconstruct record provenance using the
authoritative reader rather than declaring a score to be evidence. WinML CLIP
is not an E5 text encoder; do not reuse media-specific queue/cache or assume the
existing generation endpoint qualifies embedding-only lifecycle. Managed
process admission, exact package hashes, cancellation, headroom and late result
discard must be separately qualified on Windows before any opt-in feature.
