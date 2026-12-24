# Three owner handoffs at f47efd375dbeb8a7f0d00d98043e0bd40dc2b3de

Three independently demonstrated improvements, as application patches only. Fresh exact main archive with all three applied passed full Windows GNU cargo check --offline --locked --tests --target x86_64-pc-windows-gnu in 12.26 s (only pre-existing matches_site warning). Native Windows execution, performance and integration are separate. Main has not been changed.

- Shelf preview static PNG proof: reject trailing frame metadata, 1/2→2/2.
- StagedFile: apply same-parent/safe leaf checks regardless of path length, 2/4→4/4 modeled exact decision boundary, native fixture supplied.
- Live index: directory structural events revalidate known aliases inside moved subtrees; 3/6→6/6 plus two SQL controls, 8/8.

Six roles: three owner audits, independent contract semantics, independent actual-storage witness, skeptical Rust verifier review. One root publication. Apply patches with current owner review, not on unrelated branches. Previous cancellation patch to live reconciliation is independent and must be checked against latest source before combining.
