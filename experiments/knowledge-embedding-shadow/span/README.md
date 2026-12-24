# Literal source-span entailment shadow

Research only. Previous work showed that a passage relevance score may be
high even when a question's premise is wrong. This stage isolates support
for an explicit declarative claim (not general question answer generation).
No live tools, runtime, permission, action, model installation or remote
inference changes. A score does not establish an actual effect, current
provenance, or authorization. The current exact scoped reader remains
unchanged. All records are from the pinned public committed engineering
catalogue `fd2cfaea84ae6c16e0b7089b9d213d921c6a7760`; the source is not live.

1. Keep E5 candidate generation bounded at five individual exact-scope
   records (fixed score/ID order). Use the existing pinned E5 catalogue.
2. A registry exposes each record's statement and rationale as separate
   verified exact UTF-8 field spans (maximum 300 bytes each). Descriptors
   bind the component, record ID, topic, source snapshot, declared record
   commit/path, field, decoded-field byte offset/length and SHA-256. No
   concatenated sibling, generated quote, or arbitrary substring. Registry
   independently reconstructs literal byte content and rejects mismatches.
3. Score each candidate field as **premise**, claim as **hypothesis**, via
   a separate local NLI model. This is a statistical support estimate, not
   a fact checker. Accept one record and one exact field (not both merged).
   Compare to independently authored supported claim/acceptable field labels.
4. Check every accepted span through the actual portable exact Rust/SQLite
   reader by ID and compare literal field bytes/hash; retain the reader's
   native status (shallow history may report uncertain). Do not interpret
   path/commit metadata or NLI output as proven current runtime effect.

Official MIT [multilingual MiniLMv2 L6 NLI](https://huggingface.co/MoritzLaurer/multilingual-MiniLMv2-L6-mnli-xnli/tree/0a71e92a985b6e1ad1828cf67ce9c459639c1dca),
revision `0a71e92a985b6e1ad1828cf67ce9c459639c1dca`, official ONNX assets:
- `onnx/model.onnx`, 428127016 bytes SHA-256 `79f8cda2b1230585a95ea0514a6f1bd21c5c986ba0529bb3261213a3e195fa6e`
- `onnx/tokenizer.json`, 17082854 bytes SHA-256 `b2116c05e7305eea30394284760789681c5b3440dd4cd9a8c77539da68f9e8a6`
- `onnx/config.json`, 921 bytes SHA-256 `e08b628c4d46c8601dda34ddb40a7857e5961870b80482382d420db6dfb6e00e`, label mapping 0 entailment, 1 neutral, 2 contradiction.

Predeclared calibration before any new result: threshold entailment
{.50,.70,.85,.95,.98} × max contradiction {.05,.15,.25} × record margin
{0,.05,.10}, 45 configurations. Rank separate literal spans, select the
best entailment field per record, require entailment exceed both other
classes, contradiction at/below max, record margin; field/record ties
abstain. No fallback to a different convenient field or record. Cal gate
requires at least one exact record+acceptable field and zero wrong positive,
negative or foreign accepts. Select maximum correct then conservative fixed
thresholds. Freeze before opening final model results. Final pass requires
>=50% exact record+acceptable field among positives and zero negative/wrong
or foreign accepts; a pass remains shadow-only. Report candidate recall,
correct span counts, both members of paired claim group, topic distributions,
EN/RU and negative acceptance separately. Do not select or refit after final.
A negative claim can use one changed fact or unsupported detail to test
answer acceptance; it does not mean relevant corrective evidence is useless.
If no feasible calibration rule, save the measured rejection and leave final
unopened. Models, raw probabilities, SQLite state and outputs outside Git.

Frozen input SHA-256 before NLI scoring:

| Panel | Gold | Blind |
| --- | --- | --- |
| Calibration | `37e21ef5da03c5bf3b55072a0538cec929e58c38ba09b704a4b5c6d84e52c99b` | `1d46ef9f5d08db664b2aec6e9b1719b3f61e26deb33580737da9e057d220625a` |
| Final | `89fcacfb54bb69aac4baaa709b7c05fcecc5e3e47850645523897bdbae1ddc96` | `c879818c9f573bf7a9c2a51c82bdf35c900790aa7337582e45a195012a39677e` |

Calibration 24 claims/12 distinct paired topics (9 multi-record, 8 RU/mixed
pairs, 4 EN, 8 statement and 4 rationale gold fields). Final 28 claims/14
distinct paired topics (all five eligible multi-record topics in the final
hash partition, 9 RU/mixed/5 EN, 9 statement/5 rationale gold fields).
Disjoint topic hash halves, one supported and minimally altered unsupported
claim per group. Neutral IDs, shuffled order, blinded id/scope/claim only.
This deliberately small finite catalogue study is not general NLI
classification performance or a representative sample of actual user traffic.

Structural witness independently through the actual portable exact reader:
105/105 scoped IDs returned exactly one admitted record; all 210 literal
fields and declared reference/commit matched registry bytes/hash. All 210
self-consistent forged text/length/hash mutations refused. Native reader
returned 97 `uncertain` and eight `superseded` statuses on this shallow
historical source snapshot, not current live knowledge. NLI cannot upgrade
those statuses. Reproduction: `python3 audit_source.py --repo "$SOURCE_AT_FD2"
--binary "$PORTABLE_BINARY"`.

## Observed result

Calibration selected one of 27/45 feasible fixed rules: min entailment .85,
max contradiction .05, record margin .10. 6/12 cal positives exact-field
correct (EN4/4 RU/mixed2/8), 12/12 negatives abstained. Frozen SHA-256
`70039ac9dfc34721c7154d21809586418fe5688f01b672229d19b6ccf2a1b470`.
No tuning on the final panel.

| Stage | Calibration / 12 positives | Final / 14 positives |
| --- | ---: | ---: |
| E5 candidate contains gold | 11 | 13 |
| NLI top record and correct field before gate | 10 | 9 |
| Exact field accepted by frozen gate | 6 | 1 |
| Original portable scoped reader exact hit | 1 | 1 |
| Negative abstention by frozen NLI gate | 12 / 12 | 13 / 14 |
| Both paired outcomes correct | 6 / 12 | 0 / 14 |

**Failed gate.** Final one correct RU/mixed positive, no EN positive
accepted, 13 positives abstained. One negative was falsely accepted (same
pair as the correct positive), zero wrong-positive or foreign selections.
The correct field was top-ranked within the gold record in 12/13 cases
where E5 supplied the gold record; the model chose the correct field in
all nine cases where it ranked gold first. That does not establish semantic
support: in one critical pair the model accepts both the true and changed
claim against `build-from-target-01`'s same verified statement. The literal
statement says the original recovery used the **active** runtime as its
observer. Positive claim says active; negative substitutes **separate**.
The exact field hash and bytes were correct for both, but NLI scored false
premise entailment 0.96460 (contradiction 0.02508) and true 0.98425
(contradiction 0.01296). Thresholding alone cannot make this a reliable
fact verifier. This is post-frozen diagnosis, not a basis for a model or
threshold change on this final panel. Next distinct experiment: explicitly
bind typed source/actor/time/value/polarity conditions and reject mismatch,
with new paired labels and literal support, not inferred permissions.

Actual portable exact reader produced one correct exact hit per panel and
zero negative returns; nonempty original lookups must remain intact. All
240 cal and 264 final candidate-field descriptors independently matched
reader bytes/hash and declared provenance (42/50 unique scoped records).
Native status of cal candidate records 39 uncertain, 3 superseded; final
44 uncertain, 6 superseded. No accepted record can upgrade native status.
Local CPU NLI pair compute: 3.756s/240 cal pairs, 3.823s/264 final pairs
(~0.14–0.16s/query for bounded candidate verification), no truncation;
E5 encoding .191/.218s, NLI cold load 2.63/2.24s in these runs; synthetic
smoke peak RSS 1596052 KiB. No native Windows latency or supported user
workflow claim.

## Reproduction

Use parent study instructions to regenerate the byte-exact E5 catalogue and
build the actual portable Rust/SQLite reader at the pinned source snapshot.
Obtain the official model assets yourself (leaf names model.onnx,
tokenizer.json, config.json); no weights in Git. Use previous pinned Python
packages locally in an isolated cloud/CPU environment.

```sh
python3 source.py -v
python3 test_nli.py
python3 prepare.py --self-test
python3 evaluate.py self-test
python3 audit_source.py --repo "$SOURCE_AT_FD2" --binary "$PORTABLE_BINARY"
sh reproduce.sh "$SOURCE_AT_FD2" "$PORTABLE_BINARY" "$PARENT_OUT/catalogue.json" "$LOCAL_E5" "$LOCAL_NLI" "$FRESH_OUT"
```

The preparation integration reuses the previous exact retrieval helper.
Validation: 11/11 source registry, 28/28 NLI, 2/2 preparation and 7/7
evaluator unit tests (48 total), four separate synthetic CLI controls.
Independent preparation review also exercised eight synthetic scope, tamper,
ordering and malformed/truncated score cases. A second full run gave
13 byte-identical artifacts: both scored and joined panels, both catalogue
lists, both original-reader and literal-span readback reports, the frozen
config and the two evaluation reports. No refit or selection after final.
