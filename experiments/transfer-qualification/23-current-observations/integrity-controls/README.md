# Independent observations and effect witness (study 23)

For generated exclusive fixtures only. The only fresh policy inputs are the selected bits; the checker records source and output digests separately from the policy. Historical observations use a dedicated initial archive fixture. Full grant is checked before observing current state: the prescribed nodes are the first two by number of goal closures containing them, ties ascending ID; a partial grant yields zero fresh reads. A current-state measurement is one logical adapter probe plus a second read-only witness of the same selected row/file. The two policy probes cost 2/32, unavailable results never acquire a numeric score. Fixture construction, verifier I/O and prior acquisition are reported separately, not misrepresented as two OS calls.

The observer intentionally uses a separate **reset copy** from execution: this proves repeatable counterfactual utility on deterministic fixtures, not a live epoch lease, freshness under concurrency, cached first reads or a production optimization. Ambiguous statuses remain ambiguous even when the study's privileged checker sees physical effects.

For the outcome audit, the unchanged study-16 executor runs with its ordinary adapter. A transparent local wrapper records actual probe/write order; independent before/after readers bypass the adapter (regular file bytes or a separate read-only SQLite connection). Reconstructs dependency ordering, unique writes, unchanged source, whole output footprint, probes/effect checks, fault status, goal completion and utility; this is not a crash, recovery, security or timing benchmark.

Run from this directory, setting QUALIFICATION to the parent qualification directory:

    PYTHONDONTWRITEBYTECODE=1 python -m unittest -v test_integrity
    PYTHONDONTWRITEBYTECODE=1 python replay_witness.py "$QUALIFICATION"

12 negative/positive controls, including mutation of a hidden unprobed current leaf on each adapter without changing measured policy input. The standalone control uses 32 pre-existing generated file/SQLite fixtures and physically repeats all six orderings once normally and once instrumented: 192 ordinary vs 192 witnessed, all receipts equal. This is checker qualification, not additional fresh holdout evidence. Exact digest in controls.json.
