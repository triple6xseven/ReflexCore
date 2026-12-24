# Independent production owner proposals — f47efd375dbeb8a7f0d00d98043e0bd40dc2b3de

Three small demonstrated fixes are presented as patches, not changes to production files. Apply individually and review as the responsible integrator. Each was applied together on a fresh exact main archive and the full Windows GNU target typecheck passed: cargo check --offline --locked --tests --target x86_64-pc-windows-gnu, 3.29 s (warm cross-build target), existing matches_site dead-code warning only. No Windows native GUI/NTFS/codec publication qualification and no merge.

- Batch: raw RGB equality cannot verify opacity when tRNS metadata changes the decoded alpha. Independent EXPAND decode confirms alpha 0/255, unlike source; reject tRNS. 3/4→4/4.
- Browser Media: check static frame flags again after consuming the complete PNG; late frame control was accepted by first-frame-only proof. 1/2→2/2.
- File Content: stop/deadline during the last SQLite selected-scope query can escape the terminal gate; check at read admission, after read and after JSON construction. 6/11→11/11.

Six independent contributors: content, photo, batch boundary audits; atomic visibility/history witness, independent physical resource/identity witness, and skeptical root protocol review. Root authored qualification and publication, no other agent's production branch touched.
