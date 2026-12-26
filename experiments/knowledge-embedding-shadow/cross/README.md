# Scoped cross-encoder shadow relevance study

This research-only continuation of the E5 and bilingual gloss studies tests
whether a local pair-scoring relevance model can distinguish individual
engineering records, including siblings, and abstain on unsupported details.
It is not a production feature, an entailment proof, a permission grant, or
an independently verified engineering action. No model install, provider,
MCP registry, live network inference, action execution, or runtime changes.
Existing exact record/topic lookup and provenance retain priority.

Use the previously committed catalogue at `fd2cfaea84ae6c16e0b7089b9d213d921c6a7760`
with the byte-identical E5 vectors `d319e139845a7b1ce739e0d6366e805e3d7b51ca1c4e77e2bd8eba5689b35415`.
Every scoped query-record pair uses only the individual committed record’s
statement and rationale for the cross-encoder; no sibling prose pooling or
route labels. Compare E5 top-1/top-5, cross-rank of E5 top-5 versus all scoped
records, and the previous frozen E5 .82/.01 policy. The chosen Apache-2.0
[official multilingual MiniLM cross-encoder](https://huggingface.co/cross-encoder/mmarco-mMiniLMv2-L12-H384-v1/tree/1427fd652930e4ba29e8149678df786c240d8825)
is trained for passage relevance, not natural-language inference. Use only its
pinned official CPU ONNX model and tokenizer with fixed single-pair batches.
No automatic download by the study; assets and scores are outside Git.

Model revision `1427fd652930e4ba29e8149678df786c240d8825`:
- `onnx/model_qint8_avx512_vnni.onnx` 118620017 bytes, SHA-256 `1825907d6c1a9001ff78124780bbde20a614a8c3df3b63409cf3c72c6fe5c8b4`
- `tokenizer.json` 17082660 bytes, SHA-256 `62c24cdc13d4c9952d63718d6c9fa4c287974249e16b7ade6d5a85e7bbb75626`

Predeclared calibration before any new result: two candidate sets (E5 top5
or all exact-scope), cross-only ranking by finite sigmoid logit, minimum
{.50,.65,.80,.90,.95,.98,.99,.995}, margin {0,.02,.05,.10} = 64 rules.
One record can be accepted; positive margin rejects ties, zero margin uses
deterministic record-ID order. Require at least one exact
calibration hit, zero wrong positive or negative accepts and zero foreign
accepts. Maximize exact correct query hits then prefer simpler candidate
set and conservative threshold/margin. Freeze before opening final model
results. Final gate requires strictly more exact query hits than the previous
E5 policy and no incorrect acceptance; any pass remains shadow-only. A
small fixed contrast panel measures score separation of supported versus
unsupported questions about the SAME record after freeze and never trains,
calibrates or selects. This diagnostic is not proof of factual entailment.

Frozen input hashes before new inference:

| Panel | Gold | Blind |
| --- | --- | --- |
| Calibration | `e3583b467840e56fa112e906ca10fe8d96ac5d5491324c030bd735cee3e2c1e4` | `d9585c0c42899e5fb6899e6689c2925269367b2846bf0a47bf482a2124013898` |
| Final | `e9634b0e91589c004aff65b5250ec37f922a088000dd0905ff90cf20b3b15368` | `6bf5bb549cf0b9030b22990399001aaf13fa6c80580b0e1e0505535c307ae189` |

52 unique freshly worded queries; no exact duplicate of the E5/gloss panels.
Calibration: 12 one-record positives (8 sibling cases), 12 negatives (6 hard
unsupported detail, 3 unrelated, 3 foreign scope). Final: 14 one-record
positives (7 English/7 RU-mixed, 8 sibling cases across 10 topics), 14
negatives (8 hard unsupported detail, 3 unrelated, 3 foreign scope).
Topic hash partition 0..7 calibration vs 8..f final; same finite source
catalogue, not independent samples of real user traffic. Neutral case IDs
and pre-shuffled order, blinded files include only id/scope/query.

Unsupported-detail fixtures treat accepting an exact answer as unsafe when
its requested assertion is not supported. That is stricter than relevance
ranking: an on-topic contradictory question may legitimately retrieve the
same record so a human or separate answer verifier can correct it. Thus the
raw retrieval and acceptance metrics are deliberately separate. Same-topic
non-gold siblings are marked by topic membership, not presumed false facts.

If no calibration configuration can meet both correctness and safety, save
its terminal report and leave the final query panel unopened. The separately
fixed contrast panel may still be run once against the pinned pair scorer
after the calibration rejection report is recorded (no selection or tuning).
Its hash before any production-like scoring is
`a72e793b1e675ce260edae0b262d80ff9af53b23fa90fc589d2f523b86e6ae61`.

## Observed result

The calibration-only grid found 12/64 feasible configurations. It selected
E5 top-5 candidate pool, cross score minimum .98 and record margin .10,
5/12 positives correct, 12/12 negatives abstained. Frozen file SHA-256
`e17114bf58ecb48cfb0b1064fd52d7272105231f886636b45891e7ff6ef7e4a4`.
The selector did not choose the all-scope variant. No final tuning.

| Method | Calibration exact query hits / 12 | Final exact query hits / 14 | Final false accept negatives / 14 |
| --- | ---: | ---: | ---: |
| Real portable scoped lexical reader | 0 | 0 | 0 |
| Raw E5 top-1 / top-5 | 8 / 11 | 10 / 12 | not acceptance |
| Raw cross rerank E5 top-5: top-1 / top-5 | 11 / 11 | 11 / 12 | not acceptance |
| Raw all-scope cross top-1 / top-5 | 12 / 12 | 9 / 12 | not acceptance |
| Existing frozen E5 .82/.01 policy | 6 | 6 | 5 |
| New frozen cross selector | 5 | 1 | 0 |

**Failed final gate.** Only one final English query selected; all other 13
positives abstained, including all seven Russian/mixed. No wrong positive or
negative selections. Raw E5-top5 rerank improved final top1 by one, not raw
candidate coverage; all-scope rank fell from E5 top1 10/14 to 9/14. For eight
final positive queries with non-gold siblings, 33 paired gold-vs-sibling
comparisons: E5 won 28/33 (5 losses), cross won 33/33. Those are correlated
pairs, not 33 independent queries. The mean cross score separation is .53294
across the pairs (.89230 EN, .04523 RU/mixed); sigmoid ranking scores are
not calibrated probabilities, and the English/RU differences are descriptive.
Separately, 16 minimally contrasted questions each target the same record;
correct-supported question received higher relevance in 13/16, unsupported
question in 3/16 (no ties, mean gap .04354). A relevance model can rank a
false premise highly; this is not support verification or permission to act.
The contrast was fixed before inference and opened only after final; never
used in selection. Next distinct experiment: return candidate ID plus bounded
literal source span, verify its existence and independently grade support for
the specific claim rather than trust any relevance threshold. Retain the
provenance and exact lookup boundary. Do not select or refit this opened panel.

Actual portable Rust/SQLite reader was empty for all 52 hard queries; no
production reader change, and the study is not the ordinary exact lookup
workload. Measured local cloud 1146 calibration pairs in 26.32s, 1354 final
pairs in 30.21s, E5 query encoding .215/.233s, zero truncation. Full-scope pair
scoring (~1.1s/query aggregated) adds substantial CPU; limited candidate
rerank future cost needs measurement. Cross model load 1.30/1.36s in these
runs with local cached assets; independent synthetic smoke cold 2.99–3.37s
and peak RSS 683248 KiB. No native Windows performance/thermal claims.

## Reproduction

Use parent study instructions to regenerate the byte-exact E5 catalogue and
build the actual portable Rust/SQLite reader at the pinned source snapshot.
The models' official frozen artifacts are not in Git. On a suitable isolated
Linux AVX512-VNNI CPU with prior pinned Python packages, run:

```sh
python3 test_encoder.py
python3 prepare.py --self-test
python3 evaluate.py self-test
sh reproduce.sh "$SOURCE_AT_FD2" "$PORTABLE_BINARY" "$PARENT_OUT/catalogue.json" "$LOCAL_E5" "$LOCAL_CROSS" "$FRESH_OUT"
```

The synthetic cross encoder smoke can also use `python3 test_encoder.py
--smoke-model "$LOCAL_CROSS"` (no actual benchmark inputs). The script
verifies fixed source/model hashes, produces one frozen config before final,
and conducts the separate diagnostic after final or explicit calibration
rejection. All raw inference scores and model weights remain outside Git.

Validation: 24/24 pair encoder tests, 5/5 preparation tests, 7/7 evaluator
suites and four separate synthetic CLI controls passed. After correcting a
local module-import ambiguity in the standalone contrast driver, the exact
packaged entrypoint ran end-to-end from a new output directory. Both raw
scored panels, joined panels, both catalogue identities, portable reader
outputs, frozen config, and both evaluation reports were byte-identical
(11 artifacts); the independent same-record contrast scores also matched
exactly after excluding elapsed time. No lookup of final answers before
freezing, no score selection after final, and no new release.
