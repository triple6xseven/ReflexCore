# ReflexCore technical audit

## Current triage

The [register](FINDINGS.json) tracks evidence by finding ID. Check `repair_status` before treating an entry as current. Severity and line numbers refer to the original inspection. A confirmed defect, a compatibility limit and an untested scenario call for different work.

| Priority | What still matters | Evidence to require |
|---|---|---|
| Make skills reusable | Bind an experience to the exact executed flow (028). Bound UI traversal and the bytes accepted by all entry points (029, 031). | A changed manifest or incomplete observation cannot establish success or a unique target. |
| Keep recovery trustworthy | Worktree trust, checkpoint freshness and measurement timestamps (011, 012, 034). | Verify the actual evidence and preserve unavailable or pending results. |
| Keep resource claims narrow | Independent evaluation and intermittent checks (030, 035, 040, 043). Asset provenance has its own review (013). | Require a reproducible receipt for the exact build, model or asset. |
| Optional game sandbox | Navigation and learning limits (004, 005, 007, 008, 014, 038), clean-machine setup (036), menu key compatibility (037), spectator automation (045) and list visibility (046). | [Direct join](../CS16-QUICK-START.md#join-directly-when-favorites-does-not-list-the-match) is sufficient for ordinary local practice. Verify optional workflows separately. |

### Resolved in the current scope

- **Interrupted compositions (024).** [Queue & History](../QUEUE.md#review-an-interrupted-composition) separates a saved completion receipt from a file check at restart. The terminal state remains interrupted. The tray can also inspect a prepared copy when the completion receipt is missing. Missing evidence grants no replay.

- **Shared Control (033).** The [private practice gate](../STUDIO.md#shared-control-in-private-practice) binds foreground work to one selected player and window. [Two owned windows](../../tasks/Test-PracticeTarget.ps1) exercised the decision before and after the authority check. The fixture used no real input or game session.

- **Local models (006, 027, 032).** [Console recovery](../NEURAL-MANAGED-EXECUTION.md#interrupted-model-loads) can settle a witnessed response after the caller exits. A two-root Windows fixture confirmed shared ownership and independent Stop. The legacy [text test](../MODEL-CONSOLE-062.md#benchmark--telemetry) now shares admission. Loss of an unconfirmed response still blocks reuse.

- **Windows distribution (003).** The [Preview 6 Setup check](../WINDOWS-DOWNLOADS.md#windows-preview-6) verified the capture executable inside the extracted installer. The original observation concerned Preview 3.
- **Queue approvals and receipts (020, 022, 023, 025).** Windows fixtures covered a changed MCP proposal, a paused approval writer, a different report with unchanged totals and a delayed task completed after 104 newer results. [Review a request](../QUEUE.md#review-a-request) explains how Studio binds the review, worker and result. These checks do not authorize replay after interruption.
- **Learning status (010).** Studio reads the live packet separately. The [history reader](../../ui/LocalPlayTools.cs) has a 12-second deadline for an unchanged session and skips overlapping reads. This is a source comparison. No CPU saving is inferred.
- **Session freshness (017).** An isolated test of [the installed Studio session reader](../../ui/Cs16LobbySession.cs) at `f880163` used an inert process and a disposable packet. At seven seconds the UI withdrew readiness. A fresh packet restored it. Stop remained available and a late running packet could not override Stop.
- **Local practice (039).** The operator confirmed startup and direct admission. [Lifecycle evidence](../EVIDENCE-OVERVIEW.md#private-cs-16-server-lifecycle) covers the isolated profile. No game launch was needed for this review.

## Original review scope

The initial review at `80d2ab7` found eight high-severity items and nine medium-severity items in the reviewed paths. No critical defect was confirmed in that scope. The findings below describe that historical source.

[Defect register](FINDINGS.json) · [Historical file-by-file coverage register](SOURCE-INVENTORY.tsv) · [Intelligence Bridge benchmarks](../INTELLIGENCE-BRIDGE-BENCHMARKS.md)

The [architecture and logic follow-up](ARCHITECTURE-FOLLOWUP.md) traces the next qualified main across component boundaries and records additional findings separately.

The follow-up repair closes RC-AUD-001 and RC-AUD-002. Windows fixtures exercised same-metadata replacement, an occupied destination arriving after intent, and Stop accepted after the real handoff and rename workers exited. The same fixtures independently checked the report and the file on disk. The findings below describe the frozen audit baseline.

## Stabilization pass coverage

The inventory accounts for all 549 tracked paths at `5ef7b84d181e6e75500cec9b6d041dc888a49c68`: 83 media/font assets, 51 third-party notices, 7 reviewed first-party files, 97 partially reviewed, and 311 inventoried without content review. Unchanged paths carry forward their historical classifications. Changed paths without a current review are marked as inventoried only. The earlier `ff0af3ee` inventory covered 543 paths, with 9 reviewed, 96 partial and 304 inventoried-only first-party files.

The stabilization passes traced Handoff publication, Studio-to-tray identity, exact MCP task lookup, and the next Handoff approval boundary. They also examined [Bridge allowance attribution and observational recovery](../INTELLIGENCE-BRIDGE-BENCHMARKS.md) and [intermittent Focused fixture timing](../COGNITIVE-ROUTER.md#windows-ci-transport-reliability). RC-AUD-021 now has a real MCP regression with 101 inert entries. RC-AUD-034 and 035 remain open. No full product, game, or comparative productivity qualification follows from this coverage.

## Frozen baseline and coverage

- Source: `80d2ab77297877d77334451a4af8baccea9b7eff`, with [Windows runtime CI attempt 1](https://github.com/triple6xseven/ReflexCore/actions/runs/47009894259) successful. Published [Windows Preview 3](https://github.com/triple6xseven/ReflexCore/releases/tag/v0.7.1-alpha.2-windows.3) uses `10af12f54b92e3c16b8d03e474ff8bc2c2933f36`. [Bridge 0.4.2](https://github.com/triple6xseven/ReflexCore/releases/tag/reflexcore-plugin-v0.4.2) uses `a3093ce8fbced5f1921ca9c4e33feb51a4fa2a5c`.
- Local Studio pointer: `98766de61a09712bc5a6bf562713c2d2556fd3cb`. Installed Pawn sources for the actor, navigation, learning and lobby matched Git at that revision and audited main. The on-disk AMXX module matched its prepared manifest. This inspection saw no running HLDS to attest the loaded module. The local Vision helper had already been restored in the preceding work and does not attest package contents.
- [Adapt PR #60](https://github.com/triple6xseven/ReflexCore/pull/60) stays draft at `3daa6c1c6397d8cadff4996d6310bd0524b1159e`. [PR #64](https://github.com/triple6xseven/ReflexCore/pull/64) stays separate at `d868ad147a0b64421809d4e6d477beeb0eaa6a28`. Neither head is part of the production audit baseline. The braking-versus-route-choice experiment remains suspended; the prior four-arrival gate failed.
- The inventory accounts for all 534 tracked paths at the audited revision. It separates 83 media/font assets and 51 third-party notices. Of 400 first-party files, 8 were reviewed for their assigned scope, 106 partially reviewed and 286 inventoried without content review. A passing automated check does not change a file's review status. High-risk entry points took precedence over exhaustive UI, research and simulation coverage.

| Area | Evidence reviewed and actual role | Remaining scope |
|---|---|---|
| Rust runtime and contracts | Partial. `main`, Flow/Agent, editor session and disk verifier, registry/admission/SDK and SQLite experience, World State, cognitive route and managed neural operations. The exact files are in the inventory. | Remaining Windows FFI, all error interleavings, optional model and older motion adapters, exhaustive persistence review. |
| CS 1.6 gameplay | Actor, navigation and learning include files reviewed; event wiring, launcher, Studio, stored route identity and selected fixtures partially reviewed. AMXX owns the live motor. The lab practice adapter and offline Python route builder are separate from it. | Ordinary matched play, exact installed loaded hash, native controls and Sandboxie acceptance, the full lab/practice suite, engine and third-party internals. |
| Studio, launcher and capture | Partial. Queue launch and supervision through PowerShell and C#, local Play, window capture, detector protocol and polling. | Other Studio screens, DPI and multi-monitor behavior, live provider failures and complete process-tree resource measurements. |
| Companion | Partial. Godot pose hit-testing, transparent margin, menu, and Win32 click routing. | Actual delivery of clicks to a separate lower window or taskbar, click-through middle drag, all asset variants and GUI resource use. |
| Intelligence Bridge | Partial. Enrollment, branch and private worktree identity, task validation, attached evidence, continuation save/check/discover and MCP wrapper. | Other MCP mutation interfaces, client automatic hook trust across versions, comprehensive Windows path/ACL review. |
| Python and JS labs | Partial. BSP route and obstruction helpers, public Citadel simulation, sandbox client contracts and synthetic tests. | Training and export scripts beyond inspected paths, full browser/network integration and scene rendering; no new game qualification. |
| Installer and releases | Partial. Package staging, setup/transaction/shortcuts, attribution records and both Windows binaries' embedded inventories. | Full clean extraction and launch of those public assets, upgrade/uninstall replay, complete third-party transitive license and asset-rights audit. |
| CI, tests and docs | Windows workflow reviewed; selected scripts, tests and architecture docs partially reviewed. | Exhaustive historical claims, all fixtures, line-by-line architecture and documentation reconciliation. |

## Correctness and privacy

| Priority | Checked behavior |
|---|---|
| RC-AUD-001, batch rename | Preflight protects the parent directories and compares the planned list. The individual move and readback do not retain the approved file object's identity. A concurrent replacement could yield a verified result for the wrong file. |
| RC-AUD-002, terminal cancellation | The queue can accept Stop after a child has exited but before terminal publication. Non-editor success can ignore that marker. Cancellation, actual disk effect and verification need separate fields in one terminal decision. |
| RC-AUD-016, Shared Control | The older HTTP client is separate from managed inference. Its .NET Framework defaults permit redirects and large buffering before the application-level size limit. Read-only reflection confirmed the defaults. No screenshot was taken or transmitted for this audit. |
| RC-AUD-015, owned game cleanup | A legacy client probe matches multiple processes by executable and creation window. It needs the identity of the process it actually owns before requesting close or forced termination. |
| RC-AUD-006, inference recovery | The Model Console supports recovery after a confirmed terminal response. Keep a request with an unknown ending blocked. Console recovery never refunds a campaign debit. |
| RC-AUD-003, Windows Preview 3 payload | The central directory of the Preview 3 Portable ZIP and the embedded ZIP inside published Setup each contained 745 entries. Both omitted the helper invoked by WPF native capture. The directory checks used validated HTTP byte ranges. They did not rehash the full packages or execute the installer. Both contained the runtime, Studio, Godot, four VRMs and font notices. The reviewed Portable directory contains no HLDS or CS executable. |

The verified composition path already demonstrates safer primitives. It uses pinned directories and no-follow Windows opens, compares file identity, and independently reads the terminal bytes. The SDK's declarative bindings still require a separately qualified and approved runtime instance. Route reliability and compatible experience are SQLite-backed but separate from authority. Do not promote historical receipts to permission or a current success indicator.

Bridge recovery checks normalized worktree, repository and branch and rejects reparse paths on the inspected entry path. The guarded MCP path uses a script from the enrolled checkout, so enrollment is also a source-trust decision. Freshness validation compares bytes and worktree-bound fingerprints. Discover additionally refuses missing evidence or a pending operation. Align Check's evidence status with that distinction. No change was made to the registration or enrolled branches. Git-visible names were inventoried and existing private-data exclusions were checked. This is not a full Git history content scan or an ACL audit.

The installer uses a signature check for the .NET redistributable. The reviewed staging path does not bind all supplied renderer/VRM inputs to known hashes and redistributable terms. The attribution reviewed establishes Lumen provenance; additional variant rights remain unverified. No infringement was established. AMXX/YaPB and proprietary game files stay separate dependencies; the existing fallback pins its YaPB package and DLL. Review exact binary and asset provenance before the next release.

## Gameplay and the operator reports

- **A — Initial site.** Life reset clears the site and failure counters. Selection starts from geometric distance, with ties favoring A. Hold, manual Follow and Precision live at different scopes and are not all cleared at life reset. This makes similar starts repeatable. It does not measure frequency or prove every path is the same.
- **B — Route choice.** The reverse search ranks candidate attachments primarily by distance. Two first nodes more than 30 units apart can still converge on one tunnel. The existing learner logs these choices. It does not load a qualified neural route policy on main.
- **C/D — Cover and camera.** Reachable cover is ranked by nearness and occlusion from the supplied point. After a successful plant, that point is the bomb, and the camera is fixed toward it. The selected cover can therefore occlude what the camera is asked to watch and fail to cover an approach lane. Contact acquisition requires visible targets inside the camera cone. Stabilized idle can keep an unhelpful heading unless movement, a goal, contact or a damage-triggered scan changes intent. Source confirms the interaction; ordinary match frequency remains unmeasured.
- **E — Direction.** Edges are built in each direction independently. Main checks `g_nav_links[best][n]` in the backward search, although the recorded path executes `n → best`. Draft Adapt uses `g_nav_links[n][best]`. Qualifying that isolated fix does not require adopting the experimental obstruction controller.
- **Lifecycle and control.** The motor, perception and tactical selection have distinct cadences. Own contact outranks fixed objective look. Follow uses an eligible leader, distance hysteresis and a bounded trail, while manual Follow can defer site work. Hold/Regroup and explicit goal changes can reset the active route. The documented LAN browser workflow is the legacy opt-in path and differs from Studio's intentional loopback bind. The normal Studio connection workflow needs its own acceptance.

Leave the currently acceptable shooting behavior unchanged while verifying positioning. The minimum short panel uses ordinary owned starts at both sites and moving opponents with controlled opening paths. Record initial site, retained route and distinct prefixes, legitimate blocking edges, lead/lag by camera owner, cover visibility to the objective and approach lane, confirmed plant/defuse, and disturbances. Record the frozen success thresholds before a separately authorized run. Track route completion, objective, recovery, ordinary play and full product acceptance as distinct verdicts.

## Architecture and integration

| Execution surface | Verified source boundary |
|---|---|
| Ordinary Studio task | Studio/MCP queue and PowerShell worker route selected jobs into Rust or the legacy C# file tools. Rust editor paths use owned targets, cancellation and terminal readback. The queue's shared UI does not make all workers use the same verification or cancellation implementation. |
| Skill SDK and memory | Native CLI exposes registry, package inspection, review, separately authorized reuse and experience. Admission and compatibility logic are executable; history is not reusable execution authority. |
| World State and Reflex routing | Native observation, reconciliation, planner and router support owned read-only fixtures and typed diagnostics. The planner proposal does not authorize an ordinary operator task. |
| Focused and Deep | The merged Focused CLI is an opt-in bounded local provider path for constrained supported intent. Merged main lacks the draft Cognitive Router Deep decomposition path. Legacy Shared Control labels a distinct screenshot/model configuration Deep. |
| Native Neural Engine | Owned CPU inspection, managed local provider reservations and frozen evaluation are exposed. These do not connect a generally qualified learned policy to everyday Studio tasks or CS 1.6. Legacy inference clients do not all participate in the common reservation path. |
| Adapt and GoldSrc experience | Current main uses the deterministic AMXX teammate. Adapt's staged obstruction tests inject a controlled route and motor variant, so their witnesses apply only to that scenario. The draft is pending. |

Some navigational docs still identify Preview 2, Bridge 0.3.7 or earlier architecture stages in their current sections. The exact release tag, registry, route command and installed provenance are stronger capability evidence than old summaries. Refresh these summaries when the corresponding repairs are qualified. No second queue or runtime is needed to address the observed inconsistencies.

## Test and resource boundaries

- Windows CI builds and runs locked Rust tests, repository checks, a Vision self-test and a synthetic queue suite. The default queue run lacks real foreground input, and the CI Vision check does not launch capture from Setup/Portable. Preserve independent disk and cancellation tests already present. Add targeted missing cases from the defect register.
- A route fixture places the actor and sets the site. This can test local movement and controlled outcomes. A direct menu callback, a passive opponent or a stub server cannot verify keyboard ownership, ordinary tactical choice, operator connection or full-product behavior. For Companion, internal hit-test and visibility assertions do not show whether Windows delivers a click to the window underneath.
- Local spot checks passed: two Python BSP recovery tests, two Citadel test files in their game directory, and the mocked Rust bridge JavaScript test. The browser simulation expects its own directory as cwd; an initial root invocation failed loading its fixture before the corrected run passed. These checks do not qualify live Windows/GoldSrc behavior.
- Historical exact measurements remain scoped. Five queue vs direct CLI trials reported p50 1,708.4 vs 1,275.5 ms, and sampled concurrent private memory maxima 139.6 vs 79.7 MiB, excluding terminal delivery. Earlier 15 FPS two-client capture without detection delivered 14.29 FPS with 93 frames over 6.5 s; p50 frame age was 32.56 ms and p95 was 45.30 ms. Its CPU accounting excludes the game/helper/worker. Neither result measures the current product topology. See [runtime benchmarks](../BENCHMARKS.md) and [ReflexVision measurements](../REFLEXVISION.md).
- Source-confirmed work includes Studio's two-second Learning subprocess poll, WPF frame copy and detector scaling under a shared capture lock, per-motor visibility rechecks, and the bounded dense graph search. Their individual wall/CPU costs on the reference host are unmeasured. Count idle process starts and retained memory first. Then measure capture-copy lock hold, model startup and residence, graph expansions and native hull/visibility checks separately. Preserve the current memory floors; a readback during the audit reported 1,146 MiB of available RAM. No new game campaign, model session or irreversible benchmark operation was run.

## Repair order

The [current triage](#current-triage) supersedes the original repair sequence.

For ordinary commits, review affected callers, verify success and the meaningful negative case, independently check effects and record what remains untested. Use a broader review for shared lifecycle or protocol changes. Future Tip-Top sessions should recover the open findings and current authorization before dispatch.
