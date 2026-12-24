# Learned order selection: fixed fallback still wins admission

Two independent generated physical adapters (file workflows and SQLite), 200 episodes each, with matched nine-plan outcomes at budgets 4 and 7. A 50-parameter, two-head shared linear model learns expected independently verified completion and counted question cost. It selects a proposed order of read-only questions under explicit whole-pair affordability and separate bundle eligibility. It cannot grant an action, retry or mix evidence from two bundles. This research does not use or control Game X.

The registered conservative warm model, the native comparator, the matched target-only model and the shuffled-source control all selected **exactly the same decisions as the calibrated deterministic rule on all 320 held-out budget rows** (160 unique episodes). No conservative learned override is justified. Retention matches the previous rule, but that is not proof of retaining transferable learned competence; the gate simply declined to use the model. No model promotion.

| Adapter / budget | Fixed rule: verified completed / verified cases | Raw warm point: verified completed / verified cases | Fixed / point charged units | Warm conservative changes from rule |
|---|---:|---:|---:|---:|
| File / 4 | 26/76 | 19/76 | 117 / 63 | 0/80 |
| File / 7 | 19/76 | 29/76 | 85 / 161 | 0/80 |
| SQLite / 4 | 17/74 | 20/74 | 58 / 92 | 0/80 |
| SQLite / 7 | 22/74 | 31/74 | 133 / 159 | 0/80 |

Raw point diagnostics are exploratory (secondary decisions were frozen before outcome score). In SQL / 7, the warm point policy improved independently verified completion relative to the rule in 12 cases, worsened it in 3; paired mean utility difference is only partially identified at +0.021875 to +0.121875 because absent verified outcomes remain unknown. The paired seed bootstrap bound includes zero (−0.0671875 to +0.203125). The file / 4 point policy loses seven previously completed cases and gains zero against the fixed rule, despite buying less work. Do not select one favorable subgroup and activate it. Point choices compared with scratch and shuffled initialization also fail decisive statistical qualification in all budgets/adapters. Full paired comparisons and repricing at lambda=.25/4 are retained.

Why did the conservative gate decline? The raw warm point proposal differed from the rule in 38, 38, 36 and 55 cases (file4,file7,sql4,sql7). Zero predicted improvement margins exceeded even the calibration residuals 0.652/0.456/0.529/0.578. Disabled margins were selected on calibration only. This gate exposes a real model limitation on present evidence: insufficient accuracy for replacing a known fixed ordering rule reliably. A next, independently registered experiment should predict the independently typed per-question outcome/conditional information value and build a bounded exact planner from those predictions, rather than retuning these 320 rows or treating a plan-level terminal label as knowledge of each query.

Costs are normalized per adapter by 1/8; these are designated work units, not equal elapsed times, CPU loads, or hardware costs across adapters. Unknown completions are not failures. Both budgets for the same ID form one episode. The preregistered tests use disjoint seed offsets; an independent read of the actual generators did NOT establish the anticipated split-conditioned family shift in the protocol, so evaluation is honestly described as disjoint seeds from the same designed families in each adapter with distinct file↔SQL source-target adapters. No out-of-family generalization claim.

Owner-declared settled hint forces all policies to none; SQL intentionally contains stale/conflicting hints. Independent completion verification may return false or null even when predecision settlement hint is true. Do not infer success or recover automatically.

## Reproducibility
Python 3 standard library.
```
sha256sum -c runtime-registration.sha256
python3 -m unittest -v test_policy test_stages
python3 policy.py stage replay /path/to/FILE/proof/rows.jsonl /path/to/SQL/data/cases.jsonl
python3 policy.py train replay
python3 policy.py predict replay
cmp proof/freeze.json replay/freeze.json
python3 policy.py score replay
cmp proof/report.json replay/report.json
python3 diagnostics.py replay
cmp proof/diagnostics.json replay/diagnostics.json
```
Inputs are pinned in proof/inputs.json; frozen models in proof/models.json. Evaluation features and sealed labels are mechanically projected from canonical source JSONL; training and prediction read only dev/features. The prediction artifact records full per-plan outputs and all decisions (not necessary to publish as duplicate, reproducible from the pinned fixtures). Model SHA 00d7ff411a54a7fe8be2cab39a8030bd00c5189a55da3d4832a2ba204ab3c8bd and decisions SHA 133e60cde999677b7e70ab3ff0a2a828cfa2acf139e0bc8a841099273e527ed3 were communicated before evaluation outcome score. Report SHA 9ea1d409e02269853d78d347d6c3050dfbc913baabb17a16aabc9b1d66e92029. The post-freeze diagnostics only reprice and compare choices already frozen.

The registered-policy.py source preserves the initial evaluator as registered (sha256 2765d180bc07dcde65a530bbbfc422ad61c0628cc8defdb897cd8d5b61b04cc1, see registration.sha256). Its prediction stage raised TypeError because the local output dictionary shadowed builtin all. Before any evaluation decision freeze or score, that local was renamed to panel; neither model training, calibration, evidence validation nor policy selection was changed, and the existing model digest stayed identical. Runtime registration SHA of policy.py 312fbf5bc1a662717ee881b0a9385f0a16416b28a72cbee066134ce6ac8a24f3. Original registered code hash and fixed runtime hash are both preserved. The mechanically staged evaluator validates receipts for paid scope ordering, whole bundle affordability, eligibility and missing outcome metadata; it is not an independent physical evidence witness. Other agents independently audit physical fixtures and Rust replay.

No production edits and no proposed activation. Every future learned order must obey a separate owner authority and fresh evidence contract.

Compact per-budget decisions (no redundant model heads): proof/compact-file.jsonl and proof/compact-sql.jsonl, 160 rows each, plus proof/compact-schema.json and proof/compact.sha256. Each row is [episode_id,budget,[plan_indices in lexically sorted policy order]]. Regenerate after prediction with python3 compact.py replay. Exact Rust replay uses the full generated blind and decisions artifacts (model-head parity through the owner checker). The projected compact files can be compared byte-for-byte; they do not replace the pinned full decision hash.

Fourteen tests passed, including post-freeze metamorphic label inversion in every held-out row of a separate synthetic test panel (models and full decisions byte-identical), stale freeze tamper rejection, closed blind schema, and rejecting a budget row moved to a different split than its paired episode.
