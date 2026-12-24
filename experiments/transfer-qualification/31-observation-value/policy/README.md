# A trained read suggestion must beat buying more or less information

A small, preregistered review on 640 generated, physically instantiated file/SQLite episodes. The observation policy forecasts the **incremental value of a full permitted path** (get a fresh observation, then let a separate authorized adapter use it); the experiment does *not* say that reading alone completes work. All advice is offline; no unattended or Game X execution.

| Frozen conservative model | File target | SQLite target |
|---|---:|---:|
| Held-out assigned / eligible / completion-unverified | 128 / 80 / 9 | 128 / 91 / 3 |
| Warm / scratch / shuffled-source suggestions | 2 / 0 / 0 | 29 / 9 / 8 |
| Trained minus calibrated fixed rule: possible mean utility difference | −0.05432 to −0.00745 | −0.02348 |
| Paired seed bootstrap limits with unknowns | −0.08902 to +0.02946 | −0.04037 to −0.00944 |
| Trained minus scratch: possible mean utility difference | +0.00257 | +0.01492 to +0.04617 |
| Paired seed bootstrap limits with unknowns | −0.00080 to +0.00852 | −0.01789 to +0.07691 |

A reused rule from SQLite, without file target training, did better than the file-adapted model on this artificial evaluation (mean difference in favor of the unchanged source rule +0.02193). Conversely, on SQLite, adaptation generated more useful recommendations than shuffled source initialization but lost to a simple threshold and always buying the observation. The best deterministic competitor bought 38 file and 47 SQL observations. These are **cost-weighted comparisons at lambda=1**, not comparisons at identical hard query quotas. Net differences in this table are complete outcomes *minus charged logical work* within one adapter, never CPU milliseconds. On the SQLite holdout, where both policies made the same choice on all completion-unknown disagreements (there were zero such disagreements), the rule had higher net utility than the trained policy on 12 cases, lower on 8; the 108 remaining cases had equal utility or identical decisions. There is no claim of improved skill transfer, no promotion, and no new learned policy in production. Zero exact 8-feature overlaps with native development in both eval panels does not make these out-of-generator tests.

## Reproduce from the two canonical fixture files
Python 3 standard library only. Use the common-gated file rows (not the original permission-only variant); 14 training, 9 calibration and 21 file evaluation rows changed from eligible to refused by requiring a known latest attempt. SQL and file costs use different work primitives, each divided by 1024. The policies are not priced or compared across domains as if those primitives measured the same duration.

    sha256sum -c registration.sha256
    python3 -m unittest -v test_policy test_stages
    python3 policy.py stage replay /path/to/file/common/rows.jsonl /path/to/sql/data/cases.jsonl
    python3 policy.py train replay
    python3 policy.py predict replay
    cmp proof/freeze.json replay/freeze.json
    python3 policy.py score replay
    cmp proof/report.json replay/report.json

The input, development, blind-view, model, decision and sealed-label digests are recorded in proof/freeze.json. Check the original file/SQL JSONL hashes against proof/inputs.json before replaying. The registered evaluator plus staged canonical physical fixture files reconstruct all omitted intermediate JSON. The conservative warm policy parameters are in proof/models.json (adapter key, then warm_conservative). A null margin is an always-defer gate. The one-sided calibration residual is a domain aggregate, not a per-case confidence interval. Eligibility must still be checked by the owner at time of use. Result is evaluation only, never permission to act.

Mechanically splitting JSONL necessarily parses labels in the staging step; only the scoring stage consumes held-out label *values* for decisions' evaluation. Reversing every test completion on an independent synthetic panel changes the sealed-label digest but leaves fitted coefficients and every recommendation byte-identical. Model and ordered recommendation digests were separately communicated before the original scoring step. Report hashes are integrity checks, not independent signatures or new real-world evidence.
