# ReflexCore P1 — qualified acquisition and representation, owner handoff

Main reviewed and latest integrated geometry base: `ef5d9a381ac25f8aaf45323cbe19de434c6c0af0` (PR #324 merged). The source of all P0 models and contracts remains exact PR #321 head `fbf0894e501446ef4a9635080a7ce56482caf190`, not merged at this check. No real Game X input, private profiles, Windows deployment, candidate activation, or new production stores.

## 1. Actual acquisition boundary: verified file effects, not return codes

`02-owned-acquisition/` is a test-only Rust crate. Reproduce in Linux with cached deps:

```sh
cd acquisition
cargo test --release --offline --locked -- --nocapture
```

35/35 passed, repeated same sample count and SHA. The model and contract are exact P0 sources. The original 15 gate/contract tests + 3 model tests, plus actual byte-readback/owner tests. All file effects occur in generated disposable test-owned roots, removed by the owner. Actual read-only handle write failures are valid settled no-progress only when the independently read state matches before. A purported success with corrupted bytes, wrong/unselected output, source replacement, foreign root, or stale state does not become a sample.

A skeptical independent pass found two defects in our **new prototype** before hardening: a different root with identical normalized decision could supply a valid-looking receipt; an idempotent write could be re-issued before the training ledger refused replay. A third sequence gap followed: known dispatch event was discarded on Unknown closure. Fixed using one owner-held exact root dev/inode and file Snapshot reservation, one-shot dispatch consumed before any I/O, owner-held attempt settled only against bound root, and known dispatch sequence floor without fabricated post-read. Skeptic reran 4/4 independent red/green controls (foreign root, repeat effects before/after settlement, file replacement, monotonic unknown closure), all green. Separate 13/13 independent file classifier tests. The before-owner and before-sequence source versions and logs are included for reproduction. The prototype only establishes controlled end-state equivalence and binding in an isolated Linux process, not concurrent filesystem ownership, cryptographic trust, production permission, atomic durable deduplication, or a Windows acceptance test. Do not copy raw helpers into an external public API.

Real bounded fit: 15 planned training cases, one interrupted, 14 independently verified actual samples; one independently verified holdout excluded. Fresh 640-byte model parameters changed deterministically:
- initial SHA256 `47220f4c4862398aef27159e97ff69082363f1e128c561a4db58b0c867a64927`
- final SHA256 `db3ddee9c729952be359458c020a0430d062fbda8dafbec846b00495a567e873`
No parameter persistence and no generalization/activation claim. Do not join these actual logical per-file units to an unrelated Game X unit schema.

## 2. Feature v2: fix saturation; preserve negative evidence

`03-feature-v2/`: exact independent predeclared study, 3 new families / 1,632 synthetic cases, 4,924 checked alternatives with identical witnessed outcomes between representation arms; 28/28 tests. Original P0 report reproduced byte-identically. Versioned effort/demand ratio estimate/(estimate+budget), no v1 weights scored as v2, no hidden outcomes as features, no retuning previous holdouts. Target holdout duplicate feature cases 9→4, conflicting outcomes 5→1, one unavoidable tie remains. Demand/effort artificial saturation 1,100/1,132→0. On 342 verified cases:

| arm | v1 | v2 |
|---|---:|---:|
| unchanged heuristic | -.17448 | -.17448 |
| frozen source | -.18915 | -.14539 |
| target scratch | -.29343 | -.32782 |
| target transfer | -.21239 | -.18853 |

V2 transfer improves vs V1 +.023856, but v2 adaptation regresses from frozen v2 by -.04315 and loses to heuristic by -.01406. Source retention v2 -.01181. This is a solved representation defect, not solved cross-domain adaptation; a candidate must remain inactive, and a new fit/replay study needs its own predeclared independent families. Keep the strongest verified baseline with comparable units rather than promoting due to hash changes.

## 3. Source progress and candidate authorization

`05-stall/`: exact pinned source pulse reproduced three identical wire transcripts from continuous, unreadable/gapped and sparse histories. Nine of nine qualification tests. A typed, pre-decision observation series checks run/session/generation/goal/strict sequence, freshness, gaps, Unknown and interruptions; it is a feature only, not causal effect. Fixture intervals 650/1300/4000ms are test constants and not calibrated private Game X timing.

`04-admission-sketch/`: 4/4 grouped tests in standalone in-memory prototype. Exact artifact/report/frozen panel identity, authorization distinct from qualification, per-adapter select and rollback only to still-valid approved version or baseline. Revoked, stale approval, replay, foreign schema/units/verifier, unknown and interrupted denied. This is not a production fit provenance or persistent authority, and does not change current SDK.

## 4. Architecture debt: verified handoff proposals (not committed)

- `owner-handoff/world-ambiguity.patch.txt`: prior owner patch; fresh ambiguity no longer hidden by expired previous known value, using existing refusal policy.
- `owner-handoff/uia-selector-proof.patch.txt`: a metadata getter error used to be a definitive nonmatch, permitting false `not_found` or `assertion_passed` on a potentially incomplete scan. Tri-state result maps inconclusive to existing `scan_incomplete`; known later exclusion remains possible. Portable exact-function COM-shaped in-memory tests before 3/7, after 9/9; zero assertions in five inconclusive fault scenarios; healthy paths unchanged. `owner-handoff/uia-fixture/` contains source/test logs and secondary NativeStatus negative spec; current production caller already guards that issue, no extra patch. Full native live Windows provider qualification pending.
- `owner-handoff/retained-folder-proof-and-boundary.patch.txt`: combined earlier stale-byte-proof fix + optimized pin lifetime in one source file. Apply combined, not both incremental and combined. If prior proof patch is already present, `retained-folder-boundary-opt.patch.txt` is the incremental alternative. Revalidate exact retained duplicate predicate after each model wait, retain only the necessary native pins during the next local operation/final receipt, drop before model wait or stdout. No cached metadata as content proof and no new persistent data. Exact extracted loop + real Linux 16×1MiB files, 10 alternating matched pairs: conditional no-duplicates→largest 48→32 MiB, median 23.060→17.040 ms; duplicate-last 32→16 MiB, 16.019→9.508ms; matching group no fallback 32→16 MiB, 3.348→2.234ms; metadata-only zero content reads unchanged. Restored-mtime replay still discards stale fallback; 3 proposals/2 verifying steps both arms, 8→6 reads. Native Windows sharing/locking test still needs execution. `owner-handoff/folder-benchmark/` includes actual source extractions, matched raw results, and portable benchmark script (only path configuration adapted for transfer).

Root applied the three owner patches **only to a disposable pristine archive of current main** `ef5d9a3`, `git apply --check` all passed. Full `cargo check --offline --locked --tests --target x86_64-pc-windows-gnu` succeeded (11.95s, only existing matches_site warning). This is typechecking, not physical Windows execution. The production runtime remains untouched; the integration owner must qualify and land actionable patches normally.

## 5. Separate one-file geometry follow-up

Earlier clearance patch separately published after #324 merged, no duplicate PR: draft #326, HEAD `24d8d45d38f43538f488b007b9669281c35f04cc`, BASE `ef5d9a381ac25f8aaf45323cbe19de434c6c0af0`, exactly `games/strategy/lab/assault.rs`, +92/-1. New actual standalone source test 83/83 on current main+patch. Prior independent 54/54 generated red-fragment counterexamples fixed, 168 disk parity; no game input. No forced updates, merge, installer or deployment. Codex handles integration.

## Roles and next decision

Six isolated AI-assisted reviews covered: source continuity; versioned representations; exact policy admission/rollback; shared UIA verifier; folder proof/optimization; independent actual-effect falsification. Root integrated real owned file acquisition and fixed independent blockers, repeated bounded fit, packaged all exact materials, typechecked three owner patches and pushed the allowed one-file branch after its predecessor merged. Further training requires comparable real feature semantics and independent controlled source/target panels; never qualify a regressing update because its weights changed. No unrelated production areas or persistent state were changed.
