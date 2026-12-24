# Paired Russian-query / English-gloss shadow diagnostic

Research only. The source and encoder are the exact parent E5 experiment; no
production ranking, MCP registry, runtime, permission, model installation or
live network inference changes. Do not treat a score as authorization, actual
provenance, or a verified engineering effect. Existing scoped exact lookup
retains its complete ordered result and status, including historical records.

This continuation tests whether a faithful English gloss can improve candidate
recall and whether a conservative per-record re-ranker can recover correct
historical siblings without accepting unsupported queries. A bilingual agent
translated only ID/scope/query rows, without access to gold IDs, source records,
model results or evaluator. These are **human/agent-authored translation
controls**, not a shipping translation model or a latency measurement. The
frozen corpus is `fd2cfaea84ae6c16e0b7089b9d213d921c6a7760`; the exact parent
embedding catalogue SHA-256 is
`d319e139845a7b1ce739e0d6366e805e3d7b51ca1c4e77e2bd8eba5689b35415`.
The two panels are newly phrased, topic-hash split 0..7 / 8..f, but bounded
by the same public source records. Some records appeared in earlier studies;
this is not independently sampled live user traffic. Sibling-heavy panel
counts are not independent topic-level observations.

Before inspection of any new model results: 16 calibration queries, 10
positives (six sibling cases), six irrelevant negatives; final 20 queries,
12 positives (ten sibling cases among six topics), eight difficult negatives.
Calibrate only on calibration. Compare original E5 candidate recall, gloss
candidate recall, and the original frozen E5 .82/.01 two-distinct-topic policy.
Only one record may be accepted by the new ranker: do not discard individual
siblings before ranking. No wrong positive record or negative may be accepted
on calibration, and abstention is a valid outcome. Select on calibration only;
then freeze one configuration. Final must improve exact-record hit count over
original E5 while accepting zero negatives/wrong positives; failure is a
negative research result. A pass in this small panel is also shadow-only.

Keep all generated vectors, scores, SQLite state and model weights outside Git.

Frozen input SHA-256 (before inference):

| Panel | Gold | Blind | English gloss |
| --- | --- | --- | --- |
| Calibration | `393a486725e3ce1134ad89e9defcac47b7202c10107b7c6cf52a155222792b39` | `29e403cdf26006a55cf4a0693477b9b49ce77165c8e2d7eb223016646da774e3` | `a05e490acb42fb1bbfeb21edbb6038a08656010dc1dea22145e6c8bed4c293d5` |
| Final | `eb01dcdca04aea0fa3bdbe8c09be2f4437fc48522dc00a19c750f66553a47e3e` | `24c32c96ef449d3c15aaa98fea0becb7b3991f27cfaad56a9714d9f8b9c7e268` | `b62222eba3ffc4395884d71b0ef17a02c21e9d3957e6f5df06c94dad5113e158` |

All 36 queries are distinct, and none exactly duplicates the parent E5 panels.

## Observed result

The 2976 fixed candidate/weight/score/margin combinations used only the
calibration panel. 384 had at least one exact correct selection and no
incorrect selection. Chosen configuration: original top-5 candidate pool,
0 English semantic weight, 0.1 English per-record lexical feature weight,
minimum 0.74, record margin 0.02. Freeze SHA-256
`93e14de1ea1c6e66d91c3f9563dfb962fc3e50987eb20df686e40dc6e931cc35`.
The large grid relative to 16 calibration cases creates a substantial
selection-variance risk; no recalibration on these opened final queries.

| Method | Calibration exact hit queries / 10 | Final exact hit queries / 12 | Final negative accepts / 8 |
| --- | ---: | ---: | ---: |
| actual portable original Rust/SQLite reader | 0 | 0 | 0 |
| actual portable reader with English gloss | 0 | 0 | 0 |
| unfiltered original E5 top-1 / top-5 | 6 / 9 | 2 / 7 | not an acceptance rule |
| unfiltered gloss E5 top-1 / top-5 | 7 / 9 | 4 / 11 | not an acceptance rule |
| original frozen E5 .82/.01 | 2 | 1 | 2 |
| frozen paired shadow single-record selector | 3 | 0 | 0 |

**Failed gate.** The gloss improves raw exact record candidate recall on
this final panel (7/12 to 11/12) and topic recall top-5 (9/12 to 11/12);
raw gloss top-1 hits the topic in 9/12 but the exact record in 4/12. The
frozen selector abstains on every final case including all positives, so
safety is not evidence of useful retrieval. The selector did not choose
English embeddings (it selected original candidates with English exact-term
features). That is not evidence that gloss cannot help a different fixed
retrieval architecture. Do not select or refit based on this panel. Hard
final negatives often share topic vocabulary. Lexical overlap is not an
entailment verifier. Next experiment should separately verify candidate
support and sibling disambiguation using a genuinely held-out intent set,
not lower an acceptance threshold or promote these research artifacts.
Original/English real scoped lexical reader was empty for all 36 difficult
queries; exact-ID control `bridge:mcp-exact-reader-drift-01` still returns the
expected record and foreign `universal` returns empty (shallow provenance
uncertain). No claims about ordinary exact lookup traffic. No new runtime or
configuration changes, no model provider, no new permissions, no native
Windows model benchmark.

## Reproduction

Follow parent README to regenerate the byte-exact pinned E5 catalogue and
build an isolated reader from the three exact committed Rust files under
`src/repository_knowledge*.rs`. Use the same model and Python packages in
an isolated cloud environment. With one CPU thread for BLAS and OMP:

```sh
python3 evidence.py --self-test
python3 evaluate.py self-test
sh reproduce.sh "$SOURCE_AT_FD2" "$PORTABLE_BINARY" "$PARENT_OUT/catalogue.json" "$LOCAL_MODEL" "$FRESH_OUT"
```

The script opens the final inputs only after successful calibration and
freeze. Every output directory must be new. Only committed source and
synthetic/public engineering fixtures are read; scores are research-only
and never passed to an action execution path. Raw embeddings and per-record
score files are not included in the repository.

Calibration allows one of multiple supported record IDs for some intents
(17 acceptable IDs over 10 positive queries); final has one exact gold ID per
positive. Hit counts above are query-level any-gold hits, not recall of all
17 acceptable calibration IDs. Repeating the entire model preparation and
frozen evaluation gave byte-identical calibration and final joined score
panels, both catalogue identity lists, both portable-reader comparisons,
frozen config and both reports (nine artifacts). Wall-clock timings are not
part of those byte comparisons.
