# Integration branch audit

## Current branch triage

The reviews below are dated evidence, not a live merge queue. Fetch the intended
remote and record the current main SHA and candidate head before comparing.

- **Already included:** the exact head is an ancestor of current main. Do not merge it again.
- **Previously ported:** check patch equivalents and the affected paths on main.
  An identical historical tree establishes a historical match, not current
  behavior or a reason to restore that snapshot.
- **Needs qualification:** check the live PR target, draft status, conflicts,
  exact-head runtime result, and the protected-main rules. Re-read both heads
  immediately before any merge when another contributor is working.
- Keep active, draft, archived and blocked refs intact. Publish a small reviewable
  port when only part of an old branch is still useful.

### Check the current branches

Fetch the branches once. Review each independent tip with its dependencies.
With no arguments, the comparison reads the local tracking refs for `origin`.
Use `-Remote origin` explicitly with older checkouts, including Build 34.
Pass `-Branches` to compare a named subset. Archived names need no local branch.
Use the [local comparison](../tools/Compare-IntegrationBranches.ps1) for
ancestry and the [GitHub summary](../tools/github-attention.mjs) for PR status.

```powershell
git fetch --no-prune origin
./tools/Compare-IntegrationBranches.ps1 -Remote origin -Stacks
node tools/github-attention.mjs --next
```

- **Stacks** groups equal tips under `aliases`. A parent in two stacks appears
  under both in `contains`. Check shared changes once, then review each tip.
  Omit `-Stacks` for every outstanding name and exact revision. Both views
  support `-Json`, default to the remote's `main` and exclude symbolic refs.
  Use `-Base` for a different revision. All comparison modes require a non-shallow
  checkout: a missing ancestor can otherwise look like an outstanding branch.
  The reader refuses shallow history without fetching or changing refs.
- **Next** checks six recent open PRs and returns up to three suggestions.
  Use `--pr NUMBER --json` for one head. A passing run alone cannot authorize
  a merge. The [read-only skill](../.agents/skills/reflexcore-github-attention/SKILL.md)
  explains incomplete samples and optional local history.

For a closer look, pass up to 32 names with `-Branches` and use the recorded base SHA with `-Base`. The `included` field reports ancestry. A zero `patch_differences` count can still hide merge commits. The `outside_patch_comparison` count shows how many commits ahead of the base were absent from `git cherry`. The PowerShell comparison works locally and leaves refs unchanged. The GitHub summary reads the API.

## Overlay and local teammate history

The five overlay files in [819ac84](https://github.com/triple6xseven/ReflexCore/commit/819ac84c342d24b4c1b4e0ec408b3480126b9fa4) match the existing port [190ef85](https://github.com/triple6xseven/ReflexCore/commit/190ef858d93cfaa308b823f315e94391488cacca) when ignoring carriage returns at line endings. To reproduce this comparison, run the following from the repository root.

```sh
git diff --exit-code --ignore-cr-at-eol 819ac84 190ef85 -- companion3d/check_overlay.gd companion3d/companion.gd tools/ReflexCore-Companion.cs tools/ReflexCore-CompanionHost.cs tools/Start-ReflexCore-TrayHidden.vbs
```

[Companion controls](REFLEXCOMPANION.md#overlay-controls-and-windows-sign-in) cover the old README instructions. The current drag owner includes [#64](https://github.com/triple6xseven/ReflexCore/pull/64). The integration keeps those newer controls and the existing runtime tree.

The parent `d4b46ef` remains a separate lab reference. Only the earlier reviewed ports at `6bf3c3f` and `d817709` reached the lobby. Connecting Git history leaves the lab's dual-actor logic, manual learning, scoring and weapon experiments inactive. Look up either original branch name or its short revision with `reflex-observer find auto bridge` to distinguish the two decisions.

## December 20 follow-up on previously integrated branches

The starting point was [a870bbf](https://github.com/triple6xseven/ReflexCore/commit/a870bbf1087c256c6ef4ef46db5a8e906d491ec1). Of 321 remote branches, 53 had tips outside its history. We traced 21 of those tips to earlier integrations. Each of the 21 merge commits has the starting tree `d1c441d41d83c6234f3b0f826e1d32c2a831b944`. Only this audit changes in the combined diff. The other 32 tips remain separate.

### Reproduced integrations

For each row, merging the original tip into the first parent of the landed commit reproduced the entire landed tree. Recheck with `git merge-tree --write-tree <landed>^1 <tip>` and compare the tree with `git rev-parse <landed>^{tree}`.

| Change | Original tip | Landed commit |
| --- | --- | --- |
| [Studio page styles](https://github.com/triple6xseven/ReflexCore/pull/68) | `e782211` | `1028aed` |
| [Studio fields and scrolling](https://github.com/triple6xseven/ReflexCore/pull/69) | `fe6e2a6` | `ff0af3e` |
| [Index status](https://github.com/triple6xseven/ReflexCore/pull/139) | `7876220` | `08a0ef4` |
| [Preview 5 instructions](https://github.com/triple6xseven/ReflexCore/pull/140) | `51c3ee6` | `6adb8b5` |
| [Project Genesis](https://github.com/triple6xseven/ReflexCore/pull/141) | `a52cebb` | `f46864b` |
| [Folder search](https://github.com/triple6xseven/ReflexCore/pull/142) | `bb7fd6b` | `97bf89f` |
| [Interrupted work](https://github.com/triple6xseven/ReflexCore/pull/143) | `fd4a23a` | `d6a7276` |
| [Fast resume](https://github.com/triple6xseven/ReflexCore/pull/144) | `f6a8f81` | `ded5494` |
| [Air support timing](https://github.com/triple6xseven/ReflexCore/pull/247) | `67555c2` | `c58e56b` |
| [Beta 1 download](https://github.com/triple6xseven/ReflexCore/pull/248) | `e6a4e79` | `ba3d660` |

### Equivalent patches and reviewed ports

For the first six rows, stable patch IDs match and each final file version is present in protected history. For the other five rows, the review covered the differing files and retained the later implementation.

| Original tip | Evidence and resolution |
| --- | --- |
| `df9b944` | Map alias in `b9c2ee9`. All affected files still match. |
| `62885a8` | Studio logs and selection in `ddff509` and `4002e6d`. |
| `8b0e5a2` | Integration check UI in `feadd1b`. |
| `feca987` | Integration status in `c5fcdf8`. |
| `b1760fb` | Owner installation transaction in `d165e72` and `b49bd7a`. |
| `55c48b0` | Repository decisions and recall in `b76b08c` and `fd8126f`. |
| `756871d` | The [architecture proposal](architecture/REFLEXCORE-1.0.md) matches `c8ff1d4`. Keep current navigation and contributor instructions. |
| `0178173` | `f55f0f2` integrated read-only discovery, including the encoding fix. Keep the current CLI and independent effect checks. |
| `104ca34` | Four shell patches match earlier integrations. All nine acknowledgement files match [#75](https://github.com/triple6xseven/ReflexCore/pull/75). |
| `36cfc7a` | The map generator, plugin and runner match `44cce7d`. Keep the later dispatch, fresh spawn checks and cancellation handling. |
| `c9bfff0` | Local join patches match `e5ebd58` and `8bc7297`. The original restart trial matched the replacement process to the joined player's UDP port. The F8 trial lacked focus and sent no key. |

An empty final diff alone cannot establish that the commits inside an archive were reviewed. The multi-parent archive, active work, draft PRs and experiments with unresolved ownership or behavior stay separate. No reference was deleted.

## December 21 review of the two Dot branches

The [v225 review](https://github.com/triple6xseven/ReflexCore/tree/7e8e96e3c208d352b5163542e21de5f48a3c1ed6/review/v225) remains available at its original revision. The following comparisons use the existing production entry points from [#268](https://github.com/triple6xseven/ReflexCore/pull/268) and the shared Windows file checks at `ad64754`.

| Candidate | Integrated decision and check |
| --- | --- |
| `43528bc` | `f8ac006` and `0871c9d` route Flow and Goal reporting through the shared fault owner. A failed write blocks success and preserves all seven typed failures. |
| `7f93759` | `5fafec6` distinguishes a verified live save after Stop from uncertain recovery. The native late Stop and owner loss cases passed. |
| `71cbd35` | `33b17bf` owns read admission for both search transports. The Windows session fixture left absent and empty stores unchanged. A reader under output pressure saw 45 items in generation 1 while the next query saw 46 in generation 2. |
| `37a253f` | `973b8de` keeps the output writer in Batch. Shared file identity and link checks now live in `local_files`. All 14 standalone FIDX tests and 33 selected runtime tests passed without an installed index. |

The historical patch files and the narrower standalone wrapper stay at the review revision. Replay the integrated cases through [the search fixture](../tasks/Test-FileIntelligence-SearchSession.py), [the runtime tests](../src/browser_media/queue/tests.rs) and [the independent FIDX manifest](../experiments/file-intelligence-native/Cargo.toml). The WAL test covers a cooperating writer, with no power-loss claim.

## December 20 integration review

The protected baseline [b61e7d3](https://github.com/triple6xseven/ReflexCore/commit/b61e7d3273ed151e8b1f0dd7c70bccbb7b46bf6c) includes the [three runtime and tooling fixes](https://github.com/triple6xseven/ReflexCore/pull/263) and [shared Oracle and ReflexVision preview](https://github.com/triple6xseven/ReflexCore/pull/264). The preview shares frame delivery, expiry and recovery. Each selected window retains its own capture lifetime. Read-only inspection grants no control over that window.

| Original work | Integration evidence |
| --- | --- |
| [Queue integrity](https://github.com/triple6xseven/ReflexCore/pull/1) | The first commit `8d8f227` was already reachable. The entire benchmark in `a9f2beb` matches `81050a7` and the baseline. Joining the histories leaves the tree unchanged. |
| [Caption contours](https://github.com/triple6xseven/ReflexCore/pull/22) | Stable patch IDs match `f086638` to `be541c5` and `3e0c876` to `f6990d8`. The current shell resolves the only conflict. The tree is identical before and after the merge. |
| [Studio rollout](https://github.com/triple6xseven/ReflexCore/pull/9) | The [original observations](STUDIO-LIVING.md#preset-suspension-observations) and three dated decisions are now discoverable. Each knowledge route identifies its record. |
| [Resource admission study](ADAPTIVE-RESOURCE-POLICY-PREP.md) | The proposal from `c3a3928` records why the local preflight stopped. It introduces no model loading or execution path. |

### Work kept separate

- The GPU compositor in #21 conflicts with the motion clock, shell and caption ownership. Compare foreground behavior, fallback and resource use before replacing current rendering.
- The lobby controls in #80 and #81 overlap newer actor and service lifetimes. Reconcile command ownership and stop behavior before any port. Keep draft server experiments separate.
- The Deep and neural experiments need independent admission and outcome evidence. [The audit register](audit/FINDINGS.json) tracks unresolved provider termination and evaluation.
- The subject matching prototype at `7c11509` keeps a model resident across queries. Review cancellation, expiry, resident memory and interaction with the existing compute budget before enabling reuse.

The remaining sections record earlier snapshots. Their branch names, counts and release instructions belong to the baselines shown there.

## Phase C branch audit

Snapshot against the Phase C baseline `2b92bff`. Counts are unique non-equivalent patches / patch equivalents (git cherry), then commits ahead / behind. Local and tracking refs with identical heads share a row. Retained refs remain available for rollback.

- `docs/reflexcore-1.0-blueprint`, `origin/docs/reflexcore-1.0-blueprint` — `756871d`, base `2b3fefd`, 2/0, 2/136. Publish the English ReflexCore 1.0 blueprint. Port the English blueprint only. Retain its historical guidance as an architectural target. Evidence: `docs/architecture/REFLEXCORE-1.0.md`.
- `feat/background-execution`, `origin/feat/background-execution` — `5a31f87`, base `5a31f87`, 0/0, 0/47. Explain background execution beside the Agent toggle. Included by ancestry in the Phase C base.
- `feat/codex-intelligence-bridge`, `origin/feat/codex-intelligence-bridge` — `448d55e`, base `54e9b80`, 24/0, 24/3. Index versioned engineering knowledge and reconcile unseen remote revisions. Merge the developer observer and MCP controls. Preserve separate runtime ownership. Evidence: `docs/CODEX-INTEGRATION.md`, `docs/MCP.md`.
- `feat/companion3d`, `origin/feat/companion3d` — `3ec8e09`, base `3ec8e09`, 0/0, 0/90. Extend ReflexCore emergency stop and add offline vision scoring. Included by ancestry in the Phase C base.
- `feat/core-task-lifecycle`, `origin/feat/core-task-lifecycle` — `c0c939f`, base `1dce7fa`, 1/0, 1/102. Separate Goal planning and honor scoped Flow cancellation. Retain alternative core lifecycle work. Current guarded Goal and scoped Flow implementations already supply the production route. Evidence: `docs/COGNITIVE-RUNTIME.md`, `docs/QUEUE.md`.
- `feat/cs16-adversarial-round`, `origin/feat/cs16-adversarial-round` — `04119c1`, base `04119c1`, 0/0, 0/40. Show the read-only skill library in Studio. Included by ancestry in the Phase C base.
- `feat/cs16-experiment-coach`, `origin/feat/cs16-experiment-coach` — `b19e4a8`, base `b19e4a8`, 0/0, 0/88. Connect local model advice to verified CS 1.6 evidence. Included by ancestry in the Phase C base.
- `feat/cs16-offline-combat-fixture`, `origin/feat/cs16-offline-combat-fixture` — `20de19b`, base `20de19b`, 0/0, 0/31. Verify offline AK-47 discharge stages and expose paired evidence. Included by ancestry in the Phase C base.
- `feat/cs16-practice-respawn`, `origin/experiment/cs16-practice` — `36cfc7a`, base `c81dbb6`, 2/0, 2/156. Preserve verified offline CS16 spawn and cancellation experiment. Retain isolated game spawn and cancellation fixture. Evidence: `docs/CS16-BENCHMARK.md`.
- `feat/handoff-checklist-from-text`, `origin/feat/handoff-checklist-from-text` — `babdae7`, base `babdae7`, 0/0, 0/53. Draft handoff checklists from explicit requests. Included by ancestry in the Phase C base.
- `feat/local-teammate-lobby`, `origin/feat/local-teammate-lobby` — `d4b46ef`, base `d65cff8`, 15/1, 16/26. Preserve repeated route samples and suspend idle sampling. Retain later game policy and companion experiments on the lobby branch. They change a different adapter and need their own acceptance. Evidence: `docs/CS16-LOCAL-TEAM.md`.
- `feat/mcp-verified-workflows`, `origin/feat/mcp-verified-workflows` — `9bdab3b`, base `9bdab3b`, 0/0, 0/32. Expose verified release workflows and offline lab evidence through MCP. Included by ancestry in the Phase C base.
- `feat/native-execution-sessions`, `origin/feat/native-execution-sessions` — `efa3436`, base `efa3436`, 0/0, 0/17. Integrate session diagnostics, fault probes and measured Windows comparison. Included by ancestry in the Phase C base.
- `feat/reflexcore-mcp`, `origin/feat/reflexcore-mcp` — `5cc1607`, base `5cc1607`, 0/0, 0/33. Keep Agent demo shortcuts above the queue. Included by ancestry in the Phase C base.
- `feat/reflexvision` — `44cce7d`, base `44cce7d`, 0/0, 0/154. Add ReflexVision preview and verified offline CS16 planting. Included by ancestry in the Phase C base.
- `feat/reflexvision-scene-observer`, `origin/feat/reflexvision-scene-observer` — `9be16cc`, base `9be16cc`, 0/0, 0/30. Honor the combat spawn view and evaluate replay scenes from pixels. Included by ancestry in the Phase C base.
- `feat/repository-intelligence`, `origin/feat/repository-intelligence` — `55c48b0`, base `54e9b80`, 23/0, 23/3. Keep historical worktree records from superseding local decisions. Retain sibling history. Scoped SQLite implementation and the cross-worktree supersession regression are present in the bridge. Compare the engineering_memory.rs blobs and identical Test-EngineeringMemory.ps1. Evidence: `docs/CODEX-INTEGRATION.md`, `docs/MCP.md`.
- `feat/runtime08-performance`, `origin/feat/runtime08-performance` — `53bb69b`, base `53bb69b`, 0/0, 0/20. Wake the UIA supervisor on worker exit. Included by ancestry in the Phase C base.
- `feat/studio-folder-actions`, `origin/feat/studio-folder-actions` — `62c5ba9`, base `62c5ba9`, 0/0, 0/51. Journal extension renames before changing files. Included by ancestry in the Phase C base.
- `feat/studio-queue` — `242d5c0`, base `c81dbb6`, 1/0, 1/156. Preserve isolated CS 1.6 practice experiment and handoff. Retain earlier Studio queue and practice experiment. Use the Phase C queue for composition.
- `feat/universal-skill-runtime`, `origin/feat/universal-skill-runtime` — `ba26cee`, base `2b92bff`, 1/0, 1/0. Close Phase C and discover read-only skill candidates from an owned fixture. Use parent 2b92bff through Phase C. Keep the read-only discovery experiment on its branch. Windows run 46133735835 failed the invalid-descriptor step. Evidence: `docs/BENCHMARKS.md`, `docs/ROADMAP.md`.
- `feat/verified-folder-workflows`, `origin/feat/verified-folder-workflows` — `ead30e8`, base `ead30e8`, 0/0, 0/50. Chain verified folder checks with supervised extension renames. Included by ancestry in the Phase C base.
- `feat/verify-a-handoff-folder`, `origin/feat/verify-a-handoff-folder` — `1a0c4b6`, base `1a0c4b6`, 0/0, 0/54. Verify handoff folders through CLI and Studio. Included by ancestry in the Phase C base.
- `fix/cs16-route-recovery`, `origin/fix/cs16-route-recovery` — `96a4a3b`, base `96a4a3b`, 0/0, 0/89. Verify fresh CS 1.6 spawns and recover automatic plant routes. Included by ancestry in the Phase C base.
- `fix/overlay-input-startup` — `819ac84`, base `d65cff8`, 16/1, 17/26. Restore overlay context clicks and hide the sign-in launcher. Retain the installed desktop runtime and its overlay startup fixes. Deployment is independent of integration. Evidence: `docs/CS16-LOCAL-TEAM.md`.
- `fix/p0-task-integrity`, `origin/fix/p0-task-integrity` — `a9f2beb`, base `8d8f227`, 1/0, 1/89. Reference the queue serializer in the submission benchmark. The System.Web.Extensions benchmark reference is already present in tasks/Measure-Queue.ps1. Retain the sibling commit. P0 integrity is included via integration/p0-studio ancestry and subsequent queue qualification.
- `fix/reflexvision-capture`, `origin/fix/reflexvision-capture` — `4f0c062`, base `4f0c062`, 0/0, 0/87. Fix ReflexVision capture transitions and bound offline evaluation. Included by ancestry in the Phase C base.
- `fix/studio-support-diagnostics`, `origin/fix/studio-support-diagnostics` — `434d7ad`, base `434d7ad`, 0/0, 0/74. Select the queue row under the context click. Included by ancestry in the Phase C base.
- `integration/p0-studio`, `origin/integration/p0-studio` — `31e49e9`, base `31e49e9`, 0/0, 0/55. Support guarded Goal manifests and stable skill identity. Included by ancestry in the Phase C base.
- `main` — `2b3fefd`, base `2b3fefd`, 0/0, 0/136. Show the Studio task queue second in the gallery. Included by ancestry in the Phase C base.
- `origin/main` — `9ff7177`, base `9ff7177`, 0/0, 0/25. Document the local lobby F9 shortcut. Included by ancestry in the Phase C base.
- `test/p0-studio` — `81050a7`, base `81050a7`, 0/0, 0/72. Validate P0 task integrity with the current Studio branch. Included by ancestry in the Phase C base.

## Main stabilization dispositions

The inventory above is the original Phase C snapshot. Recheck only the entries with unique work before promoting the integration baseline.

- `819ac84` and `344c9bf`: port the overlay hit routing, Classic drag, non-clipping renderer surface and hidden tray launcher in `190ef85`. The five files had no intervening integration changes. Preserve the lobby branch for its gameplay policies, training and companion animation experiments.
- `c0c939f`: retain the early split planner experiment. Current Flow supervises isolated UIA actions and checks cancellation against a run-bound receipt. The earlier patch uses a shared action report and cannot replace that path.
- `36cfc7a` / `242d5c0`: retain offline practice spawn and cancellation evidence. Keep the current integration queue and runtime.
- `a9f2beb`: the current queue benchmark already references System.Web.Extensions. The P0 implementation entered via `integration/p0-studio`.
- `55c48b0`: the scoped SQLite implementation and exact supersession regression already exist in the bridge. Retain the historical branch as evidence.
- `ba26cee`: the discovery sibling remains the only Phase D candidate. The historical Windows run failed its descriptor test. A BOM-prefixed UTF-8 input reproduced a pre-validation parse failure locally. `0178173` accepts one optional UTF-8 BOM within the existing byte budget and exercises both forms. Require combined Windows CI before promoting this candidate.

## Reconciliation against cb8081e

Use the [local branch comparison](../tools/Compare-IntegrationBranches.ps1) after refreshing the relevant refs. It reports ancestry and Git patch equivalence. Squashed and selectively ported changes still require content comparison. The immutable identities below identify the evidence behind each decision.

- **Local teammate lobby, d4b46ef.** The navigation-distance cap from 703ab47 and timer teardown from 3638d28 are selectively ported in 6bf3c3f. The README shortcut note at 4488adf is an equivalent patch. The ending Companion animation and non-clipping surface are already present after 190ef85. The f8f1157 speed change was reverted on the sibling by cb44e09. Full embedded Shared Control from 3638d28 replaces the Studio page hierarchy and would compete with the current WPF host. Current Studio retains its lab launcher. Host autopilot and dual-actor control from 703ab47 and 8aebc46 require distinct actor, ownership and stop qualification. Defense scoring from f454527, learning from fead2e5, a4161c6 and d4b46ef, and the 8ab7f01 reset are retained together with their opt-in lobby state. The reload, crouch and recoil changes from 2b2b4ba, e0cb5c8 and 7330aab remain tied to that lab policy and require held-out round evidence.
- **Offline practice, 36cfc7a and 242d5c0.** The early plugin and Rust runner remain useful spawn and cancellation evidence. The current practice runner uses a fresh round generation and spawn, plus scoped mailbox cancellation. Replacing it with the early runner would remove those checks and later combat and route validation.
- **Task lifecycle, c0c939f.** Its independent planner and stop design informed the current boundary. The old Flow job used a shared action report. Main checks scoped cancellation under task_integrity and correlates each UIA response through the current Flow supervisor. The bounded foreground cancellation in 6bf3c3f applies that existing queue contract to a previously uncovered wait.
- **Repository Intelligence, 55c48b0 and f8a09c6.** Both commits match Git patch identities in main. The bridge owns the retrieval index and supersession rules.
- **Universal Skill Runtime, 0178173 and ba26cee.** The discovery Rust module and regression script are byte-identical to 0178173. The qualified integration port is f55f0f2. Binding discovery returns a pending effect and requires future independent validation before admission.
- **P0 integrity, a9f2beb.** The entire Measure-Queue.ps1 file is identical to main at cb8081e. Its serializer dependency and run correlation are maintained with the existing queue.
- **Blueprint, 756871d and 08e876c.** The English architecture proposal is byte-identical to 756871d and incorporates the earlier lifecycle design. Implementation and qualification are described in the roadmap and subsystem documents.

### Lobby closeout qualification

The actor life-reset behavior from `8ab7f01` is selectively ported in `d817709`. The current single-actor plugin resets navigation, visit history, follow trail, purchase counters and life metrics on join and owned live spawn. Map patrol memory and the route remain available. The dual-actor state, manual route recording, experimental defense attribution and recoil policies remain in `d4b46ef`.

An isolated C-drive copy of the owned GoldSrc lab compiled the current plugin and passed `tools/ReflexCore-CS16Lobby.ps1 -ProbeRound` on loopback. The fresh log confirmed both team assignments, more than 160 units of actor patrol and a `Target_Saved` terminal round. The round contained zero Reflex damage events and zero kills. This is one server-only run. Human-client menu interaction, dual-actor cancellation and the experimental learning policies were outside this run.

## Branch register at a838405

Base: `a83840591aa99be27a3d986552bb90711f4c7cb7`. Local and remote tracking refs are listed separately. The remote tracking refs reflect the fetched snapshot. See the reconciliation above for evidence behind selective integration and historical isolation. The closeout review branch is tracked by its PR.

| Branch | Ref | Revision | Disposition |
| --- | --- | --- | --- |
| `docs/reflexcore-1.0-blueprint` | local | `756871dc7f0d` | Fully integrated through equivalent content |
| `docs/reflexcore-1.0-blueprint` | origin | `756871dc7f0d` | Fully integrated through equivalent content |
| `experiment/cs16-practice` | origin | `36cfc7af0016` | Historical research |
| `feat/background-execution` | local | `5a31f87c25ad` | Fully integrated by ancestry |
| `feat/background-execution` | origin | `5a31f87c25ad` | Fully integrated by ancestry |
| `feat/codex-intelligence-bridge` | local | `448d55ebd79b` | Fully integrated by ancestry |
| `feat/codex-intelligence-bridge` | origin | `448d55ebd79b` | Fully integrated by ancestry |
| `feat/companion3d` | local | `3ec8e09f413b` | Fully integrated by ancestry |
| `feat/companion3d` | origin | `3ec8e09f413b` | Fully integrated by ancestry |
| `feat/core-task-lifecycle` | local | `c0c939ff46a6` | Superseded |
| `feat/core-task-lifecycle` | origin | `c0c939ff46a6` | Superseded |
| `feat/cs16-adversarial-round` | local | `04119c1fa17d` | Fully integrated by ancestry |
| `feat/cs16-adversarial-round` | origin | `04119c1fa17d` | Fully integrated by ancestry |
| `feat/cs16-experiment-coach` | local | `b19e4a8bb383` | Fully integrated by ancestry |
| `feat/cs16-experiment-coach` | origin | `b19e4a8bb383` | Fully integrated by ancestry |
| `feat/cs16-offline-combat-fixture` | local | `20de19b72b3e` | Fully integrated by ancestry |
| `feat/cs16-offline-combat-fixture` | origin | `20de19b72b3e` | Fully integrated by ancestry |
| `feat/cs16-practice-respawn` | local | `36cfc7af0016` | Historical research |
| `feat/handoff-checklist-from-text` | local | `babdae706c14` | Fully integrated by ancestry |
| `feat/handoff-checklist-from-text` | origin | `babdae706c14` | Fully integrated by ancestry |
| `feat/local-teammate-lobby` | local | `d4b46efee750` | Selectively integrated |
| `feat/local-teammate-lobby` | origin | `d4b46efee750` | Selectively integrated |
| `feat/mcp-verified-workflows` | local | `9bdab3b038ba` | Fully integrated by ancestry |
| `feat/mcp-verified-workflows` | origin | `9bdab3b038ba` | Fully integrated by ancestry |
| `feat/native-execution-sessions` | local | `efa34369bed0` | Fully integrated by ancestry |
| `feat/native-execution-sessions` | origin | `efa34369bed0` | Fully integrated by ancestry |
| `feat/reflexcore-mcp` | local | `5cc160734d75` | Fully integrated by ancestry |
| `feat/reflexcore-mcp` | origin | `5cc160734d75` | Fully integrated by ancestry |
| `feat/reflexvision` | local | `44cce7d6d5f7` | Fully integrated by ancestry |
| `feat/reflexvision-scene-observer` | local | `9be16ccc365f` | Fully integrated by ancestry |
| `feat/reflexvision-scene-observer` | origin | `9be16ccc365f` | Fully integrated by ancestry |
| `feat/repository-intelligence` | local | `55c48b05a5a1` | Fully integrated through equivalent patches |
| `feat/repository-intelligence` | origin | `55c48b05a5a1` | Fully integrated through equivalent patches |
| `feat/runtime08-performance` | local | `53bb69bc0e90` | Fully integrated by ancestry |
| `feat/runtime08-performance` | origin | `53bb69bc0e90` | Fully integrated by ancestry |
| `feat/studio-folder-actions` | local | `62c5ba909900` | Fully integrated by ancestry |
| `feat/studio-folder-actions` | origin | `62c5ba909900` | Fully integrated by ancestry |
| `feat/studio-queue` | local | `242d5c0827e9` | Historical research |
| `feat/universal-skill-runtime` | local | `01781737a851` | Selectively integrated |
| `feat/universal-skill-runtime` | origin | `01781737a851` | Selectively integrated |
| `feat/verified-folder-workflows` | local | `ead30e87e0c3` | Fully integrated by ancestry |
| `feat/verified-folder-workflows` | origin | `ead30e87e0c3` | Fully integrated by ancestry |
| `feat/verify-a-handoff-folder` | local | `1a0c4b618c16` | Fully integrated by ancestry |
| `feat/verify-a-handoff-folder` | origin | `1a0c4b618c16` | Fully integrated by ancestry |
| `fix/cs16-route-recovery` | local | `96a4a3bdef29` | Fully integrated by ancestry |
| `fix/cs16-route-recovery` | origin | `96a4a3bdef29` | Fully integrated by ancestry |
| `fix/overlay-input-startup` | local | `819ac84c342d` | Selectively integrated |
| `fix/p0-task-integrity` | local | `a9f2beb79c7d` | Fully integrated through equivalent patches |
| `fix/p0-task-integrity` | origin | `a9f2beb79c7d` | Fully integrated through equivalent patches |
| `fix/reflexvision-capture` | local | `4f0c0620751f` | Fully integrated by ancestry |
| `fix/reflexvision-capture` | origin | `4f0c0620751f` | Fully integrated by ancestry |
| `fix/studio-support-diagnostics` | local | `434d7ad4286b` | Fully integrated by ancestry |
| `fix/studio-support-diagnostics` | origin | `434d7ad4286b` | Fully integrated by ancestry |
| `integration/p0-studio` | local | `31e49e980852` | Fully integrated by ancestry |
| `integration/p0-studio` | origin | `31e49e980852` | Fully integrated by ancestry |
| `integration/reflexcore-08` | local | `cb8081e7cb70` | Fully integrated by ancestry |
| `integration/reflexcore-08` | origin | `cb8081e7cb70` | Fully integrated by ancestry |
| `main` | local | `a83840591aa9` | Active development |
| `main` | origin | `a83840591aa9` | Active development |
| `maintenance/protected-main-policy` | local | `42df5f4c6eb4` | Fully integrated by ancestry |
| `maintenance/protected-main-policy` | origin | `42df5f4c6eb4` | Fully integrated by ancestry |
| `maintenance/repository-unification` | local | `d781b59844ac` | Fully integrated by ancestry |
| `maintenance/repository-unification` | origin | `d781b59844ac` | Fully integrated by ancestry |
| `test/p0-studio` | local | `81050a741d1a` | Fully integrated by ancestry |

## Public preview checkpoint

Main at `c4555f1` includes the completed `maintenance/consolidation-closeout` branch by ancestry. Main is the development baseline. Use `maintenance/public-preview` for the public documentation review. The named remote branches remain recoverable references for historical and experimental work. Keep `feat/local-teammate-lobby` at `d4b46ef` as lab research. The host autopilot lane and its detach behavior require independent simultaneous-actor, respawn, disconnect and stop tests before a port. The qualified main lobby uses the single-actor lifecycle reset above.

Refresh the on-demand [branch comparison](../tools/Compare-IntegrationBranches.ps1) from the current refs before future review. A positive patch count alone does not establish that a selectively ported feature is missing.
