# Independent decision-view and selective-report controls

Run from this directory with `QUALIFICATION` set to the absolute path of
`experiments/transfer-qualification` (defaults to that ancestor if vendored as
`22-.../independent-leakage`).

    PYTHONDONTWRITEBYTECODE=1 python -m unittest -v
    PYTHONDONTWRITEBYTECODE=1 python fresh_panel.py

The second command regenerates `counts.json` without executing any actions or
reading effect labels. The guard checks the six *input vectors*, not the six
model scores: different tasks may score the same by coincidence. The sorted
13-component vectors account for permuted goal names. An independently derived
key from normalized rational weights, closure sizes, prior-missing counts and
pairwise overlaps must make identical accept/reject decisions. This is stronger
than an ID/seed or whole-state digest check; it is not evidence that the generator
tests unfamiliar task families. Generated prior masks are used to audit the
partition; the actual inference must use a measured prior from the adapter,
not the current hidden snapshot.

Preset 16 and 21 contribute 240 unique old views. Under the fixed 22 seed and
role order, candidate 30013 matches 21 case 20020 despite different graph,
initial expected bytes, old masks and whole-state fingerprint. Candidate 30013
is rejected before evaluating effects. All 512 selected new cases are disjoint
from each other and the old views. Only the first 128 admitted cases per role
are part of this panel; the unconsumed generation suffix is not inspected.

The separate reporting controls give optimistic-fit, denominators, and missing
outcomes explicit counterexamples. The reported bounds are **sensitivity bounds**
under a bounded hypothetical utility, never a score assigned to an unverified
effect or evidence that an unsafe decision is harmless.
