# Deterministic stale-manifest revalidation (new fixed panel)

This is an isolated, real-byte SQLite and POSIX filesystem repair experiment,
not Game X, FIDX, Windows Studio, trained transfer, or a proposed unrestricted
rewrite permission. All inputs are generated, all adapter workspaces are
unique temporary directories, and no existing user records are searched or
modified. The three copied adapter/verifier source files exactly match the
qualified predecessor hashes in `final-preexecution-sha256.txt`.
The original study files were not edited.

## Fixed experimental design and evidence

- New case namespace and seeds, 192 independent generated initial cases:
  3 layout/drift families × 2 different storage implementations × 32.
  Within each case every arm gets identical generated source/output bytes.
  Initial code and manifest were frozen before outcome acquisition.
- Two stronger fully authorized rewrite-all controls were added before the
  first acquisition, explicitly in the preregistration amendment, with no
  case change. Both preregistration versions and manifests are preserved.
- Every adapter read API call costs one **logical** tick, including the
  four fixed independent initial/final source/output snapshots. Every direct
  repair costs a tick and a write unit; intermediate direct-write validation
  probes count too. Total <=16 ticks and <=48 writes, with final read budget
  always reserved. No physical syscall, byte/speed or power-loss metric.
  Fixture initialization is common setup, not an executed policy action.
- Replan policy has only old observed mask and fresh selected-record probes.
  First mismatch invalidates the remaining prior order; it scans remaining
  IDs ascending. No truth from the evaluator, future faults, previous
  holdout labels, fitting, or adaptive hyperparameter changes.
- Exact independent byte verifier reads source and output, verifies only
  observed changes within attempted repair footprint, and distinguishes
  no-change, Unknown and Interrupted. Post-write probe failure stops checked
  arms. Unknown first operation response stops all arms immediately; no
  replay, no extra write to the same index, and no training label.
- Final-only batch baseline deliberately has weaker intermediate visibility:
  each authorized immutable source row is rewritten once within budget, and
  only the terminal independent byte witness can qualify effects. It stops
  on any exception or missing response and does not infer a result from
  dispatch. This is safe only in this fully owned disposable setup, not
  advice to overwrite actual user data.

## Observed results

168 verified, 12 Unknown and 12 Interrupted cases **in every arm**.
Conditional means over the same 168 verified paired cases, utility as
preregistered `progress - (time + resource)/4 - stopped`:

| Arm | Complete / 168 | Progress | Utility | Writes | Redundant writes |
|---|---:|---:|---:|---:|---:|
| Manifest-only | 12 | 0.40740 | -0.73059 | 677 | 382 |
| Static scan | 28 | 0.58195 | -0.49370 | 412 | 0 |
| Static prior-first scan | 27 | 0.58178 | -0.50028 | 415 | 0 |
| Rewrite all + per-record postcheck | 36 | 0.59510 | -0.47186 | 1008 | 555 |
| Rewrite all + final-only check | **142** | **0.95179** | **+0.52620** | 1680 | 923 |
| Revalidate/replan | 29 | 0.61385 | -0.45444 | 430 | 0 |

Replan minus baseline paired utility:

| Baseline | Mean delta | W / L / T |
|---|---:|---:|
| Manifest-only | +0.27615 | 101 / 67 / 0 |
| Static scan | +0.03925 | 33 / 25 / 110 |
| Static prior-first scan | +0.04583 | 36 / 27 / 105 |
| Rewrite all + per-record postcheck | +0.01742 | 121 / 47 / 0 |
| Rewrite all + final-only check | **-0.98064** | **21 / 145 / 2** |

All comparisons have 24 omitted pairs by fixed design (no Unknown or
Interrupted metrics). The replan policy triggers 140 times in verified cases;
64 repair sequences differ from static prior-first. Zero progress occurs in
57 manifest-only vs 3 replan cases; no-op writes avoided by replan **and both
static scan controls**. Final-only rewrite achieves far better completion,
though with much higher writes and no intermediate exact readback.

### Negative and mixed findings

Relative to static ascending scan, replan mean utility rises by +0.0870 on
the filesystem panel, but falls by -0.0085 on SQLite. Relative to static
prior-first scan, it falls on sparse drift (-0.0938) and broad churn (-0.0731),
and rises on inverted stale order (+0.3044). The fixed heuristic is not an
always-better choice. Final-only batch rewrite dominates the mean utility
of revalidation in **every** domain and family here. No claim is made about
general performance outside these cheap, idempotent, fully authorized
generated writes, or about learning. Retaining negative results is essential.

The useful evidence is narrower: stale status can be measured, remaining
candidate order can be refreshed, and authority/effect readback can stay
separate. This is shared storage-decision plumbing, not trained transfer.
A real workflow should choose whether probing is worth its opportunity cost
using qualified, domain-specific policy and safety requirements, rather than
assuming revalidation or wholesale rewriting is universally preferable.

## Reproduce

Python 3.12.16; SQLite 3.55.0; Linux filesystem. Verify the source/manifest
with the recorded hashes. The exact manifest was frozen before outcomes and is regenerated here from its pinned generator; verify its recorded SHA before execution. Do not overwrite an existing manifest or tune cases. For exact independent rerun:

```sh
PYTHONDONTWRITEBYTECODE=1 python study.py freeze frozen_cases.json
sha256sum -c final-preexecution-sha256.txt
PYTHONDONTWRITEBYTECODE=1 python -m unittest -v test_policy.py
PYTHONDONTWRITEBYTECODE=1 python study.py run frozen_cases.json \
  --manifest-sha 0a1dee6ba7ff6eb3319e7272946573f7133c12f25b3130d6627bc65fc749065a \
  --report fresh-report.json
python reconcile.py frozen_cases.json fresh-report.json
sha256sum -c FULL-REPRODUCTION-SHA256SUMS
```

Actual records include attempted reads/writes, selected IDs, observed stale
status, replan events, independent effect verdict, subgroups and paired
metrics. `reconcile.py` independently reconciles all 1152 rows against the
frozen case truth, fixed order, budgets, distinct writes, metrics and
non-label statuses; it is a report check, not a substitute for the actual
adapter readbacks performed during execution. Six separate control tests
pass, including forced known-false postcheck and withheld first response.
Two complete independent real fixture runs yielded identical JSON:
SHA-256
`d3a0013bba7af3bdfbf91e1d183dd1c6eb8f70688a4e8f30731b7bb64100a17b`.

No production modifications, new capability, model training, authorization
to perform an action elsewhere, benchmark of actual hardware speed, or
release claims follow.
