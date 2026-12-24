# Independent audit of bounded current observations

No imports from the candidate planning, scoring, training, or execution package. The offline audit is never a policy input. It checks generated scope, capacities, consent, old/current observed bits and a clean, deterministic fixture model for all possible order receipts. This refutes indexing/accounting mistakes; it does not replace physical readback, verify arbitrary live files, or prove trustworthiness against a malicious producer. See the parent experiment's physical witnesses. The separately captured run-a pin predates the presence of eval-receipts.json and report.json in that folder, not necessarily every holdout syscall.

Run with Python standard library (from this directory):

    python -B -m unittest -v test_independent_score
    python -B verify_study23.py /path/to/expanded-run --choice-pin 2bd964a9c55ab1b5a6c4992585c3f128dcc732bb092a3bcdb34af9a129eb82fb

The auditor independently validates safe statuses and byte-derived goal progress across 768 fit receipts, 768 holdout receipts and the 256 repeated chosen receipts. It checks the conservative fixed-case and paired-case denominators, counts probe cost even when the outcome is unresolved (no fabricated utility), and ensures the comparison of fresh and stale policies charges the paid probes even when both choose the same order. For a common complete verified panel only, the counterfactual ceiling enumerates all six actually executed orders, chooses their *observed* best and subtracts the full fixed price of two current observations. This ceiling is deliberately unavailable at decision time; it does not apply to plans that sometimes abstain from buying observations, to a different utility scale, or to unresolved cases.

Results on this generator: even the ideal paid chooser's mean maximum net gain over the no-new-probe weight rule was negative in both adapters (file -0.05815 on 52 cases, SQLite -0.05633 on 54). The deterministic weight rule tied the measured optimum in 50 and 53 cases respectively. Better information can matter on individual cases; it cannot overcome this specific purchase price when bought on every such case. Avoid selecting future test cases by past evaluation outcomes.
