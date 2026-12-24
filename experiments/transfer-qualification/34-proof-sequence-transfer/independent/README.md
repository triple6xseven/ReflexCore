# Independent Study34 audit — paired proof routes, charge-aware learning

All evidence concerns generated owned file and SQLite fixtures and pure read
advisory. No private data, external documents, game controls, live skill
activation or production mutation/permission is involved.

Run: python bundle_counterexample.py

The minimal unsafe composition: point answers [true, false, false, true]
for two alternative bundles. The asset in the first bundle and metadata in
the second each look correct but the full physical file readback and
independent SQLite join show no valid bundle. Genuine same-bundle controls
pass. Another SQLite fixture reads a positive asset at revision 1 and
positive metadata at revision 2; neither revision actually holds a valid
complete bundle. Treating separate positives as one coherent proof is
unsound.

## Reconstruct all matched receipts

    python -m unittest -q test_bounds.py
    python physical_recheck.py file FILE_SHAPE_SCRIPT FILE_ROWS FILE_WITNESSES
    python physical_recheck.py sql SQL_SHAPE_SCRIPT SQL_ROWS SQL_RECEIPTS

These checkers import only the fixture generation/initialization functions,
not their tested policies or outcome verifiers. Rebuild each generated
initial state and independently read its actual bytes and SQLite rows,
including actual SQLite authorizer denials. Reconstruct every plan
counterfactual from its fixed ordered same-bundle predicates, validate
scope/order, full pair affordability before beginning, actual attempted
read charges, early refusal, distinct fallback, terminal write refusal and
published terminal witness. They check predecision feature values from the
stored historical descriptor/DB, never use current truth or outcomes as
features. All 400 matched states (200 episodes per adapter, each evaluated
at budgets 4 and 7) and 7,200 trace/charge/verification records match.
Those 7,200 are potential branches on the same 400 independent generated
episodes, not 7,200 independent observations. This audit independently
reconstructs the results from recreated initial fixtures and verifies the
full receipt content. It does not directly observe historical original
processes or replace the physical branch verifiers.

File: 5,232 actual recorded logical attempted reads, 9,179 charged units,
including 2,364 charged non-positive/unknown reads, 180 null terminal
records (ten episodes). SQLite: 5,025 reads, 8,884 charged units, 2,126
non-positive/unknown reads, 216 null terminal records (12 episodes); 56
valid-proof plans refused to overwrite an occupied destination. SQL's
settled flag deliberately includes two stale owner-declared no-new-read
hints (36 plan records across budgets, all with final false); every
policy continues to refuse any new read/write in these cases. No read is
a proof of terminal success. Each adapter uses its own logical budget;
the units are not measured timing, power, CPU or cross-adapter work.

## Independent fitted-model and frozen-choice audit

    python learner_check.py FILE_ROWS SQL_ROWS LEARNER_PROOF_DIRECTORY

The check independently reconstructs the staged dev/blind/sealed
partitions from the pinned source rows; verifies the pinned evaluation
choices and results hashes; fits all native/scratch/warm/shuffled models
via precomputed weighted sufficient statistics (Gram matrix and weighted
target cross-products), not the trainer's row gradient loop. Episode
weighting remains one unit across both budgets and all verified feasible
plans. Source fit effective counts: file 70 episodes / 900 eligible known
plan labels, SQLite 68 / 764. Fixed 48 source / 16 target updates.
All 400 weight entries match to within 2.1e-16; all 4,160 held-out plan
choices match, including full comparator gates, independent calibration
rule selection and margin/residual recomputation, primary 20 paired
identification comparisons and 40 bootstrap endpoints. We observed each
freeze pin and final report afterward; the executable staging and fit
separate views/labels, but this is not a claim that arbitrary processes or
fixture authors never had access to evaluation artifacts. Source shuffle
preserves the sample and update counts, not necessarily every weighted
label moment when per-episode admissible-plan counts vary.

Warm conservative chooses the exact calibrated deterministic rule in
every held-out budget/domain cell, hence no primary learned advantage or
qualification. Equal choices cancel even when outcome is unavailable;
different unknown outcomes preserve bounds and known fees. This is
generated-seed holdout within each adapter family and cross-adapter
transfer between two designed physical fixture generators, not a held-out
live application/game or proven real-world distribution shift. None of
the trained candidates should be activated.

## Pure route contract

Compile the pinned Study32 facts.rs and Study34 route.rs, then build
the external consumer:

    rustc --edition 2021 --crate-name facts --crate-type rlib OWNER_FACTS_RS -o libfacts.rlib
    rustc --edition 2021 --crate-name route --crate-type rlib OWNER_ROUTE_RS --extern facts=libfacts.rlib -o libroute.rlib
    rustc --edition 2021 --test route_probe.rs -L dependency=. --extern route=libroute.rlib --extern facts=libfacts.rlib -o route_probe
    ./route_probe

Four tests include 5,184 exhaustive initial cost/budget/authorization/order
combinations; same-scope positive receipts never imply terminal approval;
wrong-bundle reply rejected; an impossible coherence span stops before
second read; fallback requires actual owner closure/release and remaining
owner-accounted budget. Contract conservatively checks the worst-case
second completion horizon and may defer a potentially valid faster
observation. This is advisory only. Owner authentication, complete ledger,
true revision/settlement evidence, atomic reservations, actual reads and
terminal verification are external to these pure functions.
