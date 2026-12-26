# Independent physical-file folder inspection v2 qualification

The control is the production folder loop at 7279fb3d251c72a389ce2d57b7fe0a24558c3959, Git blob 4037c42de4746a7d24bde9e2c46d62c3b567212d. The tested proposal is blob aa1723bf663581ada837829d233e1cb81398a8f0, SHA-256 1034e489cdbed73fa5e699e9864e2a688007bf45648d4eb32ca43dddf088637f. This is a Linux-only process test. No borrowed live data, Windows pin security, real model, GUI or training.

Use the existing pinned source extractor, Cargo.toml and lock from the control fixture (PR #396, fresh-61cccc4/handoff-control). Generate its original.rs using the original clean checkout:

    python qualify-handoff-control.py /path/to/clean-original original.rs
    python build-handoff-v2-panel.py original.rs /path/to/proposal/src/handoff/owned_agent/inspection.rs src/bin
    cargo build --locked --offline --bins
    RAW_RECEIPTS="$PWD/raw" python shipping-panel.py target/debug/baseline target/debug/shipping > result.json

The new extractor instruments the actual proposal's Goal, selector/admission, duplicate-byte partition, pin/inventory checks, run loop and v2 serializer. The probe at final_inventory_return is inside the final enumeration, BEFORE its return. The synthetic owner-stop callback goes true until exit. The model submit/reply probes check the callback inside the scripted model seam. The event selected counts an actual resolved choice, including one superseded at inventory refresh, never a successful server completion or derived receipt count. Mutations rename a distinct same-size inode immediately before the designated pre-dispatch inventory read, keeping injection consistent when model calls disappear. Scripted model identity = SHA256 of ASCII reflex-handoff-qualification/scripted-fixture-v1, not a local model. Readiness/time numbers are not performance claims.

22 matched inputs; 44 independent host processes. Expected results derive from Python reopening all physical file payloads, not from either implementation's finding list; model submissions/session attempts counted from separate stderr probes before comparing v2 metadata. Equal sizes with unequal bytes are not duplicates; tied largest files are both reported. Ten cancel seams, both orders of the conjunction, lazy lease, replaced generation, repeated replacements, five-choice cap, illegal proposal. Trace checks compare ordinals, row/model-call reconciliation, legitimate operations and superseded rows. Only the baseline intentionally published at final-inventory-return Stop. All proposed cases met the oracle, including late Stop; not atomic revocation vs stdout. JSON result SHA256 a05c8a3c6cdc299d823271883c70b708dbe8452b71a91753585cb3a8a898b4fa. Raw JSON receipts are test-only and regenerated on each run; elapsed_ms is not fixed.
