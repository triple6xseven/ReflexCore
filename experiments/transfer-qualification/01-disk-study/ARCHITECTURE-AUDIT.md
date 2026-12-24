# ReflexCore: architecture debt and transferable skills — owner handoff

## Evidence and recommended order

Main `a6b7a21299d284b6c792c184986a91e92e695938` includes #320/#322, but not P0. `#321` head `fbf0894e501446ef4a9635080a7ce56482caf190` is open, its prior exact Windows push/PR checks succeeded before main moved. Qualify against the new main through the assigned integrator. No production merge, runtime, memory, UI or controller change was performed. Geometry #324 remains separate; prior clearance patch has already been delivered.

### 1 — negative transfer study (block promotion)

Frozen P0 weights reconstructed exactly; 28 verified file-target adaptation samples. Each arm has 114 byte-verified test receipts and 14 unavailable out of 128. Utility is P0's declared `progress-(time+resource)/4-stopped` in the fixture's units.

| arm | mean utility | stopped | mean progress |
|---|---:|---:|---:|
| untrained | .37568 | 34 | .93425 |
| heuristic | .24975 | 49 | .87598 |
| target scratch | .19696 | 57 | .87733 |
| source frozen | .00644 | 74 | .82059 |
| source adapted | .00644 | 74 | .82059 |

Source adapted vs scratch: paired mean **-.19052**, 7 wins, 17 losses, 90 ties. Adapted weight hash differs from frozen (`faac71ab…` vs `7cf12c5f…`), yet selected action identifiers are equal in 114/114 verified target cases. Source retention on original SourceTest: mean -.00151 and 111/114 same decisions. The new target is an owned Linux filesystem with independently verified bytes, not a production Windows skill or Game X. The observed gap is a concrete negative result under this fixed fixture, not a general population claim. Do not modify the source or tune the held-out panel after seeing these data.

### 2 — feature schema collision (representation debt)

P0 `src/transfer_lab/fixtures.rs:113,148,472`, `contract.rs`, `evaluation.rs:44–46`: estimated demand 70 vs 53 both clamp to 1.0 at resource budget 48. In actual fixed `TargetAdapt` case ID 12884901891, legal IDs 0/1 have identical eight features, different independent synthetic outcomes. Best ID1 is unreachable by any parameters under fixed lower-ID tie. Best utility -.4874387234 vs best distinguishable -.7711396813: regret floor .2837009579. TargetTest: 198/383 legal candidates saturate demand, 105/383 effort, 75 both. On previous P0 target study 98/114 verified scratch/transfer decisions identical; 16 changed, 9 better, 7 worse. This isn't a defect in the dense forward math.

Owner action: keep frozen P0; create versioned comparable units and bounded monotonic over-budget descriptor (e.g. estimate/(estimate+budget)); include pre-decision observable distinctions only, no simulator hidden outcomes. Measure collisions and distinguish equivalence vs uncertainty, freeze new disjoint families. A dimension match is not a compatibility contract.

### 3 — trainable receipt provenance (closed P0 vs external acquisition)

`src/transfer_lab/contract.rs:122–149` trusts supplied panel and Witness fields. Exact executable negative tests: switching only a genuine heldout observation's panel to TargetAdapt/SourceTrain permits sample; swapping only genuine target Witness into a source episode with same local candidate ID permits false pairing; direct Model::fit accepts a fractional stopped value even though Outcome gate rejects that label. These are **not observed leaks in the closed P0 experiment**, which independently executes owned fixtures and verifies observation identity. They are missing gates for external acquisition. A future adapter may not feed raw samples or nominate its own split.

Owner action: frozen panel membership set separate from claimed enum; sealed decision identity including owner/run/session/generation, monotonically increasing predecision sequence, chosen candidate, exact normalized feature digest, feature schema/units, adapter/environment/verification version, and separate verifier-bound settled evidence. Deny relabel, foreign receipt, changed chosen candidate, stale or duplicate sequence, unknown/interrupted, duplicate acceptance, normalization mismatch before fitting. Private typed QualifiedTrainingBatch; no extra parallel memory store and no automatic authorization. Admission remains existing World State/Skill Registry authority.

### 4 — no Game X plateau label from `pulse`

Exact current `controller.ps1.in:3454–3467,4737–4759`, `VillageContract.cs:653–662`: after input disarm, pulse reports last same OCR value and ordinal, not per-decision frame identity/continuous samples. In isolated extracted PS7 code, continuous 400ms samples, five unknown samples, and sparse 4s readings emit identical `monitor|meter 5|pulse 1 1|pulse 2 1|pulse 3 0`. Therefore neither pulse nor aggregate final score is a verified per-decision label; do not backfill stall or cause labels. A freshness/sequence/generation-gated continuous sample series could provide a *pre-action feature*, never proof of selected action effect. Reuse existing World State Gate semantics; invalid gap or generation replacement → Unknown. Owner: Oracle/adapter controller integrator, not a new memory subsystem; use existing owned fixtures, no real-game input now.

### 5 — fresh ambiguity masked by expired prior confirmation

Main `src/world/tracking.rs:158–181` projects current fact to Stale when old timestamp expires; `src/world/tracking/reconcile/planning.rs:156–177` reads projected ambiguity instead of new raw ambiguity. Example: prior known frame t=0, TTL 100ms, fresh Ambiguous at t=101. Current classification RefreshObservation/EvidenceExpired rather than Blocked/AmbiguousOwner. Before-expiry ambiguity and provider-timeout controls confirmed. No false execution authorization observed; refusal classification matters to learned routing. Owner handoff `../previous-qualification/owner-handoff-v1/world-ambiguity.patch.txt` changes two expressions to the raw latest frame, adds actual test-helper based tests. Portable exact-function red/green verified; full Windows CI still required. The patch is not applied to the repository.

### 6 — retained file proof must represent content predicate, not metadata generation

Main `src/handoff/owned_agent.rs:15–21,239–275,353–405`; `src/handoff/owned_agent/inspection.rs:197–241` (owned folder proof). First duplicate-content check correctly finds no duplicates in a=AAAA, b=BBBB. Between decisions replace b with AAAA on same file identity, length and restored mtime. Metadata inventory equals prior, yet exact duplicate group changes to [a,b]. Compositor can retain previous no-duplicate result and take conditional largest-file fallback. Verified exact extracted `Goal::pending`, duplicate comparison and filesystem metadata behavior in portable Linux fixture; Windows adapter qualification outstanding. Owner action: bounded revalidation of retained content-dependent findings at every pre-admission boundary and final response, compare exact predicate/group, use existing one-generation replan or refuse stale evidence; no long-held pins across model waits. No new store or broad filesystem scan. This concerns consistency, not a malicious mutation claim.

### 7 — exact artifact admission and safe rollback

Current `learning.rs:319–405` motion checkpoint validation returns `active_in_core:false`; neural qualification is read-only. Current `skill_registry/admission.rs:96–109,143–155,513–559,724–740,767–818` robust proposal seal/current-record CAS, consent and revocation for existing narrow owned skill. `sdk.rs:28,152–198` ABI is nonactivating WinForms fixture, no general learned model artifact. Prior approval cannot be silently restored after revocation; current single-slot save/admission rules permit no automatic replacement. Future candidate identity must bind exact artifact SHA, feature/action units, adapter/environment, independent verifier/runtime versions, frozen evaluation ID. Shadow scores first. Explicitly activate per adapter only when qualified and separately admitted. Rollback selects baseline or separately still-valid approved checkpoint, never resurrects revoked versions. Do not loosen existing gates for a demo.

## P1 ownership and release gate (before further learning)

1. Qualify immutable receipt and feature-unit semantics; prove negative provenance, collision, stale/ambiguous, false-success, interruption controls.
2. Collect actual predecision/settled episodes from one existing owned QA fixture using verified reads and fixed panel membership; separate source acquisition failures from target/holdout labels. Initially no private Game X data and no heuristics masqueraded as trained source.
3. Compare deterministic baseline, fresh seed, scratch, frozen source, adaptation, and source retention with same target exposure, report decision changes, verified coverage, actual progress/time/resource/stopped separately. Preserve unfavorable results; no holdout tuning. Any new schema must be re-frozen before study.
4. Only after meaningful paired gain and viable retention on independent families: shadow candidate through existing World State/Skill Registry with exact identity and bounded authorization; no live activation until per-adapter native proof. Preserve stop/foreground/ownership checks and fallback.

Six isolated AI-assisted evidence reviews covered: source evidence; representation/evaluation; admission/promotion; World State; folder composition proof; independent provenance falsification. Root reconstructed exact trained P0 weights and executed the separate file fixture, paired comparison, repeatability, retention and integration handoff. No unrelated project branch was modified. No source production files changed.

## Portable handoff artifacts and verification

- `../previous-qualification/owner-handoff-v1/world-ambiguity.patch.txt` (SHA-256 `c96f69fce7561683003962ff34c4c0d1da4f3833fbddcc612a3b3df713858efe`): actual test helpers, 1/2 → 2/2; separate policy harness 2/3 → 3/3. The fresh MultipleElements case is the observed policy mismatch; a WindowCensusRefused witness failure already blocks but had the wrong classification. No production authorization change.
- `../previous-qualification/owner-handoff-v1/retained-folder-proof.patch.txt` (SHA-256 `08d414c815c696bf86716382771b825fbf5046b572a7b4686a0eaf7b5a995cb2`): one-file patch; restored-mtime regression EXIT 101 → 0 on extraction of actual functions, plus positive unchanged-group, cancellation, metadata-only controls; complete original agent's Windows-GNU target typecheck passed 37.41s (native Windows fixture execution required). Revalidates group predicate not arbitrary changes to bytes; bounded by existing 16 files × 1 MiB per check, five decisions plus final, no pins across inference.
- `../previous-qualification/feature-aliasing/`: 29/29 tests and exact raw budget witness, original P0 report SHA matches. Audit-only descriptor 70/118=.59322035 vs 53/101=.52475250; not fitted or adopted. No changes to held-out panel or source.
- `../previous-qualification/provenance-qualification/`: in-process proof-of-concept, exact P0 contract + 10 added negative/positive tests, 15/15 passed. Assumes independent trusted verifier record; not cryptographic proof, runtime authorization or persistent experience store. No use of private memory.
- `../owner-handoff/TRANSFER-POLICY-ADMISSION.md`: exact integration types, minimal sequencing, rollback and 9 negative qualification controls for owner. No production changes.

Root applied both owner-handoff proposals only inside a disposable archive of exact main `a6b7a21`, checked both with `git apply --check` and ran full `cargo check --offline --locked --tests --target x86_64-pc-windows-gnu`: **success**, 13.49 seconds, only existing unused `matches_site` warning. See the qualification summary in the parent directory. This is a typecheck, not native execution or installer qualification. No production commits or remote ref changes.
