# ReflexCore engineering entry point

The development baseline is qualified main. The integration branch records the earlier 0.8 consolidation. Use [ROADMAP](ROADMAP.md) for scope, [the original 1.0 proposal](architecture/REFLEXCORE-1.0.md) for intended boundaries and [the branch audit](BRANCH-AUDIT.md) for ancestry and dispositions. The proposal preserves the historical design from `756871d` beneath its current status note. Features in the blueprint require their own acceptance.

## Current status

[Browser Intelligence](CHROME-LOCAL-PAGE.md) enters through Studio Agent and the unpacked Chrome extension. Window observations and local heading effects use separate pipes and authorizations. The bounded window summary is outside the saved-text skill admission contract. No automatic download, filesystem indexing or remote MCP access follows from a browser pairing. [Media Hunter automatic image collection](CHROME-LOCAL-PAGE.md#start-auto-collection) needs a folder and origin grant in Studio and a fresh toolbar action. The extension discovers images as the visible document changes. The worker applies the current rule and verifies accepted downloads without further per-image prompts. The native queue shares the same publication and recovery logic with manual downloads.

The [Beta 1 Windows installer](https://github.com/triple6xseven/ReflexCore/releases/tag/v0.7.1-beta.1-windows.1) was built from [`c58e56b`](https://github.com/triple6xseven/ReflexCore/tree/c58e56b178b1a07188a918e66ddeb31df4278c7a). [Release qualification](WINDOWS-DOWNLOADS.md#windows-beta-1) links the exact CI, package and verification scope. [Windows Preview 4](https://github.com/triple6xseven/ReflexCore/releases/tag/v0.7.1-alpha.2-windows.4) remains available for the earlier portable and game add-on downloads from `bdfbc188b185ca1ab50e5ea7aa9f20bf57ed3b53`. The [technical overview](TECHNICAL-OVERVIEW.md) explains the present execution path and the research program.

For the public package and a separate candidate qualification record, see [Getting Started on Windows](WINDOWS-DOWNLOADS.md#release-qualification). The release page, development branch, installed runtime stamp and installed Codex plugin each identify a distinct artifact.

The maintained development scope is architecture stabilization through qualified main. Read the [Rust manifest](../Cargo.toml) for the source version and the [Windows download guide](WINDOWS-DOWNLOADS.md#release-qualification) for the qualified package; neither identifies the installed runtime. The separate [Bridge 0.4.2 release](https://github.com/triple6xseven/ReflexCore/releases/tag/reflexcore-plugin-v0.4.2) remains experimental. A local installation has its own build provenance and plugin identity. Use the [capability catalogue](FEATURES.md) to trace entry points and check local identities before relying on a capability.

Available workflows include Studio and CLI handoff checks, supervised extension renaming, verified text composition on a matched runtime, and MCP development recovery. Background WinForms uses owned fixtures. Notepad requires the correct foreground owner and explicit consent. Companion, Shared Control and ReflexVision have separate operator controls. GoldSrc and learning experiments are opt-in; historical results apply to their named fixtures.

Use [Studio](STUDIO.md), [downloads and installation](WINDOWS-DOWNLOADS.md), [the security policy](REPOSITORY-SECURITY.md) and [the roadmap](ROADMAP.md) for operator use, release provenance, publication and future scope.

## Component map

- [Local file checks](../src/local_files.rs) read Windows identities and link information by handle. Batch owns output publication. Handoff and File Intelligence keep their own selection rules. The standalone FIDX reader rejects missing or zero file identity and checks for pending deletion and directories before accepting a single link. [Integration evidence](BRANCH-AUDIT.md#december-21-review-of-the-two-dot-branches).

- Native execution owns UIA isolation, identity, cancellation and independent verification. The opt-in session worker and process baseline descend from `efa3436` and instrumentation from `53bb69b`. [Runtime](COGNITIVE-RUNTIME.md) and [measurements](BENCHMARKS.md).
- Phase C at `2b92bff` adds an approved composition queue, typed execution and terminal readback. Rust owns effects and receipts, Studio and MCP submit to the queue. The shell never promotes an interrupted publication to verified. [Contracts and reproductions](UNIVERSAL-SKILL-RUNTIME.md), [queue](QUEUE.md).
- The developer observer, Revision Guard and durable catalogue descend from `448d55e`. Git selects evidence by branch and blob. SQLite holds reconstructible retrieval state and private worktree-local checkpoints. Repository evidence carries no execution authority. [Observer protocol](CODEX-INTEGRATION.md), [MCP tools](MCP.md).
- Studio hosts the Windows operator interface. Model services are optional. Offline lab and companion experiments retain separate identities, inputs and qualification. Existing experiments inherited from main are available under their original constraints.
- The installed operator runtime is independent of this source branch. The previously deployed `819ac84` lacks tasks/compose-text.ps1. Its separate MCP queue must refuse submission. A matched runtime, worker and Studio checkout supports the approved workflow. Neither source integration nor plugin installation deploys a Windows runtime.

## Skill inventory

Rust serializes IDs, versions, typed inputs, effects, capability sets, restrictions and verifier names from `src/skill_registry.rs`. Run `reflexcore learning registry` (or MCP `list_skills`) for the executable contract; editor binding checks use `learning bind`. The operator also has application-specific workflow actions, such as handoff verification, which use their own queue manifests.

The separate [Skill Transfer pilot](SKILL-TRANSFER.md) uses `learning transfer` and an independent typed capsule/episode format. It cannot grant an SDK admission, submit work through MCP or change the current runtime registry.

- `artifact.verify_saved_text@1` consumes an owned saved file and expected text, requires owned_artifact and reopen_disk, and emits typed evidence from bounded ordinal disk readback. WinForms supports foreground/background, Notepad requires foreground consent. Verified on the Phase C fixtures.
- Composition v1 binds editor.create_document, artifact.verify_saved_text, artifact.derive_text and artifact.verify_derived. Four or six steps consume only verified predecessor artifacts. Explicit create/read/derive/publish authority is required. See `src/skill_registry/composition.rs`, `tasks/Test-TextComposition.ps1` and the terminal crash cases in `tasks/Test-Handoff.ps1`.
- `motion.probe@1`, `motion.fixed@1`, `motion.calibrated@1` and `cs16.advance@1` are experimental motion operations. Probe observes response, fixed and calibrated pulses verify settled position, the GoldSrc pulse requires the owned practice adapter and fresh displacement. Registry tests cover capability refusal. Their outcomes apply only to the named fixture.

The Codex skills are instructions shipped together with the plugin. Version follows the plugin manifest. Bridge recovery uses the enrolled MCP connection or the verified native observer fallback.

| Skill | When to invoke and example | Evidence and restriction |
| --- | --- | --- |
| reflex-continue | Continue an active engineering milestone | get_development_context with cwd, branch and component. Compare HEAD and next operation. |
| reflex-resume | Recover an interrupted test | Same worktree-bound tool. Reconcile outstanding operations and exact pending CI before repetition. |
| reflex-validate | Check the release used by the current change | get_validation_evidence with cwd and branch. Verify binary and fixture evidence independently. |
| release-check | Check a configured release folder | list_projects, submit_saved_handoff or submit_handoff_check, get_task_result. Studio approval precedes execution. |
| offline-lab-evidence | Explain a published offline run | list_lab_runs, list_combat_runs, get_combat_run, compare_combat_runs. Reads compatible observations only. |
| tip-top / reflex-continue-prompt | Resume a verified task or prepare a continuation | [Tip-Top](TIP-TOP.md) has explicit continuation, status and prompt-only modes. A rehearsal or saved plan cannot authorize a repeated effect. |

## Qualification and release

On Windows run `cargo test --locked`, `cargo build --release --locked`, and `dotnet build ui/ReflexCore.Studio.csproj -c Release`. Run the queue and observer checks listed in .github/workflows/windows-runtime.yml. On an unlocked desktop run the Control Center with -UiSmoke. Run `tasks/Test-Handoff.ps1 -Mcp -Composition` on an unlocked desktop (or add -BackgroundCompositionOnly for the owned background binding) for approved submission, negative inputs and terminal readback. Compare measurements only on matching inputs, authority and verification. The Windows preview packaging procedure is separate; see [distribution](WINDOWS-DOWNLOADS.md). Keep private queue data, models and operating configuration outside the source package. See [the repository licence](../LICENSE) and [companion asset terms](COMPANION-ASSET-LICENSE.md); individual assets and model licences apply independently.

## Continuation

Recover the active objective, operation status and CI by exact SHA from the approved integration worktree. Consult the roadmap when no declaration is available. Promotion of a discovered binding still requires independent fixture validation and approval. The SDK boundary is local declarative packages over the owned fixture. [World State](WORLD-STATE.md) exposes observation, tracking, reconciliation and diagnostic planning. The proposed plan alone carries no execution authority.

## Historical 0.8 consolidation evidence

At consolidation there were 27 remote heads, 31 pre-existing local branches and 17 original registered worktrees. Four trees had existing changes. Recovery refs and private backups were created before integration. Local main was at 2b3fefd and origin/main at 9ff7177. The single published Windows release was v0.7.1-alpha.2-windows.1. No dependency or asset licence changed.

The combined checkout passed a locked Rust release build, 132 Rust tests (two ignored), Studio compilation and UI smoke, queue recovery and cancellation, supervisor loss during the terminal move, MCP background composition with two independently reopened outputs, developer provenance, worktree/branch and memory isolation, schema-1 rebuild and partitioned lookup. Packaging the ordinary handoff fixture exposed an unconditional developer guard dependency; the bridge now loads the guard only for developer tools. The matched-runtime fixture checks actual MCP submission and changed approval rejection. The installed split runtime continues to refuse unsupported composition.

Foreground Notepad returned process_failed twice. An isolated adapter diagnostic identified foreground_unavailable. The refusal preserved the destination; a live foreground success on this combination remains outstanding. Historical Phase C and current checkout qualification are distinct. No game or companion policy changed. A relative Markdown link check covered 36 files (local file targets only).

A fresh Codex client exposed a host-dependent failure in Windows PowerShell module lookup. An inherited module path prevented the observer delegate from resolving Get-FileHash. The launcher now imports the system utility module from its own PSHOME. The worktree recovery regression exercises an isolated module search path. Installed stdio recovery after the fix returned the intended branch, pending CI identity and active integration policy; the bound preflight reply measured 2,687 UTF-8 JSON bytes.

Checking the same clean binary from Windows PowerShell 5.1 and PowerShell 7 exposed a second integration defect. Culture-sensitive path sorting produced different source fingerprints. New stamps use ordinal path ordering; existing v1 stamps retain their original comparison rules. The fixture includes punctuation-sensitive paths and checks the peer shell when installed.

## Main stabilization checkpoint

Use main for future development after the promotion checks. The integration branch holds candidate revisions until qualification. The downloadable Windows preview at `c972406` has its own release documentation.

- Preserve the verified Phase C source baseline and repair the known foreground and discovery boundaries independently.
- Port the installed overlay and hidden startup files from `819ac84`. The overlay and startup controls are documented in [Companion & Widgets](REFLEXCOMPANION.md).
- Qualify discovery separately and keep acquisition dependent on independent effect evidence and operator review.
- Validate local runtime and startup migration independently from source promotion. Check the runtime's Studio, worker, queue and provenance together.
- Recover active work and exact CI from the observer. If an installed workflow is unavailable, consult [MCP compatibility](MCP.md) and the [roadmap](ROADMAP.md).

The direct deterministic Notepad adapter verified an owned Unicode file with zero model calls. A separate queue run refused safely. A diagnostic of the real tray launch recorded AllowSetForegroundWindow returning false for the worker PID. Windows requires the grantor to have foreground authority. Queued Notepad therefore remains conditional on the approved editor becoming the verified foreground target. No activation rights or input checks were relaxed. See [Windows foreground permission](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-allowsetforegroundwindow).

## Bounded Phase D discovery candidate

Use the release executable with `learning discover` and pipe the contents of `examples/discover-document-preview.json` to standard input. The native runtime validates the descriptor, checks its declared capabilities and retains the independent verifier identity. It opens only the owned hidden preview fixture and reads its Output value. The result has candidate status and pending effect verification. It has no executable registration or queue authority. Windows PowerShell streams with and without a UTF-8 BOM use the same 4,096-byte input budget.

Windows run 46163044852 passed on the isolated fix at `0178173`. The integrated Windows workflow repeats the nine unattended rejection cases, including BOM validation and bounding. Run `tasks/Test-SkillDiscovery.ps1 -Interactive` on an unlocked desktop to qualify the owned preview binding and foreground preservation.

## Continuous integration from main

Use the qualified main revision as the starting point. A review branch carries tests and implementation evidence. Check live GitHub rules before publishing. Promote from a pull request only after the exact head passes its applicable checks and GitHub permits the merge without an exception. Record the resulting main SHA and CI in the observer. Use [branch reconciliation](BRANCH-AUDIT.md) for experimental dispositions and [the roadmap](ROADMAP.md) for the next milestone. The downloadable package still follows its own release revision.

| Area | Current authority |
| --- | --- |
| Runtime ownership and operation contracts | [Runtime](COGNITIVE-RUNTIME.md), [Universal Skill Runtime](UNIVERSAL-SKILL-RUNTIME.md), [queue](QUEUE.md) |
| Operator controls and Windows installation | [Studio](STUDIO.md), [Companion](REFLEXCOMPANION.md), [emergency stop](EMERGENCY-STOP.md), [distribution](WINDOWS-DOWNLOADS.md) |
| Vision and local experiments | [ReflexVision](REFLEXVISION.md), [local team lab](CS16-LOCAL-TEAM.md), [game benchmarks](CS16-BENCHMARK.md), [local learning](LOCAL-SKILL-LEARNING.md) |
| Development and evidence | [MCP](MCP.md), [Codex integration](CODEX-INTEGRATION.md), [benchmarks](BENCHMARKS.md) |

The following verification notes describe the earlier 0.3.6 source integration. They do not establish the version loaded by a running client.

Before considering a foreground acquisition verified, independently read the resulting artifact. The owned Notepad adapter checks the same target identity during the readiness wait. It now responds to scoped cancellation during that wait and distinguishes a Windows activation denial from a target that never appeared or lost foreground. A Windows denial still allows the operator to focus the owned window during the existing deadline. The adapter makes only one activation request and checks ownership before sending input.

Maintenance validation covered the Windows PowerShell VisionLoop and Shared Control self-tests, tray drag marker assertions, Godot source parsing, Studio UI smoke and AMX Mod X 1.10.0.5488 compilation on C. The interactive queued Notepad run returned process_failed and left both owned destinations unpublished. Its previously measured foreground grant restriction remains open. No live local-lobby performance result or full gameplay policy qualification is claimed.

The later fixture diagnostic observed VerificationFailed after the Notepad worker finished. The composition verifier expected a transcoded Unicode string while the editor generated the intended code points. The runtime now uses ASCII source escapes for the expected text and tests the code points independently. A live queued Notepad run independently reopened the source and both derived files in 3,096 ms. The MCP composition fixture also verified a Notepad copy and a WinForms background chain. These are individual functional runs. Windows foreground ownership remains conditional.

## Phase D controlled fixture admission

The optional admitted fixture slot appears in `learning registry` under
`fixture_admission` and in Studio Skill Flow. Admission and revocation use
the dedicated interactive console commands. Reuse is separately confirmed.
The MCP transport and queue do not expose an acquisition or approval action.
The native Windows acceptance script is `tasks/Test-SkillAdmission.py`
with `--studio` for the live Skill Flow check. It uses an isolated runtime
root, a synthetic operator console and the actual release executable.
Install `pywinpty` and `psutil` in a test environment to run the script.
These packages are test-only. See [the runtime contract](UNIVERSAL-SKILL-RUNTIME.md#phase-d-controlled-admission).

## Phase E skill experience inspection

Use `learning memory` to inspect compatible experience for the admitted
saved-text fixture. Skill Flow and `learning registry` expose the same
bounded aggregate. The read-only MCP registry surface has no execution
or experience-write operation. An interrupted admitted reuse can be
classified by `learning memory recover` from an operator console. Existing
route, game and engineering memory readers keep their original contracts.
Run `tasks/Test-SkillAdmission.py --studio --alternate-temp <local-NTFS-directory>`
to qualify review, independent reuse, distinct fixture storage environments,
read-only inspection, interruption recovery and revocation in private test
roots. See the [Phase E contract](UNIVERSAL-SKILL-RUNTIME.md#phase-e-skill-experience).

## Phase F package lifecycle

Use [the Skill SDK guide](SKILL-SDK.md) and its [versioned schema](skill-sdk.schema.json)
for local authoring. Rust validates the manifest and links the resolved
dependency graph to the existing controlled admission and experience
contracts. Skill Flow consumes the read-only SDK package section of
`learning registry`. Studio, queue and MCP retain their existing authority
boundaries. The Windows fixture acceptance in `tasks/Test-SkillSdk.py`
uses an isolated registry and explicitly simulated operator decisions.

## 0.8.4 Observation Foundation

Use the read-only world observation CLI against a disposable owned WinForms
fixture. See [World State](WORLD-STATE.md) for the typed schema, ownership,
freshness, qualification and scope boundaries.

## 0.8.4 World State Engine qualification

Use the [acceptance guide](WORLD-STATE-QUALIFICATION.md) for the source-only
Windows qualification. Both measurement arms use the regular exact queue
approval and terminal verification path in disposable roots.
