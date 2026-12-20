# ReflexCore v225 · follow-up qualification

**Frozen base:** `0f9a77323af183b7f49fe011ed78fc173322a0cd`. **Public main verified at handoff:** `b61e7d3273ed151e8b1f0dd7c70bccbb7b46bf6c`. **Workers:** six GPT-6.2 Astra (`gpt-6.2-astra`) workers at `ultra`, on independent parallel work packages. This follow-up adds evidence, not new patches.

**Decision: ready for independent Codex review and isolated Windows qualification; not qualified to push or merge.** The three original patches still apply individually and together to the sampled public main without overlap or whitespace errors. No target files changed between the sampled main and frozen base. `git apply --check` is not proof that the runtime works. No Windows binaries or tests were built or run here, no Git branches were pushed, and no operator state or live index was used. The existing inbox bundle remains unchanged.

| Worker | New result | Integration boundary |
|---|---|---|
| 01 · Vision / Oracle | 47 modeled stream cuts; 45 partial cuts collapse to SourceLost, unlike a truncation-aware predicate. Quantified the short eligible first-frame window after a heartbeat. | Diagnose EOF first on an owned synthetic WPF fixture. Defer changing presentation policy until observed. No patch. |
| 02 · Git | Forward applies, reverse does not; independent combined check passed on sampled main. [Open #265](https://github.com/triple6xseven/ReflexCore/pull/265) overlaps historical Studio provenance, not patches 03–05. | Do not duplicate the provenance port while #265 is open. Refresh exact remote head immediately before any integration. |
| 03 · Flow | Six reduced sink cases passed; the normal Goal path preserves typed outcomes and no automatic effect replay was found. Other stdout, event and receipt failures are separate. | Ready for narrow review. Run the exact unit filter and owned Goal control in 03.md. Do not claim end-to-end hardening. |
| 04 · Media / Shelf | 137 portable assertions per arm, seven baseline failures and none on the candidate. A committed early Stop and publication share one journal lease; live closeout does not authorize ambiguous recovery. | Run the exact native late-Stop fixture and a recovery smoke in 04.md. No claim about native scheduling or actual Shelf behavior. |
| 05 · File Intelligence | Three Linux SQLite WAL runs preserved old/new generation isolation, counts and rollback. Recognized read-only WAL could still create sidecars; absent/empty main stores were not initialized. | Run the two Windows NTFS gates in 05.md. Validate read-only open after writer close, checkpoint after cancel, and positive parity; do not add a writable fallback. |
| 06 · Batch / assets | Ten generated Linux staging cases passed. Named stages can survive hard exit, including with full image bytes. | Prefer bounded report-only recovery for design review; no automatic deletion and no assumption Linux handle behavior transfers to Windows. No patch. |

## Smallest promotion gate

Use disposable Windows fixtures against the exact candidate revision. Run the two focused Rust cases (03, 04), then the File Intelligence absent/empty-store and positive framed-session cases (05). Preserve the expected baseline failures, candidate passes, source/output and approval invariants, and binary SHA-256. Run the narrowly affected integration controls from each report. If any gate fails or the current revision overlaps, stop and record the result. A selectively reviewed feature branch is sufficient for cross-PC sharing after proven results; this packet does not authorize a protected-main merge, installation, or release.

The follow-up `manifest.json` binds the six new reports and this summary. The cross-device archive also includes the separately sealed original reports and three unqualified patches under `original/`.
