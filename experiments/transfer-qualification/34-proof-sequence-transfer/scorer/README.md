# Compact native numerical replay and diagnostic ceiling

The two-head 25-term, 50-parameter linear scorer is the exact Study 34 frozen research model for selecting a read-order proposal. `scorer.rs` is standalone dependency-free safe no-std Rust. There is no allocator, external call, action, model promotion, or second runtime. Strict plan names and feasible first-pair budget, owner no-new-read settlement hint, profile and weights binding, finite feature bounds, exact calibrated margin and fallback. The owner must independently validate the full route and physical effects; the numeric layer only returns a shadow proposal. Trust reference comparison is not authentication. Never load these coefficients for an unqualified adapter.

Compensated summation matches the Python 3.12 ordered finite products. Six tests and Windows GNU library cross-compilation passed (not native execution). `check_frozen.py` opens only models.json, blind.json and decisions.json after checking their frozen SHA-256. All 640 point/conservative choices and 4,184 binary64 numeric heads exactly match the frozen Python decisions (320 independent case-budget rows from 160 distinct held-out IDs across adapters).

```sh
rustc --edition=2021 -Dwarnings --test scorer.rs -o /tmp/scorer-tests
/tmp/scorer-tests
rustc --edition=2021 --target x86_64-pc-windows-gnu --crate-type=lib -Dwarnings scorer.rs -o /tmp/scorer-win.rlib
python check_frozen.py ../policy/proof
```

If intermediate blind/decisions JSON are omitted, reproduce them from the canonical adapter rows through the policy stage/train/predict instructions before running parity; do not score or choose different weights for this check.

`ceiling.py` runs after frozen scoring. It reports bounds on the **hindsight** best feasible plan for each test case as well as a hindsight fixed-plan comparator (unaffordable/ineligible first pair or settled hint maps to none), separately for both budget panels at three cost weights. A missing terminal verification gives completion in [0,1] and charges the known work; choosing the observed best possible plan using postdecision outcome information is not a deployable policy. Positive headroom is a property of the constructed dataset, not evidence that predecision features are sufficient to recover it. No labels from this ceiling are used for tuning or training. Do not compare absolute logical cost across domains or infer hardware speed.

```sh
python ceiling.py ../file/proof/rows.jsonl ../sql/data/cases.jsonl
```
