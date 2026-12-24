# Transfer policy admission — proposed owner handoff, not implemented

Reviewed main `a6b7a21299d284b6c792c184986a91e92e695938` and isolated P0 `fbf0894e501446ef4a9635080a7ce56482caf190`. **No live activation, new datastore, production edit or migration is authorized by this handoff.** Existing P0 remains a frozen synthetic study with its unchanged report.

## Reuse the authority already present

| Existing source (at the pinned revisions) | Boundary |
|---|---|
| P0 `src/transfer_lab/contract.rs:38–79,85–148`; `evaluation.rs:63–108,127–165,212–271`; `model.rs:94–113,181–186` | Synthetic observation/legal candidate/effect contract, exact chosen-receipt comparison, deterministic fit, byte digest. Private fixture membership is not production evidence; raw Sample fields are not an admission token. |
| Main `src/skill_registry.rs:9–51,283–303` | Typed capabilities and operation require compatible binding. Retain the application-specific executable operation, preconditions and verifier. A learned model only orders the already permitted candidates. |
| Main `src/skill_registry/admission.rs:96–109,143–155,226–235,301–309,513–559` | Existing reviewed proposal hash, compatibility, bounded approval, exact current-record CAS. Reuse these semantics; its present fixture-type contract does not cover learned artifacts. |
| Main `admission.rs:724–740,743–818` | Exact current revocation, fresh per-run consent and transaction recheck precede owned effect. Do not equate admission with consent or dispatch. |
| Main `src/skill_registry/sdk.rs:28,152–198,332–350,466–519` | Current ABI only supports generated nonactivating owned WinForms effects. Keep it narrow. No model or policy artifact import by changing an SDK manifest field. |
| Main `src/learning.rs:319–405`; `docs/CS16-LEARNING.md:50,80,92–111`; `docs/NEURAL-EVALUATION.md` | Motion checkpoint validation, CS candidate assessment, and frozen neural evaluation are separate research paths. All lack live transferable admission. Preserve scopes and existing accounting. |

## Proposed internal contract (types/operations, not a new CLI)

1. **Acquire:** construct an opaque QualifiedTrainingBatch only after looking up actual episode membership in a sealed freeze, joining the exact pre-action decision (owner/run/session/generation/sequence, observation identity, candidate ID and legal-set identity), independent effect and current verifier/adapter contracts. Membership comes from immutable whole-run/layout-family assignments, not a supplied Panel enum. Only a verified chosen effect produces a sample; missing, unknown or interrupted evidence is counted but supplies no label. Reject inconsistent metrics, duplicate/reused receipt or wrong partition before any optimizer call. The numerical fit need not understand acquisition, but cannot be exposed as an authority-bearing training entry point.
2. **Qualify:** a CandidateManifest binds operation/skill version, adapter and environment-compatibility version, ordered input schema + normalization/units/horizon digest, output semantics and verifier version, decision/constraint specification, runtime compatibility, parent-policy identity, format/shape and exact canonical weight bytes SHA-256, training freeze/receipts digest, held-out comparator/evaluation freeze/receipts, fixed acceptance criteria and all verdicts. Include bounded resource allowances, Stop and ownership prerequisites. Independent evaluation on a new frozen study, exact matched target baseline, target improvement and source retention are prerequisites for review; missing evidence is incomplete, not zero. P0's synthetic scores or generic 160-float shape cannot qualify a Windows adapter.
3. **Propose / admit:** seal canonical typed manifest and intended adapter binding, not a mutable file path/model name. Existing review semantics: exact current record + seal + fresh operator decision before storing an admission; mismatch, expiration, runtime drift or cancellation fails closed. Candidate qualification is separate from admission; both are separate from activation. Artifact loader pins/verifies exact bounded bytes and shape, finite parameters, identity and current compatibility.
4. **Select / rollback (future only):** policy selection is scoped to one registered skill/adapter/environment contract, plus exact approval identity and monotonically changing selection generation. Maintain fully qualified approved candidates independently of selection. Default is deterministic baseline/no learned policy; switching selection must not copy authority from another adapter. Recheck exact live admission and selection generation against pinned proposal just before use/dispatch, then run all current World State legality, freshness, permission, Stop, limits and effect verification. Revocation invalidates stale proposals and all future uses; an already issued effect must settle under existing rules, never be retried automatically. Rollback selects baseline or an exact *still-valid* independently admitted prior version. Revocation is not ordinary deselection.

## Migration constraints

No changes to memory/experience persistence here (separate owner); hand off episode and evidence identity requirements only. Existing SDK `Store::save` (473–509) replaces one row per binding; `previous` (638–655) and `decide` (531–536) require revoke-before-replace. Do not weaken this or restore an older DB snapshot over a later revocation. Any future versioned policy lifecycle must preserve old fixture rows and add bounded, explicit compatibility/version semantics; old builds should fail closed on unsupported schema rather than recognize a policy by accident. Prior motion/CS/intent experiments, per-attempt logs, learned costs and aggregate win statistics are neither migration labels nor approvals. No extra inference service, store, daemon or automatic enable. Existing P0 read-only witness and unfavorable results stay intact.

## Reproduction and required negative controls

Actual portable Rust harness used unchanged P0 contract/model/dense source: TargetTest ID 17 with valid candidate and verified outcome is denied by `training_sample`; mutate only Panel to TargetAdapt and it returns Some. Direct `Sample{features:[0.5;8],metrics:[0.5;4]}` is accepted by `fit` and changes bytes, despite nonbinary stopped not being a valid verified outcome. Unknown correctly returns None. This is safe within P0's private deterministic fixture, but demonstrates the missing real-ingress authority. Do not change the frozen experiment to conceal it.

Required future owner fixtures (all generated, no live control):

| Mutation | Expected result |
|---|---|
| Same held-out ID/run/layout changed to a training panel; duplicate or cross-partition receipt | Reject batch before fit; unchanged weights. |
| Wrong session/version/verifier/action, illegal candidate, fractional stopped, unknown/interrupted | Refuse malformed joins; unknown/interrupted remain counted and unlabeled; no invented outcome. |
| Same model bytes with mismatched feature order/units/horizon, adapter contract, verifier or runtime fingerprint | Qualification/loading incompatible; zero learned proposals. |
| Same seal/path, bytes changed after qualification; foreign/reused evaluation receipt; incomplete heldout | Refuse qualification/admission; no activation. |
| Candidate passes gate but no fresh operator approval; wrong or expired seal; changed prior record | No admission or selection; no effect. |
| Two adapters A/B, approval only for A; A revoked between preview and dispatch | B unavailable; A cached proposal refused; deterministic baseline or blocked according to current explicit task authority. |
| A approved and selected, B separately approved and selected; A still valid | Explicit rollback to A succeeds and binds exact A SHA; no implicit dispatch. |
| A revoked/incompatible before same rollback or restored old snapshot attempting revive | Refuse A; select baseline only through allowed switch; no stale approval restoration. |
| Stop or resource cancellation at activation/run edge | No new learned effect; in-flight effect settles/unknown under existing supervisor. |

**Next action for the integration owner:** freeze the typed candidate compatibility and authority-bearing train/qualification boundary against the existing owned Ready/loading fixture; add the first negative fixtures before any production activation design. If actual acquisition is unavailable, report the gap; do not make P0's report a successful promotion gate.
