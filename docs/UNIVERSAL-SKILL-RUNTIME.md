# Universal Skill Runtime 0.8.3

## Qualified A/B foundation

The first A/B delivery transfers one executable method between two editors.
`artifact.verify_saved_text@1` independently reopens the file produced by this
run and checks ordinal text equality. The checker emits a typed receipt only
after reading the complete bounded file. No model is involved. The operator's
choice of editor determines which application actually performs the save.

Use **Agent → Skill library** to inspect the chosen binding, required capabilities,
foreground requirement and verified receipts retained locally. Selecting a
completed editor job in the queue shows its skill and adapter. MCP clients can
read the same catalog with `list_skills` and a retained result with
`get_task_result(task_id)`. An editor receipt grants no new execution permission.

## Registry, execution and compatibility

* L0 contains the local directory-pinning and bounded readback primitives.
  Handoff and saved-text verification use the same safe file opener.
* L1 is the existing Rust registry, now including the executable verifier. A
  request names the skill, version, adapter and execution mode. The binder
  requires the exact operation, compatible contract version and every semantic
  capability. A missing capability or an incompatible requested mode stops binding.
* L2/L3 contain the two application supervisors. The WinForms adapter drives UIA
  against its owned HWND/PID and creates a fresh output exclusively. Background
  mode supports both disposable workers and an opt-in native session. Notepad
  reserves a new file, opens its own identifiable document, checks foreground
  ownership and editor contents, edits, then saves. Its explicit input permission
  remains mandatory. The deterministic route uses zero inference calls.
* L4 already has a two-edge Goal in the WinForms demo. Each transition checks
  its precondition and effect. This is the first consumer for a future typed
  composition change. The existing Dijkstra planner and Flow executor remain
  the owners of planning and UI dispatch.

The reusable method operates on the run-owned file, expected text and the
binding's encoding policy. WinForms supplies exact UTF-8. Notepad also permits
UTF-8/16/32 with recognized byte-order marks. Line endings and Unicode are
compared exactly. Paths, selectors, focus, edit methods, exclusive creation and
save commands remain adapter responsibilities. The bound checker reads at most
4,097 bytes to enforce a 4,096-byte artifact limit. Local paths are pinned through
their directory chain. Reparse points and network targets are unsupported.

The Notepad supervisor first checks the executable binding, before creating the
file. A separate bounded verifier may reopen the output during a nine-second
settling window. Only reads are retried. The supervisor observes stop signals
while waiting and can terminate its own helper. The existing session supervisor
handles UIA worker timeouts and crashes. A failed comparison, an unavailable
readback and a cancelled action are separate Rust outcomes. Notepad's outer
PowerShell task still coalesces some verifier errors into a generic task failure.

## Selected object preview

The Agent composer calls `handoff --preview-selection` with a single JSON field, `brief`. It returns `reflexcore.selection.preview.v1` with `unsupported` or `selection_required`. Supported requests bind an exact skill, version, tool and verifier. The existing `--preview-inspection` and `--check-folder` remain folder-only.

`shelf.preview_webp_png` uses whole English and Russian phrases. The resolver accepts no paths or flags. Studio supplies one explicit Shelf transfer and the current output options. It drops a late proposal after an edit and calls the existing [Batch preview](../src/batch.rs). The `shelf_webp_png_destination_v1` contract requires a current owner, revision and item, verified source bytes and a vacant destination. Studio independently checks the exact proposed output. A preview has no write approval. The existing **Convert to PNG** action requires fresh native validation against its proof. MCP discovery supplies no Shelf authority.

## Folder skill discovery

The [registry](../src/skill_registry.rs) exposes a versioned semantic description for three existing folder inspections. The vocabulary and input constraints are attached to a registered operation. Examples, candidates and model text confer no permissions. The selected-folder adapter must implement the operation and its verifier.

`handoff --preview-inspection` takes one JSON line containing only `brief`. It matches a complete request against the [bounded vocabulary](../src/skill_registry/semantic.rs). A unique supported match returns `selection_required` and a skill ID, version, tool and verifier. Unmatched requests return `unsupported`. Studio can still use its existing preview handlers.

After explicit selection, `handoff --check-folder` requires `brief`, `folder`, `skill`, `version` and `verifier` on stdin. Keep stdin open until the result. The worker resolves the request again and requires the same contract before opening the folder. It pins the directory chain, checks direct file identities, sizes and timestamps, compares bytes for eligible duplicate candidates, and reads the inventory again. Cancellation, changed input or incomplete coverage cannot produce a verified partial result.

The single-result `reflexcore.folder.inspection.v1` receipt carries `decision_source=registered_phrase`, an empty `model_requests` list, the registered binding and the verified groups. The separate model route retains `decision_source=local_model`. Neither route changes weights. This scope does not include free-form planning, permissions for writes or automatic composition.

Run [the native check](../tasks/Test-FolderDiscovery.py) against the release executable and [the Studio check](../tasks/Test-StudioFolderCheck.ps1) with `-RuntimeRoot` on an interactive Windows desktop. Both create isolated files with independent expected results. The WPF check uses a pasted local path and does not automate the modal picker.

## Composed-goal contract

The private Rust composition contract defines the two existing v1 workflows:
`editor.derive_copy` (one output) and `editor.derive_chain` (two outputs).
Direct CLI flags, the approved queue request, and the focused owned supervisor
converge on an editor and a typed output set. The goal determines the only
eligible graph; preflight checks the declared grants before a plan can be built.
Path preparation preserves the selected editor, graph, output count, and
original suffix bytes. The catalog permissions, planner edges, execution steps,
and receipt goal identities derive from the same contract.

The queue no longer converts authenticated JSON into synthetic CLI arguments.
Its existing approval digest, nonce, exclusive consumption marker and recheck
continue to run before execution. Validation is not consent or evidence of an
effect. File pinning, independent output readback, publication, Stop checks
and the source identity required by the focused supervisor stay in their
existing runtime boundaries. The v1 CLI, catalog, edge and receipt formats
do not change, and the contract introduces no new callable skills.

## Receipts, retained experience and other components

`reflexcore.skill.evidence.v1` carries the run ID, skill ID/version, adapter
ID/version, verifier version, outcome and elapsed readback microseconds.
The queue validates the embedded identity and version against its terminal
receipt before retention. Legacy receipts remain readable. MCP access uses
the existing enable switch and exposes the typed, allowlisted result.
The evidence has no file contents, paths, digests, window titles or model output.
The Skill Library's retained count is a local history count with a 100-job
retention bound. It is unsuitable as a lifetime reliability estimate.

`motion.probe`, `motion.fixed`, `motion.calibrated` and `cs16.advance` keep their
existing lab executors and appear as experimental. Goal/Flow manifests still
describe transitions for their existing callers. Handoff and extension renaming
remain queue workflows. Vision is an observer. Citadel and GoldSrc retain their
owned environment adapters. The neural runtime remains an experimental policy
catalog. These entries do not inherit editor permissions or evidence.

Keep existing SQLite route reliability, Notepad's per-editor method cache, and
experimental learning/replay data separate. Notepad updates its existing cache
only after successful readback. No new automatic training or cross-domain
statistics are introduced. For phase E, key proposed experience by skill,
adapter, capability and verifier versions, environment compatibility, provenance
and classified outcome. Validate migration before aggregating old evidence.

## Reproduction on Windows

From the feature worktree, build once. Binding inspection is read-only.

```powershell
cargo build --locked --release
.\target\release\reflexcore.exe learning registry
.\target\release\reflexcore.exe learning bind artifact.verify_saved_text 1 notepad foreground
.\target\release\reflexcore.exe learning bind artifact.verify_saved_text 1 notepad background
```

The last command must fail. The next group uses an unlocked interactive desktop
and synthetic files. The Notepad test independently checks an ordinary file and
a Unicode variation. Run each desktop test separately so foreground checks are
meaningful.

```powershell
$env:REFLEXCORE_UIA_WORKER='session'
.\target\release\reflexcore.exe agent verified-demo --execute --background
.\tasks\Test-NotepadSkill.ps1 -Runs 2 -AllowInput
.\tasks\Test-Queue.ps1 -UiaFixture
.\tools\Test-NativeSession.ps1 -AllowVisibleUI
.\tasks\Test-Handoff.ps1 -Mcp
.\tools\ReflexCore-ControlCenter.ps1 -SelfTest
.\tools\ReflexCore-ControlCenter.ps1 -UiSmoke
```

Unit and protocol checks run unattended. See [measurements](BENCHMARKS.md)
for the comparison method, sample sizes and limitations.

Run `tasks/Test-Queue.ps1` to exercise the editor decision without input.
Add `-AllowInput` on an unlocked desktop to compare both queued Unicode files
to their expected text after the history entries are published.

## Research decisions

The following sources informed the design. No upstream code, packages, weights or
benchmark datasets were imported. Licensing notes refer to the referenced work.

| Source | Decision used in this milestone |
| --- | --- |
| [Microsoft UFO](https://github.com/microsoft/UFO) · MIT | Keep application-specific UI ownership in the adapter. Bind the requested application explicitly. |
| [Windows Agent Arena task evaluators](https://github.com/microsoft/WindowsAgentArena/blob/main/docs/Develop-Tasks.md) · MIT | Check resulting application state from an independent evaluator. Reopen the actual file in acceptance. |
| [Voyager skill library](https://github.com/MineDojo/Voyager) · MIT | Give reusable methods stable catalog entries. Admission of newly discovered code remains a later, explicit step. |
| [OpenAdapt Flow](https://github.com/OpenAdaptAI/OpenAdapt/tree/main/packages/flow) · MIT | Qualify a concrete operation separately from replay. A dispatched save needs disk evidence. |
| [BehaviorTree.CPP](https://github.com/BehaviorTree/BehaviorTree.CPP) · MIT | Keep the observable precondition, bounded action and terminal result separate so composition can stop at an unfulfilled edge. |
| [ROS 2 Actions, upstream documentation](https://github.com/ros2/ros2_documentation/blob/rolling/source/ROS-Framework/interfaces/About-Actions.rst) · CC BY 4.0 documentation | Keep cancellation and terminal results tied to the same goal identity. The documentation source is available at its relocated path. |
| [Gymnasium](https://github.com/Farama-Foundation/Gymnasium) · MIT | Keep infrastructure truncation or missing evidence outside the verified-success count. |
| [MCP specification and license](https://github.com/modelcontextprotocol/modelcontextprotocol) · MIT/Apache-2.0 transition by contribution | Use structured discovery and versioned results. Retain Studio approval at the execution boundary. |
| [Sutton, Precup and Singh, 1999](https://ics.uci.edu/~dechter/courses/ics-295/winter-2018/papers/Sutton-Precup-Singh-AIJ99.pdf) · published research, copyright Elsevier | Model eligibility and termination explicitly. The transferred method is deterministic. |

Win32, UIA, known-folder discovery, file handles, Job Objects and local IPC cover
the demonstrated task. A future read-only platform adapter can expose ETW resource
observations or Windows Graphics Capture/DXGI frames through scoped user-mode
capabilities. A driver would require a measured user-mode limitation, documented
WDK interface, threat model, signing, recovery and independent review.

## Historical implementation checkpoints

### First composition boundary

The editor workflows now share the transition from verified saved text to a
verified queue result. Before launching a worker, the supervisor creates a fresh
attempt ID and retains the expected editor locally. The worker receives the ID
in its private process environment. WinForms uses it for the existing UIA
exchange, artifact and evidence. Notepad uses it for its document token and
readback. Direct CLI runs still generate their own IDs.

To commit success, the supervisor requires the original task and attempt,
the expected editor, skill/adapter/verifier v1, a valid readback measurement,
a verified effect and successful worker exit. A self-consistent receipt from a
different attempt cannot complete this transition. Incompatible or absent
evidence after exit zero is retained as unverified. A stop acknowledged before
commit wins even after the worker exits. The history then records cancellation
with an unknown effect if the save may already have happened. A per-task mutex
orders the two decisions. Tray retries a contended commit on its next tick.

The contract provides correlation between trusted local components. The attempt
ID is visible to the worker and provides no authentication against a compromised
worker. Historical receipt formats and independent CLI usage remain supported.
Restart recovery marks abandoned claims interrupted.

The public Actions API records a successful [Windows runtime build for the base
commit efa3436](https://github.com/triple6xseven/ReflexCore/actions/runs/45867783309).
The published [A/B checkpoint also passed Windows CI](https://github.com/triple6xseven/ReflexCore/actions/runs/45905594907).
The workflow triggers on push and pull request with read-only repository
contents permission. Administrative Actions settings returned HTTP 401 through
the unauthenticated API. This branch adds unattended binding checks. UI focus,
disk saves through actual editors, and in-flight fault probes need an interactive
desktop and were run separately.

**Next implementation task (C)**. Use the same typed proof as the input to a
second separately authorized skill in a bounded Goal. Recheck the artifact's
current state before that skill can mutate it. Test replacement of the file
between the two skills, stop propagation and fresh recovery. The current shared
transition ends at the queue result; general multi-skill scheduling is still open.

**D** will collect read-only discovery candidates from UIA or approved schemas.
Admission progresses from discovered to candidate, validated, approved and
executable, with an explicit deprecation state. **E** will qualify compatibility
and reliability on held-out environments. **F** will require bounded declarative
manifests, compatible versions, validated dependencies, trusted native adapters
and revocation. These phases remain open. See [the official roadmap](ROADMAP.md).

## C1 checkpoint: process-local verified source

Set `REFLEXCORE_CHECK_ARTIFACT_TRANSFER=1` to exercise the private transfer
on the final background or foreground WinForms readback, or on a Notepad
fixture save. Public receipts retain their existing schema. Each source
retains its directory chain and read-only file handle, denies shared write
and delete, and records the adapter, attempt, length and SHA-256 for at most
4096 bytes. Consumption takes ownership, checks the attempt and adapter and
reads that handle again. Only local NTFS regular files with one link and a
nonzero file index qualify. A returned byte snapshot can supply a derived
copy; it gives no write access to the original.

Windows defines the volume serial and file index in
[handle information](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getfileinformationbyhandle).
The source holds the object open throughout its lifetime under the documented
[file sharing rules](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew).
An open writer can prevent acquisition. The snapshot boundary is process-local.
The public verifier cannot reconstruct a source or grant consumer permission.

Reproduce with `cargo test --locked saved_text`, a release build, the switch
above and `agent verified-demo --execute --background` or
`tasks/Test-NotepadSkill.ps1 -AllowInput -Runs 1`. The concurrent fixture
attempts a write and rename before allowing consumption to proceed. Timing
percentiles for composition remain outstanding.

Next checkpoint C2: preflight a bounded typed plan with a distinct consumer
permission before launching the editor. Then pass the private source within
the verifying process to a separately authorized derived-copy skill. C1
exercises read-only transfer; C2 through C5 remain open.

## C2/C3 checkpoint: compose a verified text copy

Run from the repository root after a locked release build. Choose an existing
local NTFS parent and a fresh output name. The five explicit grants apply to
this direct invocation only. Available producers are `notepad`, `winforms`
and `winforms-background`.

```powershell
$path = Join-Path $env:TEMP ('derived-' + [guid]::NewGuid() + '.txt')
.\target\release\reflexcore.exe agent compose-text winforms-background $path ' — reviewed' --create --verify --consume --derive --publish
.\tasks\Test-TextComposition.ps1 -AllowInput
```

The only admitted plan is editor.create_document → artifact.verify_saved_text
→ artifact.derive_text → artifact.verify_derived (all v1). Preflight checks
the complete ordered chain, grants, adapter capabilities, suffix budget and
destination before launching the editor. Rust passes the private live source
by value into the consumer. The consumer rechecks the pinned object, consumes
one snapshot, checks its encoding against the verified text and emits UTF-8
without a BOM, preserving scalar values and line endings. A new acquisition can
yield another snapshot. After consumption the source is free to change. If
replacement happened before acquisition, matching text cannot establish the
identity of the object the editor originally opened.

Derived bytes are staged in a newly created file in the pinned destination
directory. Independent reads check its identity and exact contents both before
and after no-replace rename by handle. The writer denies competing writes and
deletes until terminal readback. Dropping unpublished staging requests deletion
by handle. Process termination can strand a staging file. Cancellation after
publication can leave a complete copy. Both applications retain their original
fixture; synthetic files remain local for inspection. Receipts contain skill
versions, adapter and run identity. No receipt carries executable authority.

At the C2 checkpoint the entry was CLI-only. Global stop and a deadline are checked at skill
boundaries; the WinForms producer retains its existing per-action deadlines.
Queue stop ordering has not been qualified for the new workflow. Next checkpoint:
add cooperative interruption probes at each dispatch and publication boundary,
worker-crash recovery, and a paired resource benchmark before Studio/MCP submission.

## Sequential reuse and cancellation checkpoint

Two built-in plans now share a bounded sequential interpreter. The longer plan
adds derive and verify nodes consuming the preceding verified UTF-8 snapshot.
The intermediate stays published. Both destinations must be fresh distinct
names in the same pinned directory. The sum of the two suffix lengths is at
most 4096 UTF-8 bytes. No new editor-specific code or additional operation
was needed for the second plan. The validator resolves operations by skill ID
and version, requires a linear single-use dependency and checks port types
and grants. Arbitrary user graphs are outside the CLI contract.

```powershell
$tag = [guid]::NewGuid().ToString('N')
$a = Join-Path $env:TEMP "$tag-a.txt"
$b = Join-Path $env:TEMP "$tag-b.txt"
.\target\release\reflexcore.exe agent compose-text winforms-background $a ' draft' --then $b ' reviewed' --create --verify --consume --derive --publish
.\tasks\Test-TextComposition.ps1 -Chain -AllowInput
cargo test --locked composition::tests
```

Cancellation probes place an isolated stop marker at ten boundaries in the
same native path used for dispatch, staging and publication. The test joins
the marker writer before execution resumes. A synthetic producer exercises
the editor-action boundary; the ten cases do not simulate a blocked live UIA
provider. Stop is cooperative between bounded writes and around readback,
sync and rename. An in-flight synchronous OS operation can finish. CLI
failure receipts report the count of already published outputs. Process death
may leave private staging or preclude a terminal receipt. There is no wildcard
cleanup of staging remnants and no automatic replay.

Next Phase C checkpoint: bind an immutable queue approval to graph version,
editor, suffixes, exact destinations and attempt, drive real step progress in
Studio and serialize accepted cancellation against terminal publication.
Measure paired resource usage and qualify crash recovery before closing C.
Phase D begins only after C acceptance, with read-only candidate discovery;
admission needs a versioned operation with declared ports, capabilities,
adapter restrictions, verifier and independently validated fixture evidence.

## Phase C approved composition checkpoint

In Studio open Agent → Skill Library → Compose text. Choose an editor, destination and suffix. Enable the second copy to chain another verified output. Submit, select the pending task, then choose Approve selected and review its exact inputs. The queue shows progress and the terminal publication count when available.

## Phase C live acceptance checkpoint

The queue supervisor crash fixture waits for two independently verified publications and the worker sidecar, then terminates the supervisor before it can write terminal history. Two recovery passes preserve both artifacts and leave one interrupted receipt with unknown verification and no publication count. No pending or running manifest remains. This qualifies the crash interval without changing queue semantics.

For approved editor compositions, [recovery readback](QUEUE.md#review-an-interrupted-composition) checks each planned copy with a complete preparation record against the original attempt, approved request, file identity and bytes. Any historical worker result, restart observation and interrupted task outcome are separate facts. None authorizes a replay. Older receipts remain readable.

The six-step Notepad composition succeeded once through Studio's supervised queue in 3703 ms and once directly in 2621 ms. Both checks independently reopened the owned Notepad source and two derived copies. The earlier direct foreground refusal remains a recorded negative result. No focus retries or changes to ownership, user-input priority or consent were introduced. Opt in using tasks/Test-Handoff.ps1 -NotepadFocus or tasks/Test-TextComposition.ps1 -AllowInput -Chain -Editor notepad on the interactive desktop.

The live CLI/queue comparison and the independent end-to-end manual-versus-graph baseline are documented separately in BENCHMARKS.md. The latter verified 30/30 attempts per arm under the same authority and durability checks. A second kill test stopped the supervisor after it had replaced the running manifest with the staged verified receipt, just before the atomic history move. Recovery preserved both publications, discarded uncommitted verification, and emitted one interrupted receipt. The fault injection is compiled only in the owned test fixture.

Phase C closed at `2b92bff` with successful Windows run 46078707512. The roadmap records the current continuation. Individual checkpoint sections above describe their original revision. See [the integration map](INTEGRATION.md) for current installation compatibility.

### Queued Notepad Unicode regression

The composition verifier consumes the exact Unicode fixture produced by the editor. A source encoding regression had changed the expected text and caused a valid edit and save to fail independent verification. The fix preserves strict ordinal equality and the existing Windows foreground policy. Use the queued Notepad and MCP composition fixtures described in [integration](INTEGRATION.md) to check the source and each derived file.

## Phase D independent effect qualification

Run the release binary from the project root on an unlocked Windows desktop.
Pipe the descriptor to `learning discover`, then pipe that command's JSON
candidate to `learning qualify`. Qualification accepts at most 4,096 bytes
and checks the entire candidate contract against the current registry before
opening any fixture. The registry determines the adapter, operation,
capabilities, verifier and permitted fixture. The candidate cannot supply
paths, selectors, input text, action sequences or prior receipts.

Each invocation generates one qualification run and two fresh trial IDs.
The native UIA sessions bind to owned, non-activating WinForms processes.
One writes the exact synthetic expected text and one writes the exact
negative control. Independent bounded disk reads require both contents
to match their intended cases. Missing files, unreadable files, unintended
contents, cancellation and incompatible bindings abort the qualification.
Temporary files and fixture processes are cleaned up when the run exits.

The typed response carries the SHA-256 of the runtime's JSON serialization of
the candidate, the fresh run and both trial IDs, verifier identity and the
two disk-readback records. A response is emitted only after both observations
validate in the current run. The command accepts no external evidence and
grants no registration, permission, queue or execution authority. Discovery
observations are descriptive and do not authenticate a candidate. The next
admission checkpoint must use runtime-owned qualification evidence tied to
the proposed contract and a separate explicit operator approval.

On the local Windows host, `tasks/Test-SkillQualification.ps1` passed three
consecutive paired trials using CPU-only execution. Wall time was
1,617–1,759 ms, root CPU time was 15.6–93.8 ms, and sampled root private
memory was 1,515,520–1,609,728 bytes. Root process metrics exclude the UIA
worker and WinForms child, and these runs do not characterize tail latency.
Run `tasks/Test-SkillDiscovery.ps1` for the existing unattended descriptor
regressions.

## Phase D controlled admission

The bounded catalog slot is `document-preview.saved-text`. It associates
the existing `artifact.verify_saved_text` operation with the owned
WinForms document preview fixture. Built-in operations and editor bindings
retain their identities. The slot does not accept external code, artifacts,
paths, selectors, adapter names or arbitrary capabilities.

From a qualified runtime root on an interactive Windows desktop, run:

```powershell
.	arget
elease
eflexcore.exe learning admission review
.	arget
elease
eflexcore.exe learning admission inspect
.	arget
elease
eflexcore.exe learning admission reuse
.	arget
elease
eflexcore.exe learning admission revoke
```

Review discovers the fixture, validates the typed contract and runs the
matching and negative control probes. The runtime retains pending evidence
in the same process. It prints the immutable proposal, exact contract,
candidate and proposal fingerprints, versions, capabilities, verifier,
compatibility identity and both readback records. Enter the displayed
`approve <fingerprint>` or `reject <fingerprint>` in that console. The
decision window is 180 seconds. Closing the review discards the proposal.
A JSON receipt or a hash supplied through redirected input conveys no
authority. Studio's Skill Flow workspace surfaces the persisted decision
and trial evidence. Pending review and decision take place in the console.

The single slot stores its latest terminal decision in
`data/skill-admission.sqlite3`. SQLite uses an immediate transaction and
full synchronous durability. An approval compares the prior record inside
the transaction before committing. The schema, file type, payload size and
proposal are checked on read. Reopening a writable operator command can
recover a hot journal. The legacy registry continues to load if inspection
of the optional slot fails. A changed contract is incompatible and a changed
effect-implementation identity is stale. Neither permits reuse. Revocation
preserves the decision record and disables the slot. A subsequent review
starts a fresh discovery and qualification.

New approvals fingerprint the exact native saved-text contract and its
existing effect and ownership source inputs, not the full catalog. Editing
an unrelated catalog entry does not stale the new approval. Previously
stored approvals remain reusable only while their original fingerprint
still matches exactly. They are never automatically rewritten. Once stale,
revoke and review the binding to record a newly qualified approval. This
does not alter the evidence history or the separate confirmation for reuse.

Reuse requires separate confirmation of the admitted proposal and a fresh
run ID. It opens only the same synthetic fixture and independently reopens
its bounded output. Admission does not authorize queue submissions, normal
application automation, capability expansion or foreground input. The
runtime assumes custody of its installation, console and database by the
operator account. Someone who controls that account, its process, files or
local administration can alter those inputs or impersonate the operator.
Fingerprints bind identity and detect inconsistent state within that trust
boundary.

## Phase E skill experience

The first compatible experience producer is independently verified reuse of
the admitted `document-preview.saved-text` binding. Review, discovery,
qualification and rejected permission checks produce no reuse statistics.
A terminal report can only finalize the fresh row the runtime opened after
the Phase D authorization. There is no receipt import or approval path
through the experience table, Studio or MCP.

The comparison uses the registry skill and version, binding and adapter
version, capability and verifier contracts, and a fingerprint of the
fixture, native effect and ownership code. The environment records Windows
version and build, process architecture, the owned WinForms fixture
profile, and whether its local NTFS scratch volume is the system volume.
An unknown environment or a mismatch is history only. Another environment
or an incompatible implementation requires fresh verification before that
scope accrues experience. A stale Phase D proposal or changed binding
requires revocation and fresh review and qualification under Phase D. A
different known scratch-volume class alone partitions the history and only
accrues new samples after separately permitted, independently checked reuse.
The report shows per-scope counts and why history
was excluded. Registry order, planning cost and documentation are outside
the comparison. The executable SHA-256 and optional build-declared source
commit are provenance fields, not compatibility keys. A source commit is
available when the release build supplies `REFLEXCORE_SOURCE_COMMIT` or
`GITHUB_SHA`. Missing build provenance stays unknown.

The existing `data/private/goal-memory-v1.sqlite3` gains one versioned
table. Its additive initialization and terminal updates are transactional.
At most 256 attempts are retained, with at most 12 individual observations
returned by `learning memory`. Running attempts are pending with unknown
effect. A new permitted reuse or the explicit local
`learning memory recover` command acquires the existing admission
transaction before marking abandoned attempts interrupted. A late
delivery cannot overwrite a terminal attempt or recreate an evicted one.
A cancellation or an unverified effect cannot count as a match. A mismatch
means the trusted bounded disk verifier rejected the artifact. A process
exit before terminal commit preserves only the pending attempt, even if
the fixture saved its synthetic output.

Old routes, motion and game results remain available under their original
contracts. They lack the full admitted binding and environment identity
required for migration into verified experience. The table does not
rewrite or delete those records. Reverting the runtime leaves the new table
dormant. For a database rollback, stop its writers and use a consistent
SQLite backup from before upgrade; restoring a whole database also rolls
back newer legacy rows. Keep rollback and admissions as separate decisions.
An operator or administrator able to rewrite the private database can
change historical statistics. Those records never authorize reuse.

`learning memory` prints current scope, compatible terminal counts, pending
recovery, history exclusions and run provenance. The existing registry
inspection and Studio Skill Flow show the bounded aggregate without local
identifiers. These counts describe the retained fixture attempts only.

## Phase F declarative Skill SDK

A local bundle is read-only input to validation. Its typed ports, exact
capabilities, compatibility contract and dependency graph must match the
supported SDK schema and a trusted native profile. The two profiles are a
matching owned fixture probe and a matching probe with an independent
negative control. Bundles supply no paths to output artifacts, selectors,
scripts or executable code.

The Phase D state machine and SQLite admission lock are reused. The proposal
binds the exact resolved package and transitive dependency fingerprints to
fresh in-process qualification. The admitted slot is separate from built-in
operations and the original fixture slot. A changed dependency or profile
cannot use the previous admission. Each run requires the exact bundle and
new authorization, and uses a fresh independent verifier. Revocation is
available with the bundle offline. Recovery retains observations without
granting approval.

The normal Phase E store records SDK experience with the resolved contract
and existing binding, implementation, verifier and known environment
identity. The declared provenance is retained for review. Git commit hashes
that describe the running executable are captured separately from effect
implementation identity. Use the [developer guide](SKILL-SDK.md) for schema,
example packages, CLI, isolation and rollback.

### Read-only adapter evidence

An isolated Windows run verified a real WinForms save through
`artifact.verify_saved_text@1`. The Notepad adapter reopened an independently
prepared UTF-16 fixture under the same registered skill and verifier versions.
The incompatible Notepad background binding was refused. The real Notepad
editor attempt stopped at the foreground guard, so this run does not qualify
live saving through that editor. No experience was promoted. The geometry
refresh fixture still has one captured desktop adapter.
