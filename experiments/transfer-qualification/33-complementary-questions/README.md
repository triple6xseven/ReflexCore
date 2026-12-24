# Study 33 — complementary questions before learning their value

Small mechanism study; main 818ffb4a6892de26c8e8aa56ca924e1db98f4fa8, previous published evidence 0b90ef644c8636941a8fd641e2bbd0c92bf8a71e. The production owned-save verifier and benchmark inputs are unchanged since the earlier reviewed main. Relevant source: `src/skill_registry/saved_text.rs:169–199,341–359` pins the owned source, independently verifies text, and consumes only matching run/adapter/identity/length/fingerprint; `tools/Measure-SkillTransfer.ps1` existing Windows harness exercises the normal release binary. This study does **not** run that Windows harness, edit its verifier, or assert its receipt separately proves a copy.

## Physical measurement

16 generated seeds x eight fixed conditions x three budgets x four policies = 1,536 physical fresh copies of an isolated owned source and receipt; another 384 direct intervention arms (only identity, only receipt, both), total 1,920. A fresh copy means a new temporary directory and file/receipt pair, not the same native inode across branches. At setup a trusted fixture owner declares the exact current object and revision, with evidence bound to each branch. The two offered read-only questions independently obtain exact file identity+SHA and receipt identity+revision+terminal status. The selector only sees previously admitted fact states / scopes / fixed costs. The last owner fence checks identity and content again before exclusively creating the output, and a separate witness reads output bytes against the original generated goal. There are no overwrites or retries. The mutation after observation is controlled, not atomic protection for arbitrary OS concurrency. Raw host object IDs never enter public records. The synthetic receipt schema is deliberately not the production receipt, and fixture owner declarations do not authenticate an external service.

Cases: prior settled output, identity already known, receipt already known, both needed, stale receipt, unavailable receipt, foreign receipt with physically different object but same contents, valid pair followed by same-bytes source replacement. Prior settled facts are acquired before decision and actual output already exists; their cost is outside the marginal question budget. Each new read attempt costs one declared unit, including missing receipt. Final owner fence and independent verification are common and excluded; these are actual attempted reads, **not** elapsed time, energy or Windows speed.

Policies:
- no new read;
- one-step structural certificate rule (read only if one question covers all remaining requirements; not a trained policy);
- exact Study 32 registered deterministic adaptive selector with its recorded initial-witness correction, using a physical query adapter and admitted initial evidence; no simulated future values returned before the requested read;
- simple two-question deterministic lookahead (reserve the cheapest pair that covers the remaining mandatory questions; no hidden outcomes). This is a feasibility comparator for this bounded case, not an optimal classifier.

## Results (16 seeds per condition, not representative frequencies)

For the complementary pair family at budget 2, neither isolated read produces a verified output (0/16 each), both produce 16/16. One-step rule 0/16; corrected Study 32 and two-question rule 16/16, both two charged reads. An immediately scored one-step training target would label both reads as zero *completion gain* in this family; the read still costs resources. This does not constitute a learned improvement.

| Hard question budget; all 128 conditions | No read: verified / charged | One-step: verified / charged | Corrected 32: verified / charged | Lookahead2: verified / charged |
|---|---:|---:|---:|---:|
| 0 | 16 / 0 | 16 / 0 | 16 / 0 | 16 / 0 |
| 1 | 16 / 0 | 48 / 32 | 48 / 112 | 48 / 32 |
| 2 | 16 / 0 | 48 / 32 | 64 / 192 | 64 / 192 |

Includes prior settled output (16), which incurs no new read. No output on stale, unavailable or foreign terminal evidence. With replacement after reads, both facts remain positive at the observation cutoff, but the owner fence rejects all 16 would-create attempts in each two-read policy and direct pair. No output is fabricated. A low-budget corrected selector may gather a useful partial fact for another purpose; in this narrow terminal task partial evidence is not credited as progress. Lookahead2 avoids those futile reads at budget 1, ties corrected32 at budget 2; no blanket claim or adaptation.

## Reproduce

From this directory:
```sh
python3 reconstruct.py
SELECTOR32=../32-typed-fact-gaps/selector/study.py python3 -m unittest -v test_study
python3 study.py ../32-typed-fact-gaps/selector/study.py --out replay
cmp proof/rows.jsonl replay/rows.jsonl
cmp proof/summary.json replay/summary.json
```
Eight tests, repeat corpus and summary byte-identical. Original and corrected selector source digests checked before execution. Use the actual Study 32 branch file paths (override SELECTOR32 for different layouts). The split receipt records preserve exact bytes via chunks.json. No native Windows desktop, no real Game X observations, no transfer or model activation.

## Next qualification

Candidate question scoring should represent the *set* of unresolved dependencies and joint effect, compare known feasible two-read plan under the same hard budget, and not treat unverified counterfactuals as negative labels. Use new held-out task families and adapters and equal target updates before making any learning-transfer claim. Owner handoff: in the existing Windows native save harness, run separate controlled owned cases before cleanup with independently bound identity and terminal receipt; do not lower or bypass existing verification. The live Game X owner may supply independently reviewed neutral read-only facts; its observation traces are not training outcome labels.
