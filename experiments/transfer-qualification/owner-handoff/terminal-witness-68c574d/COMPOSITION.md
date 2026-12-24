# Combined owner candidate: resource qualification + terminal witness

Pinned main 68c574d64f5add0b9310dc356f22b5ad91626eb4. Cross-handoff qualification only. No production edits or activation. Both draft handoffs remain owned by their designated integrator.

The terminal-witness proposal and the resource series from #390 overlap exactly `src/flow.rs`, `src/skill_registry/sdk.rs`, `src/skill_registry/experience.rs`. Both application orders independently produced byte-identical complete selected outputs, including terminal T/F/U persistence and the experience row cache. The stale UIA privacy/snapshot pair (`src/privacy.rs`, `src/uia_explorer.rs`) is deliberately excluded as a unit: privacy input changed in main and must be reconciled with its owner.

**23 patches, 25 distinct paths, 25/25 before-blob identities checked against exact main.** New before/after hashes are in `composed-manifest.json`; applying each old standalone manifest to the other's after-state would correctly refuse. The synthesized full diff SHA-256 was 798493e5947e222c194282433711580b02a8d76f1d7d0f16da32f0a8cfc723b6; all 25 endpoints reproduced by independently applying that synthesized diff in a third candidate. The earlier large patch texts are not duplicated here.

Combined current-source candidate was reconstructed from local 818ffb4a + exact P0 diff + the two current main source files (privacy and window_diff); old #381/#389 archive evidence omitted for compile, no production source change omitted. Fresh full `cargo check --offline --locked --tests --target x86_64-pc-windows-gnu` passed (55.38s; existing unused matches_site warning). Exact source-derived terminal host suite passed 4/4, physical exact-SQL lifecycle suite 12/12 on the composition. Existing individually qualified resource optimizations remain separate host evidence, not a claim that the full runtime was exercised. The strict compose helper itself was also run successfully on locally available 818ffb4a, whose selected inputs matched; it was not run on a locally cloned full remote ref.

Reproduce with one fresh source ref and new output directory outside any Git checkout:

```sh
python3 compose.py --repo /path/to/ReflexCore --ref origin/main \
  --resource-root /path/to/ReflexCore/experiments/transfer-qualification/owner-handoff \
  --witness /path/to/terminal-witness.patch --out /new/combined-candidate
```

All inputs verified before any patch, both orders freshly compared, all actual paths and final modes/digests compared; fail closed at any changed source. It creates no refs and does not change the source checkout. If main moves, rerun and requalify only genuinely overlapping changed sources.

**One native migration, not two.** Integrator should test and qualify the composed accepted candidate once: old admitted sample stays history-only and Stale; reuse refuses without output/count change; explicit revoke, re-qualify and admit; on actual owned Windows fixture, one independent match produces one typed side row and one compatible experience row. Bounded mismatch, oversize, compound control, pre-verifier Stop and observed late cancellation remain distinct. Windows/NTFS/COM/WinForms, actual lifecycle and owner trust are not native-tested here. The ModelPanel total deadline and malformed catalog caveat from #390 remain; no new native performance claim. The UIA stale pair remains a separate owner issue.
