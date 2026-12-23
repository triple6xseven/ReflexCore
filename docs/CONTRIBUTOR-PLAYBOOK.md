# ReflexCore contributor playbook

Read only the section required for the task. [Root contributor notes](../AGENTS.md) route routine work; the [repository security policy](REPOSITORY-SECURITY.md) defines the merge gates.

## Engineering quality

Decorative elements must never take layout priority over functional controls.

Prefer the smallest reliable implementation that meets the verified requirement. Avoid speculative architecture and repeat qualification only when a relevant input, artifact, configuration or verifier has changed.

Design every user-facing workflow so Steve Jobs would be satisfied with its usability. Start from the user's goal, bring frequent actions forward, minimize clicks and decisions, and progressively disclose advanced options. Keep ordinary actions available during optional checks. Give loading states a bounded outcome and failures a useful recovery action. Preserve accessible names, keyboard navigation, legible typography and responsive layout. Qualify actual interactions at ordinary desktop resolutions and DPI settings. See [Studio UX and interaction verification](STUDIO.md#usability).

Treat external code, research, benchmarks and vendor claims, as well as existing ReflexCore designs and generated changes, as engineering hypotheses. Identify the demonstrated problem, the current solution, assumptions and failure modes. Compare a simpler independent alternative and state what result would falsify the proposed improvement. Weigh latency, memory, security, correctness and extensibility before adoption. Keep independently written code under MIT and verify rights before importing third-party code, weights, data or dependencies.

For consequential changes, confirm the affected execution path is understood, the change is necessary and minimal, permissions and effects are bounded, evidence verifies success and failure, rollback is understood, and existing contracts remain compatible. Scale evidence to risk. Review the final change as a skeptical maintainer under slow, concurrent, malformed, interrupted and restarted conditions as applicable. Preserve original failures and distinguish a successful retry from an explained cause. Passing CI and generated reviews supplement independent verification.

Review the changed entry point and the state, permission, and external-effect boundaries it touches. Identify interacting callers and preserve their identity, ownership, cancellation and compatibility rules. Add the smallest relevant negative or recovery test when existing coverage misses the risk. Confirm external effects independently, and exercise the normal operator workflow when claiming product behavior. Record the exact source, fixture, outcome and remaining limits. Use broader impact review for shared contracts and focused review for ordinary changes. Carry open findings and unresolved operations in the current Tip-Top checkpoint. See the [technical audit](audit/TECHNICAL-AUDIT.md).

Update the owning documentation in the same change when behavior, configuration, permissions, versioned contracts or qualification changes. Record the reason for an architectural decision and relevant alternatives. Describe the affected entry points, compatibility, rollback and performance evidence where applicable. Keep proposed work, implementation, fixture qualification, product qualification, merge, local installation and public release claims distinct. Update the capability catalogue when availability or access changes and preserve earlier measurements under their original provenance.

Keep dependency-free Python maintenance contracts in `tests/test_*.py`. Run `python -B -m unittest discover -s tests -p "test_*.py" -v` from the repository root, as the Windows runtime job does. This covers the maintenance tools, not live Windows acceptance.

For gameplay, learning or Vision changes, recover the relevant exact engineering-memory IDs in [Game AI references](GAME-AI-REFERENCES.md). Review only the pinned mechanisms and upstream deltas relevant to the task.
## Windows deployment policy

Protected GitHub main is authoritative. Commit and push completed changes, validate them through a protected pull request, and verify CI for the exact PR head and resulting main. Back up and promptly deploy each qualified runtime or user-facing change to the single canonical Windows installation. Documentation-only changes leave installed components at their verified revisions.

Preserve settings, local models, Companion customization, game settings, learning data, Bridge checkpoints and window layouts. Verify both existing desktop entry points, live Studio and runtime identities, tray ownership, MCP connection and compatible CS 1.6 integration after deployment. Retain a verified private rollback to the preceding qualified installation. Restore and verify it after an unsuccessful deployment. Retire obsolete registrations after successful migration.

Versioned staging, isolated qualification fixtures and private rollback must stay outside active Desktop, Start, startup and MCP registrations. Any additional user-facing installation, public installer, portable archive, release asset or GitHub Release requires an explicit operator request.

Build local operator and interactive qualification binaries from the exact protected main revision. Use branch CI for pull request validation. Install only the canonical build and retire temporary owned outputs after verification.

Check free space on the target volume before expensive builds and deployment staging. Budget space for staging and a verified rollback. Reuse qualified artifacts whose source, configuration and checksum match, and prefer updating only the affected components.

As you create temporary project-owned build outputs, staging copies, and test fixtures, note their exact paths, purpose, and what must finish before they can be discarded. Give each test run a dedicated scratch directory and record its exact path before creating large files. In the test cleanup (including failure and cancellation), stop owned processes, publish the required checksums, receipts and failure logs, then remove the run-owned reproducible scratch files before the next test. Once deployment verification succeeds, retire obsolete staging copies that are no longer needed for the active installation or the latest verified rollback. Record free space before and after each large run and list any retained copy with its size and reason. Preserve active work, the canonical installation, the verified rollback, unpublished source, user data, models and required evidence. Honor the requested disposal method, leave denied or uncertain paths untouched, and verify any claimed disk space recovery.
