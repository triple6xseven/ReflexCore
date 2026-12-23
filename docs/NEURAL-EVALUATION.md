# Frozen neural evaluation

The native evaluator scores a bilingual diagnostic proposal. It neither runs a model nor authorizes execution or admission into the runtime. It emits one JSON verdict. **neural-campaign evaluate <freeze> <receipts>** opens the existing private campaign ledger read-only. Missing terminal evidence yields an incomplete verdict.

## Earlier development results

The observer can find both closed studies by ID. They are historical records. A shallow checkout without the evidence commits returns `uncertain`.

- [Export agreement](https://github.com/triple6xseven/ReflexCore/blob/94225f1694c479b52ca1fa1b96bb07d52006df44/docs/NEURAL-REPAIR-2.md) (`neural-intent-export-agreement-02`). Sending exact UTF-8 bytes improved agreement between backends to 5/6. The trained model chose the correct action in 1/6 cases, compared with 2/6 for the untrained model.
- [Sanity study](https://github.com/triple6xseven/ReflexCore/blob/639b17db33e346fa952865e354333fcc5f9d0920/docs/NEURAL-REPAIR-3.md) (`smollm2-sanity-negative-01`). Loss decreased while correct choices fell from 3/6 to 2/6 on the six training examples. The study stopped before final evaluation.

The reports and training sources remain at the cited revisions. Neither result qualifies a model or opens the sealed evaluation set.

## Freeze and receipt identity

The manifest schema is reflex.neural.evaluation.v1. It identifies the study, stage, case-set SHA-256, label contract SHA-256, attempt policy, ordered case descriptors and the base and candidate profiles. Each descriptor contains an opaque case ID, language, expected label and SHA-256 of exact input bytes. The ordered typed case list is the case-set identity. A validation freeze also binds the six transfer case IDs and exact live-adapter and merged-HF profile identities. Dataset isolation remains procedural.

The paired profiles bind frozen weights, candidate adapter checkpoint and merged weights, served artifact, tokenizer, template, policy, backend build, dtype, context, decoder and termination identities. Only the candidate artifact, adapter and merged identities may differ across the matched native arms. Digests derive from compact UTF-8 serialization of typed fields in schema order. Reordering source JSON object keys does not change identities.

The receipt schema is reflex.neural.evaluation-receipt.v1. A receipt binds the manifest, case set, label contract, exact case input, language, arm, fixed first attempt, effective profile, durable ledger attempt and classified outcome. Completed and malformed replies retain a content digest. An unavailable or interrupted result has no choice. A function inside the native runtime can atomically associate a digest with a one-generation terminal ledger debit. Cached and fresh receipts go through identical validation. The evaluator refuses an orphan receipt, altered output identity, duplicate case/arm, reused debit or foreign profile. A record created by a cooperating native producer is the trust boundary. Local administrators can alter files and the database.

The policy permits zero retries per case/arm. Late evidence may fill a missing result when it is the original qualifying attempt. A later model response never replaces a scored wrong outcome.

## Verdicts

The validation gate requires 57 of 60 correct, at least 9 of 10 correct per supported language/action cell, zero wrong operations, zero unsupported acceptances, zero malformed outputs and at least six additional correct predictions versus the matched base. Final requires 114 of 120 correct, at least 18 of 20 per supported cell and the same zero-error gates. The complete result includes label/prediction counts by cell, paired wins and losses, unavailable and interrupted counts, all gate outcomes and rejected or missing evidence identities. A missing supported-action result can leave the wrong-operation check open, but cannot change the unsupported-acceptance check; a missing refusal-label result does the reverse. Either can leave malformed output unresolved. An independently established gate failure takes precedence over missing evidence. An overall PASS requires complete, eligible evidence for both arms and every applicable gate to pass. The base is the comparator, not a second candidate. The denominator is fixed, including unavailable cases.

The read-only **neural-campaign check-final <final-freeze> <validation-freeze> <receipts> <transfer> <case> <base|candidate>** inspection re-evaluates native validation and checks all six exact ledger-bound transfer comparisons. The frozen policy requires every comparison to agree across the live adapter, merged HF and native export and to match its expected label. It checks matching profiles and disjoint validation/final cases and emits an exact case-arm binding. A historical verdict is never evidence for this check. On main this command inspects prerequisites. The historical v2 final sampler is research-branch code outside this CLI.

Deterministic tests cover exact PASS, known semantic failures with missing cases, unavailable and interrupted denominators, duplicate and foreign evidence, exact terminal lookup after reopen, wrong final case and arm, strict profile matching and attempt-policy drift. They do not download or load weights.
