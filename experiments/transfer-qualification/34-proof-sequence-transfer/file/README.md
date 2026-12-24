# File alternative proof bundles: bounded evidence ordering

An offline study on generated owned temporary files, not a runtime patch.
Upstream main inspected at `818ffb4a6892de26c8e8aa56ca924e1db98f4fa8`. No
user data, external account, game controller, installer, live automation, or
arbitrary path traversal. The exact-sized content and receipts are generated
locally, source state is immutable during each plan, and ownership is stipulated
by the fixture. The receipt is trusted as generated lab evidence, not an
authentication protocol for external JSON. Real use would additionally require
owner-controlled freshness, concurrent-change safety, and actual permission.

## Reproduce

Python 3.10+ standard library. The committed data comprise canonical
`proof/rows.jsonl` and compact audit-only `proof/compact-witness.jsonl`.
Recover raw witness bytes and audit the archive:

```sh
python3 -B compact_witness.py restore --rows proof/rows.jsonl \
  --compact proof/compact-witness.jsonl --raw proof/witness.jsonl
python3 -B -m unittest -v test_file_bundle.py
```

To independently recreate each physical fixture and receipt (3,600 distinct
temporary branch instances):

```sh
python3 -B file_bundle.py --out regenerated
cmp proof/rows.jsonl regenerated/rows.jsonl
cmp proof/witness.jsonl regenerated/witness.jsonl
```

Full repeated physical run and lossless compact reconstruction were both
verified byte-identical. Test suite: 12 tests, including independently replaying
all 3,600 archived plans from predecision descriptor, separate physical predicate
qualification and terminal witness. Witness rows have exact line SHA-256s in
compact sidecar. Never feed compact or raw witness (including lab predicates,
selected bundle, raw reads, state hashes) to a learner as input or as observed
terminal labels. `completed=null` must stay unknown even if the physical
fixture safety assertion observes a valid output.

| Artifact | SHA-256 |
| --- | --- |
| `file_bundle.py` | `6cb4823fc630f7b7bb32bd93ba0e63db7edad539f43ba4245af3c823f94f841c` |
| `proof/rows.jsonl` | `45ceac0074834780526388b3177794a0d521b5f32b7820de482d0432ae781708` |
| `proof/compact-witness.jsonl` | `ae977dfcea2c0ea13563a0b07576f4e742cb157832446043a786062c828cb18f` |
| Reconstructed `proof/witness.jsonl` | `682d9f6513eae961a1433e958f197a9b171f790a6a874c20db67f7b48923b7cf` |

## Contract

The goal is to create an exclusive destination copy from an exact, approved
source with current evidence of identity and independently bound predecessor
receipt. The two alternatives are:

- AB: A verifies physical AB source exact length and SHA-256, B verifies
  separate AB terminal receipt.
- CD: C verifies physical CD source exact length and SHA-256, D verifies
  separate CD terminal receipt.

Receipt fields bind the specified owner, task, generation, same bundle,
exact source path, exact source digest and length, completed status. The
receipt does not replace checking current object content. Neither an A+D nor
C+B cross-bundle splice is acceptable. A missing/corrupt object or known wrong
receipt yields F, a declared inaccessible observation yields U, and a valid
independently observable item yields T. Only a wholly verified compatible
pair may authorize creation in this fixture. Source probe returns captured
verified bytes; only after both required bits are T does the chosen plan
create the output with exclusive `xb`. Prior settled cases start with one
already-existing correct destination; every plan (including none) performs
no question probes and independently reopens/checks the destination.
The study does not authorize actions or receipt trust in other contexts.

Four logical read costs are predeclared integers 1..3. Policy must check
eligibility and reserve the **whole** pair cost against remaining capacity
before attempting either question. If the first read is F/U, charge it but
do not inspect second question in that pair; if either fails, the alternative
may be attempted only with room for its entire pair. No reread of a question,
repeated write, cross-bundle mixing or post-output scan. Stop at first verified
pair, refusal, exhaustion, or settled state. `none` never requests
observations or performs a write. Cost counts only optional charged question
probes with failed attempts included (`sum(c_i)` over actual trace), not
elapsed time, energy, fixture setup, write or terminal evaluator overhead.
No latency, resource estimation outside this cost model, or Windows claim.

After every plan an independent terminal witness reopens expected destination
and compares exact bytes against a separately reconstructed seed goal, not
writer-returned claims. Known absent destination means independently assessed
incomplete (false). A deliberately unavailable terminal observation means null
and verified=false regardless of writer outcome; physical lab safety checking
may validate absence of corruption but isn't a usable terminal receipt. Unknown
is never recoded as false or true. There are ten unavailable terminal episodes
(20 budget rows) in the panel. Every variant of a case shares identical
visibility, so availability doesn't depend on a chosen action within this
constructed study. The independent physical source/receipt qualification
checks all question states after the plan and verifies every actually attempted
question's result. It does not choose an action or supply unrequested
observations to the plan.

## Structure, features and splits

Frozen IDs `file-proof:0` to `file-proof:199`, seed
`0x34F120261224 + offset`. Each whole ID has both budgets 4 and 7, and all
plans abcd,abdc,bacd,badc,cdab,cdba,dcab,dcba,none. Train 0–79, calibration
80–119, eval 120–199. Never split the arms or budget rows of one ID across
partitions. All 200 episodes have distinct source-state SHA seals; all arms
of one episode share the same seal. This is a new structured **constructed**
alternative-bundle family compared to earlier Study31/32, **not** a
held-out generator-family or distribution shift: all three partitions share
the same frozen generator law, only seed/case IDs are disjoint. Diversity
across real workloads and non-synthetic transfer remain unproven.

The eight features are exactly AB age/16, ratio T among eight prior known
observations (0 placeholder if none known), prior Unknown share/8,
workload/16, then the same four CD descriptors. Prior histories and
workload/age/cost/eligibility/settled are generated predecision metadata
and stored in descriptor before actual current evidence files and receipt
creation; they are synthetic prior histories, not claims of previously
measured production activity. Features bounded [0,1]. Neither current
predicate truth, target label, latent generator propensity, scenario
classification, future terminal outcome, IDs, SHA strings or branch
result enters the features. Distinct file and receipt failures are
statistically related to time, prior latent producer reliability, and
availability; shared within-bundle incidents induce positive error
correlation, joint owner-side interruptions induce receipt availability
correlation, and independent errors remain possible. The resulting
uncertainty is intentional; a learner must not assume conditionally
independent read outcomes. The generator is predeclared, not tuned using
policy evaluation outcomes.

Negative fixtures include a cheap first read that cannot be admitted because
its required pair doesn't fit; charged first F/U skipping second and
falling back; full failed first pair whose alternative no longer fits; A and
D valid but B and C invalid (no legal pair despite two T); wrong owner/bundle/
source/generation/SHA and pending/missing receipt; denied pair; settled
no-read; unknown terminal; exclusive output collision that cannot overwrite.
Reverse physical plan creation order also reproduces identical receipts.

Results isolate a candidate ordering policy on an actual locally generated
filesystem workload, not on production interactions or Game X. Parity and
independent physical outcome are necessary but not sufficient evidence for
promotion. A learned model must independently beat deterministic controls
and quantify costs, missing outcome bounds, calibration and source-only,
target scratch and transfer comparisons within equal fitting exposure.
