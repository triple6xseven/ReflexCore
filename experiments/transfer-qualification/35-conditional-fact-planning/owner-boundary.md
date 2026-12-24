# Existing owner boundary: no parallel intelligence runtime

Independent read-only source audit (production base 818ffb4a, unchanged in archive main a28c60c; P0 candidate adds isolated Transfer Lab). No live Windows execution or production writes.

- `src/world/tracking/reconcile/planning.rs:69–113,263–316,320–370` already binds revision to session/entity generation, sequence, capture, compatibility, verifier and monotonic TTL; evaluate is inspection-only. `tests.rs:124–136` covers a newer positive observation superseding a prior evaluation. `src/world/tracking/reconcile.rs:131–168` independently binds UI and disk evidence into an admissible observation window.
- `ui/VisionPreview.cs:97–109` rejects stale presentation and exposes pixels only synchronously; presentation is not effect verification.
- `src/skill_registry/experience.rs:15–29,326–354,379–413,470–483`: an initiated operation records verified_match/mismatch/unknown; it does not yet record ordered fact predecessors and revision-bound per-query evidence. Duplicate events do not create a new record.
- P0 `src/transfer_lab/contract.rs:44–79,122–149` validates panel, legal outcomes, unknown and metrics, not continuous same-revision proof provenance. No training on current live UI/game observations is authorized by P0.

Neutral counterexample: at revision 41, A=true and B=false; at revision 42, A=false and B=true. Combining A41 and B42 yields a false conjunction even though neither revision satisfied A AND B. An independent SQLite memory fixture reproduced this; the existing World State revision boundary is the correct owner to refuse such composition. Physical file/SQL fixtures in this study separately qualify all-local-T but incompatible/missing independent settlement.

## Proposed owner-facing contract (not implemented)
One World State owner, no second runtime: `inspect_next(ticket, expected_revision, ordered_prefix, fact)` consumes an admitted, typed, same-owner prior; reserve full route budget first, re-check revision before and after independent read, record F as refusal and close remaining suffix, U as missing evidence, revoke on superseded revision. Do not label an unissued query as failed. Prediction proposes a read sequence only, never grants execution authority. Separately verify independent terminal effect. Start in shadow/replay with explicit admission gates and actual owned Windows evidence, compare to equal-cost deterministic lookahead under unseen task families. No live input, controller or Studio changes are included here.
