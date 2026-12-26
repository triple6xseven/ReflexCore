# Owner handoff — independent terminal witness in the existing skill memory

Source pin [68c574d](https://github.com/triple6xseven/ReflexCore/commit/68c574d64f5add0b9310dc356f22b5ad91626eb4). A source-derived **proposal patch**, reproduced and type-checked in a disposable current-source reconstruction. Not applied to the production runtime, installed profile, or shared owner branch. No game input, new runtime, model fitting, skill promotion, release, installer or merge. This is the first actual owner integration step from Study 36, not a further synthetic learning experiment.

## Defect and smallest counterexample

Current `saved_text.rs:257–260` returns the same legacy VerificationFailed for a complete bounded mismatch and an oversized read. `experience.rs:470–483` treats every generic VerificationFailed as verified_mismatch. A failed compound SDK negative control can also cause that fault after its nominal artifact matched. No mere error category proves that a terminal verifier independently observed a mismatch.

The proposal keeps the public Evidence schema, qualification/World call signatures, normal Faults, and existing v1 SQLite DDL and report format. The existing late cancellation result is tightened: a known stop observed at the final experience boundary is now propagated instead of reporting success. In the actual owned single-target admission/SDK Preview path, a one-shot, run-bound witness passes through admission → SDK selection → flow → explicit admitted readback. The independent readback is the only constructor for its outcome:

| Actual condition | New terminal label | Legacy execution effect |
|---|---|---|
| Complete matching UTF-8 bytes | T | verified_match |
| Complete bounded valid UTF-8 mismatch | F | verified_mismatch |
| Attempted reopen/read unavailable | U | unknown |
| Oversized prefix or invalid UTF-8 | U | unknown (public VerificationFailed preserved) |
| Not attempted, rejected identity, invalid path or cancellation | no label | existing unknown / cancelled |
| Qualification or compound SDK negative-control profile | no label | public qualification/effect behavior remains distinct |

The terminal observer consumes the same bounded read, no second file read and no retained path, file content, machine identifier or model dependency. It adds one small row per actual witnessed retained run in the **existing** private goal-memory SQLite database. The additive table and trigger are checked exactly; the v1 source schema is unchanged. Finish updates the existing running row and inserts the associated terminal outcome in the same immediate transaction. Equal replay is idempotent, conflicting/missing/recovered records cannot create labels, no old records are backfilled. FK enforcement plus preexisting-orphan rejection guard current writer; prune trigger also removes side rows when old writers with FK disabled delete retained parent rows. Recovery leaves interrupted attempts without labels. No new report/trainer consumer is introduced: owner can later join retained rows by run and existing exact compatible Identity, validating execution-effect/outcome tuple, never unfiltered table contents.

## Verification

- All seven input Git blobs equal exact current main; [manifest](manifest.json) lists before/after SHA-256 and Git blobs. Patch SHA-256 `bd76bae4bfa241496f50244aa695f13ef38265a43c1ce6b06aa042cbcfc0e6bf`. Fresh independent git apply --check/application reproduced all seven after endpoints. Scope: flow, admission, sdk selector, sdk effect, saved_text, experience and experience native tests only.
- Full Windows GNU x64 `cargo check --offline --locked --tests` passed against reconstructed current main and final candidate (4.37s incremental after prior clean check; existing unused matches_site warning). Native Windows execution was not performed.
- [qualify-readback.py](qualify-readback.py): 4/4 source-extracted Rust host tests, actual generated owned physical files. Includes original vs proposed classifier for generic VerificationFailed, same exact public fault for bounded mismatch/oversize with distinct typed labels, malformed encoding, missing, hardlink, wrong/repeated run, qualification control, and observed late cancellation changing result to cancelled with no label. Linux path/handle identity, cancellation signal and DB finish are explicit seams; not native NTFS proof.
- [qualify-sql.py](qualify-sql.py): 12/12 physical SQLite lifecycle tests extracting exact final SQL/DDL. Byte-equal original v1 DDL, legacy read-only unchanged, T/F/U/no-label distinction, hostile schema/wrong-kind rejection, crash after each write and migration rollback, idempotent/conflicting/late terminal deliveries, 256-row retention with FK ON and downgrade FK OFF, direct orphan rejection before new run. Lifecycle harness is SQL-equivalent, not native Rust/WinForms. Separate three native regression tests included in patch and Windows-type-checked; not run.
- Six independent roles audited readback, SQL, classifier/compatibility, full call chain, adversarial controls and native owner acceptance. A separate prototype source-extracted dispatch harness passed 4 tests with actual owned physical files and Windows seams; it is not the final candidate and is not included in the 16 final-host test count. Skeptic found late cancellation and run-derived path ownership caveats; fixed known cancellation and wrong-schema acceptance in final patch, documented remaining ownership boundary.

Reproduce in a new disposable current checkout (never an active owner checkout): verify manifest inputs, `git apply --check terminal-witness.patch`; apply only after owner review. Keep an unmodified baseline copy.

```sh
python3 qualify-readback.py /candidate /new/harness.rs --baseline /baseline
rustc --edition=2021 --test /new/harness.rs -o /new/harness-tests
/new/harness-tests
REFLEX_SOURCE_CANDIDATE=/candidate/src/skill_registry/experience.rs \
REFLEX_SOURCE_BASE=/baseline/src/skill_registry/experience.rs \
python3 qualify-sql.py
```

## Owner gates / remaining gaps

1. **Compatibility is intentionally strict.** Admission and experience fingerprints include saved_text/flow; SDK fingerprints effect implementation. The additive observation and explicit experience v2 identity namespace make old admissions stale and old ambiguous labels historical, not deleted or retroactively corrected. Explicit revoke → fresh review → fresh qualification/admission. Do not waive fingerprints or claim generic unchanged-effect upgrade equivalence. Optional baseline World tests asserting older admission compatibility are not qualified for this intentional change.
2. **Native acceptance:** disposable unlocked Windows VM/logon, private CWD and TEMP/TMP, exact trusted fixture and example bundle. Run existing Test-SkillAdmission.py and Test-SkillSdk.py. Review creates no learning row; single-slot/SDK Preview admitted actual independent verified save => one T. Exact same repeated read-only memory should not add rows. Recovery/cancellation before verifier => no side label; stale admission refuses; explicit revoke/requalify. SDK Regression compound positive+negative-control must not mint a typed row. In existing experience/tests.rs, independently generated owned exact, differing, too-large, missing, unreadable (sharing-deny handle), wrong-run, invalid encoding and hardlink inputs exercise the actual readback seam; the three proposed Rust tests are a starting point, native sharing and UI lifecycle should be separately qualified. No modification of trusted fixture script or actual user DB.
3. **Ownership limits:** current admitted path's fresh run-derived directory and owned window + NTFS/single-link verification are inherited, not strengthened into cryptographic writer lineage. A concurrent same-user replacement before reopen could still present another regular file at that name. A stronger ownership gate would bind the independently read artifact to a pinned creation identity using existing local-file owner primitives. Do not fit untrusted or externally edited DB rows, or promise adversarial provenance. Stop is sampled at the final known-cancellation gate, not atomic with the external operator's later input.
4. **No World join yet.** World Planning returns an inspection-only ticket from a separate session/fixture, then destroys it; a separately approved queue execution is a new run. Matching route shape never joins these. Future owner must record actual dispatch of a fresh ticket within authorized run before effect and preserve same revision/observed-prefix provenance. This patch supplies only typed actual terminal receipt and persistence, not that predecision join or a trainable feature adapter.
5. Next owner action: review the seven-path patch and native migration test; then establish the actual owner-operated ticket→run link. Do not activate a learned policy solely because new labels are collected.
