# Cognitive runtime

The Windows draft includes [supervised transfer of a demonstrated app action](SKILL-TRANSFER.md#transferring-a-demonstrated-windows-action). Replay records the observed goal and verifies each approved change in the selected window. This uses the local desktop runtime without a model call.

The [owned Windows exercise](REPLAY-DECISIONS.md#pick-a-retained-lesson-by-task) adds a separate developer path. The Rust [owner](../src/skill_registry/replay/owner.rs) binds a decision to a single application instance and reads its counters. The [registry](../src/skill_registry/replay/registry.rs) rebuilds a list of retained lessons from the original records at lookup. Its entries have no execution authority. The [experience audit](../src/skill_registry/replay/experience.rs) checks voluntary numeric examples independently of skill availability.

The motion policy and the [isolated counter study](BENCHMARKS.md#can-an-isolated-reader-recover-missed-counters) share the fixed-size calculation in `src/neural_runtime/dense.rs`. Each caller owns its dimensions and parameters. The motion checkpoint layout is unchanged. The counter model runs only inside an explicitly selected test on generated glyphs. It cannot consume a live frame, publish weights or select a game action.

## Demonstrations in Studio

[ReflexReplay](REFLEXREPLAY.md) captures an explicitly started mouse demonstration for one window. An in-memory window binding expires with Studio. The [encrypted local library](../ui/ReplayLibrary.cs) stores pixel positions and source size. The transport maps pixel centres at dispatch, verifies the foreground window, input surface and current client geometry, and stops on takeover.

A completed send opens one opportunity to rate that take and speed. The adaptive selector compares the smoothed success fraction (worked + 2) / (ratings + 3) for three speeds. It defaults to normal on a tie and needs two positive ratings before considering fast playback. Only aggregate counts reach [Skill Flow](../ui/LivingSkills.cs). Goal Agent verification, queued actions and trained checkpoints remain separate.

## Desktop agent qualification

The delivered Studio Agent accepts natural-language text and previews supported
workflows through deterministic matching. Its verified execution comes from the
existing supervised queue. The separate Focused diagnostics exercise local
model proposals under restricted authority. The read-only folder workflow below
uses local model proposals to order compatible registered skills.

In development after Preview 6, [selected object preview](UNIVERSAL-SKILL-RUNTIME.md#selected-object-preview)
applies deterministic English and Russian vocabulary to a Shelf image.
Only the selected item and Batch controls bind the image and output. A
proposal, a validated destination and a verified conversion are separate
results. No inference or policy training is involved.

The next acceptance case uses an owned desktop task with previously unseen
inputs, a bounded catalog of tools, and independent effect readback. Record
which observations changed the model-selected action and how the controller
reconciles changed conditions. Reuse typed permissions and existing stop
boundaries. Retain decision-time context and witnessed outcomes for a later,
separately approved candidate fit. Memory records and inference have their own
evidence. A completed fit requires evidence of weight changes. Promotion also requires measured held-out improvement.

The GoldSrc integration remains a maintained environment adapter. Its
deterministic controller and game results qualify game behavior. Verify claimed
local model involvement with a model request, selected action and independently
observed effect.
## Read-only model-selected folder skills

Studio Agent exposes an experimental folder inspection with a bounded
natural-language grammar. The typed goal defines legal actions. The local
model proposes a registered skill. Native code verifies the selected folder
and the exact file identities before reporting results. A conditional
follow-up uses the verified count from the prior operation. The receipt
records the selected skill and result counts for the current inventory
generation. The folder evidence is scoped to this adapter. General-purpose
model-driven task execution and cross-adapter experience reuse require
further qualification. [Supported requests and workflow](HANDOFF-FOLDER.md#experimental-local-folder-inspection)

## Persistent filesystem observations

The native File Intelligence adapter separates a saved directory inventory from
fresh metadata for an exact indexed object. Studio reads bounded pages from the
same SQLite snapshot that backs storage analysis. Cache generation, root
identity, coverage and checked file identity are distinct from an outcome or
learned preference. Use the [File Intelligence contract](FILE-INTELLIGENCE.md)
when adding another consumer. The Agent's deterministic indexed-file workflow
uses the native search and inspection operations after the operator chooses
one saved scope. A verified path is a fresh read-only observation. Broader
queries require refinement before verification, and file replacement or a
changed snapshot prevents stale acceptance.

## 0.8.3 universal skill foundation

The existing Rust skill registry binds the versioned saved-text verifier to two
editor workflows. The frontend asks for a specific editor and execution mode.
The runtime checks declared capabilities, preserves the editor's ownership and
input rules, and reopens the task-owned output through the shared local file
primitive. A fresh successful observation supplies the queue receipt. Studio
and MCP read that receipt and catalog. See the [protocol and transfer experiments](UNIVERSAL-SKILL-RUNTIME.md)
and the [engineering roadmap](ROADMAP.md).

For queued editor saves, the supervisor assigns the attempt ID before dispatch.
Its terminal decision consumes evidence from that exact attempt and editor. The
same per-task lock orders an accepted stop and publication of the terminal state.

## 0.8 measurement milestone

### Native execution sessions

The owned interactive Windows Flow fixture and the owned WinForms save workflow
can opt into one isolated worker per execution with `REFLEXCORE_UIA_WORKER=session`.
Standard CLI actions and guarded user flows retain their existing
execution policy. Studio Diagnostics reads the selected run's existing
benchmark record and shows discovery, initialization and readback costs.

The Flow owns the supervisor. It starts one worker, binds its session and
run IDs to the fixture HWND and PID, and permits one outstanding request.
Inside the worker, a single COM apartment and UI Automation instance live for
the session. Each action resolves the window and discovers its element again.
Only named set-value, assert-value and invoke fixture operations are eligible.
The existing action implementation checks mutation permission and ownership;
the existing Flow verifier binds Apply to a later Output readback.

Protocol v1 uses a four-byte little-endian length and a JSON frame, limited
to 256 KiB, over inherited stdin/stdout. A reply echoes the entire request
header, including capability, absolute QPC deadline and action sequence. It
carries a typed worker error or a sanitized action result and numeric phases.
An eight-byte monotonic publication timestamp follows the reply for timing.
It has no authority to verify the action. A bounded I/O thread lets the parent
observe cancellation and deadlines even if the child blocks on a provider or
pipe. Failure ends the Flow, kills its own worker and joins the I/O thread.
A non-inherited kill-on-close Windows job handle terminates the session worker
if the supervisor exits abruptly. Assignment is required before dispatch.
A later Flow creates a fresh session. There is no cross-run cache or automatic
mutation replay. No service, GPU, model or network listener is involved.

The deterministic Windows adapter emits an additive numeric field on each step of
`reflexcore.flow.execution.v1`. `adapter_us` sums monotonic time inside
`execute_scoped` across all attempts, including unsuccessful calls. It includes
window resolution, request preparation, worker startup, execution and reply
handling. Retry delays and orchestration outside the adapter are excluded.
The existing benchmark carries this field into the run-specific Studio evidence
view. Older records have no value. Task success still requires correlated effect
verification. The telemetry adds no process, model request or background timer.

### Development roadmap

The UIA parent now waits on its own Windows child process handle between
cancellation checks. Worker exit wakes the parent immediately. The same
run/action identifiers and independent readback still gate verification.
Studio's per-step adapter timing includes this wait. The adapter keeps a
fresh COM process for each action, including when a previous action timed out.

The benchmark now reports `fixture_ready_us` from the start of fixture
setup until the PID-owned window is found. The value includes process launch
and polling. Studio displays it for the correlated run. Typed window lookup
avoids converting a desktop observation to JSON on each readiness probe.

Next, evaluate a second owned workflow with independent disk evidence and
measure cancellation tails before extending session eligibility. Keep
Focused and Deep routing and learned cost estimates experimental
until held-out comparisons justify them. The present UIA workflow uses the
native Reflex path with zero model calls.

## Routing and verification

`reflexcore.goal.v2` accepts a `guard` with an exact window title and a value predicate for each graph state. The runtime binds one foreground HWND and process, uses its AutomationId selectors, and checks each source and destination state plus the final Goal. It refuses ambiguous windows and Flow-level window or ordinal path overrides. An edge whose two state labels name the same AutomationId and expected value is refused at planning time: re-reading one unchanged predicate cannot demonstrate that transition. Guarded matches and mismatches are accepted only after the selected foreground window, PID and cancellation scope are checked again at the end of the read. These checks witness the endpoints, not uninterrupted focus throughout the read. A stopped read-only precondition cannot have changed the UI. A Stop while checking an already dispatched effect remains a cancellation with an unknown effect, not a miss. A negative comparison requires both the failed assertion and its failed verification. See [the two-skill manifest](../examples/guarded_goal.json). Use `agent plan examples/guarded_goal.json` for read-only planning and `agent run examples/guarded_goal.json --execute` with the test fixture in the foreground. File-based Save verification is demonstrated by the separate owned fixture adapter.

The simulator lives in `legacy_demo`. Use `legacy-demo status` or the existing `status` alias to read its original state format.

`reflexcore agent verified-demo --execute` plans two skills against an owned WinForms window. It verifies the editor value before and after preparation, checks that value again before Save, and reopens the exclusively created fixture file to verify the effect and the final goal. A changed precondition stops the next skill. An unresolved effect is never replayed. This is the first guarded Goal adapter. Existing v1 manifests still use their Flow contract.

### What the Goal Agent runs

The Rust Goal Agent uses deterministic shortest-path search with a stable skill-name tie break. Each invocation pins the Flow documents it consults for historical costs and prepares every selected step before touching a window. A guarded v2 goal also checks each Flow's window and selectors before dispatch. A preview in another process does not authorize or freeze a later invocation.

The planner and executor share one parsed object for each manifest path. A file replaced after selection affects a later invocation. The original effect-proof v2 hash covers the exact input bytes, including whitespace. Only a terminal assertion can qualify an outcome for reliability history. This does not reverify old observations. The independent skill experience ledger still requires its own compatible binding, verifier and effect.

Flow and Goal preserve the original failure when a diagnostic, event or queue receipt cannot be saved. The [Windows attribution check](../tasks/Test-FlowAttribution.ps1) blocks a Flow report after an inspect step. The event records zero completed skills and the receipt marks the effect as unknown. Blocking the receipt as well leaves the command unsuccessful with the same cause. A missing receipt never authorizes a retry. Success still requires the applicable records.

- A Goal or Flow file can contain up to 2 MiB of UTF-8. Size and bytes come from the same handle. On Windows the handle allows other readers and closes before execution.
- A Goal can read 16 MiB of distinct Flow inputs, including paths consulted for cost adaptation. Repeated uses of the same path count once for bytes and separately toward the 32,768-step execution limit. Each Flow has the same step limit. Split larger plans into smaller goals.
- UI Automation counts the root, pending children and skipped siblings against an explicit node limit. When no budget remains to prove uniqueness, the scan stops without acting. A zero limit retains deadline-only traversal. For a direct path the last requested node can use the last slot. The report distinguishes elements returned by the tree walker, including the root (`nodes_enumerated`), from those checked against the selector (`nodes_scanned`).

A private UIA response must match schema, run ID and action ID. Flow also checks that the status and verification pair is possible for the requested operation. An inspection cannot verify an effect, and an Invoke response alone cannot confirm its outcome. Inconsistent responses stop the Flow rather than authorize success or another action. A later unsuccessful read after an earlier issued mutation cannot be reported as a precondition refusal before all effects; the complete effect is unknown. A known cancellation or the owned fixture's independent verification failure keeps its specific reason. Cancellation during an inspection or assertion does not imply a mutation by that read-only worker; an earlier unresolved mutation still retains cancellation with unknown effect. Direct UIA commands still publish a diagnostic snapshot. Set-value checks the same element. The owned WinForms demo also checks Apply through its independent Output field and pins the child window and PID. An ambiguous mutation cannot establish success.

The Rust Goal Agent and the PowerShell Notepad supervisor share the Studio task queue. The tray launches one worker at a time. Each Notepad Auto run resolves the foreground notepad.exe window using a freshly created filename, checks editor ownership and selects a supported editor method. The Visual route additionally sends an image to local Ollama and applies its evidence gate. A known cold model loads before opening the new editor. Headless mode supports synthetic vision tests. Input requires an interactive desktop. See [queue and recovery](QUEUE.md).

A new demo file is created exclusively. The executor requires an empty editor, uses UIA ValuePattern.SetValue or targeted Unicode EM_REPLACESEL on a recognized native child editor, verifies the editor value, sends a bounded Save shortcut, then checks the file with ordinal text equality. Existing tabs are outside the task contract. The test runner closes only the verified fixture tab and retains the synthetic file in the local fixtures directory. On failure the fixture remains available for inspection. Typing into the editor, queueing Save and model classification each supply different evidence.

## Incremental learning

The [local skill and learning experiment](LOCAL-SKILL-LEARNING.md) shares the Goal Agent planner and SQLite file. Its CPU-trained controller is evaluated in a separate lab command.

**Goal routes.** A SQLite database under data/private is opened read-only for planning and created on first execution. The primary key identifies a SHA-256 digest of the canonical goal and a skill slot. Each learning sample also carries the SHA-256 of the bounded flow contents and the effect verifier version. A terminal assertion is required. A changed goal or flow ignores old evidence. A transaction records the outcome and evicts the least recently updated rows beyond 256. At 64 observations the counters decay together. Planning applies a bounded penalty proportional to misses divided by one plus passes. Guarded Goal learning uses a distinct compatibility key for the closing window witness. Old guarded counters remain on disk until normal eviction and do not influence new route costs; unguarded v1 still accepts its matching prior evidence. The manifest supplies the initial costs and allowed edges. A busy or unavailable database falls back to those costs. The execution report and permission checks remain authoritative for each run.

**Notepad.** At most two small descriptors, one per known editor family, store the method, required permission, effect, verifier and verified count. A hit bypasses editor discovery after validating the current foreground editor. Each execution checks the actual saved file. Failed tasks do not promote a new method. The supervisor's process mutex serializes writers, and replacement is atomic. The single-record format keeps this route usable without starting a Rust child or opening SQLite.

Both mechanisms learn on task completion. Model weights stay fixed. The calibration benchmark uses synthetic inputs and reports local generation throughput, cold latency, warm latency and sampled residency separately.

## Interface and resource use

Companion & Widgets can launch an isolated Godot renderer and manage Classic independently. The renderer receives the tray's existing status and privacy-bounded window geometry. See [ReflexCompanion](REFLEXCOMPANION.md).

ReflexVision publishes bounded visual observations to the existing CS16 CLI and displays the same tracks in a live preview. The isolated Plant Drill derives navigation and completion from game-engine state. Studio exposes both tools independently. The tray HUD samples system CPU and RAM, NVIDIA GPU and VRAM when NVML is available, and recent generation throughput. See [ReflexVision](REFLEXVISION.md).

A WPF Studio window hosts the six existing WinForms operator pages through one WindowsFormsHost. The native tray/HUD remains independent. The appearance gallery constructs its controls on first use. See [Studio](STUDIO.md). The native diagnostics counters use GetSystemTimes and GlobalMemoryStatusEx. Their timer follows the embedded dashboard's visibility. Whole-system CPU is the busy fraction between samples, and available RAM is a system counter. The named process table has a narrower scope. Existing GPU polling runs when the diagnostics view is visible. No kernel driver is required.

## Boundaries of this release

The Notepad route handles new scratch files and fixed text. The planner executes user-supplied manifests over supported flows. There is no general natural-language desktop team scheduler, autonomous installation of newly discovered tools, or Qwen weight training. Benchmark coverage is limited to the published fixtures. The visual diagnostics, third-party applications and older Windows/Notepad combinations need broader acceptance testing.

### Citadel visible deployment diagnostics

Agent Observability and the local Agent log show the failing stage and reason.
**Export Trace** records the stage, error code, game phase, elapsed milliseconds
and verified action count. It contains game coordinates and counters only.
The first deployment is verified against the game snapshot captured when
the unit is created. The 3D frame acknowledgement is checked separately.

Windows pointer mode still requires an explicit click. The browser scrolls
to expose the card and destination. Moving or zooming the window after
calibration, covering a target with another window, or taking over the
mouse terminates the session. Resize the window or zoom out if the deck
and drop point cannot fit together. Browser PointerEvents are also
available with the Windows pointer checkbox clear.

## Native handoff verification

[Verify a Handoff Folder](HANDOFF-FOLDER.md) runs from the CLI or the supervised Studio queue. Rust checks a typed checklist through native filesystem I/O and independently verifies the local report. The task needs zero model calls.

## Agent execution mode

Studio **Agent** has a **Background: On / Off** toggle above the task buttons, including when the queue is empty. Off uses Active window mode. The preference is saved in local project settings. The default is Active window. A queued job retains its selected route. In Background, folder checks and approved renames continue through the existing native filesystem workers. **Run Agent Demo** starts a transparent, non-activating owned WinForms fixture. UI Automation targets its window handle and process ID through Value and Invoke patterns, then independently reads the saved file. The worker uses no screen capture, pointer or keyboard injection, or model calls. Both Notepad demo buttons require Active window. Changing the setting affects future submissions.

The background fixture uses the current unlocked Windows session. It does not add background support to arbitrary applications or create an isolated desktop. Applications with a reliable native API or an explicitly tested UIA adapter are candidates for future background routes. Shared Control and user-defined UIA flows keep their existing foreground checks.

Run `tasks/Test-Queue.ps1 -UiaFixture` after building the release executable. The test compares the foreground window at each poll and requires a verified receipt from the background fixture.

The direct compose-text Goal passes a private verified source through a fixed four-step plan. Publication uses a newly created staging file and a no-replace rename by handle. See the [composition checkpoint](UNIVERSAL-SKILL-RUNTIME.md).

Verified derived UTF-8 snapshots can feed a further transform in the same process. Each move consumes its predecessor; a historical receipt cannot replace that input.

### Goal planning and cancellation

[One planner](../src/agent/planner.rs) chooses skill slots for Goal, Flow, the registry and World State. A lower total cost wins, then fewer steps. State names and skill IDs break the remaining ties. The planner borrows the graph and has no execution authority.

[Goal execution](../src/agent/runtime.rs) pins every selected Flow before the first action. It publishes only complete, synced event records by handle without replacing a previous result. A valid CLI `--execute` request prints its run ID before preparing the plan. If the manifest, learning configuration or route is refused before a plan exists, it records a terminal event with zero selected and zero completed skills. Previews and invalid command syntax do not start an attempt. For a known run, use `agent status --run-id <56-lowercase-hex-id>`. On Windows an exact lookup asks the filesystem for that run's filenames, not every event in every run; it rejects more than 4,096 matching candidates instead of returning partial evidence. Without an ID the reader selects the highest creation ID, then its highest journal sequence, not the most recently touched file; creation IDs use the system clock. Status ignores pending and unrelated files and validates every record from sequence zero through the selected event (at most 2,049 per run). A missing predecessor, changed plan size, backwards elapsed time or continuation after a terminal record refuses the result rather than falling back to an older success. Older zero-edge runs can have an unverified initial record followed by the single terminal observation; this remains readable. A Flow preflight refusal or cancellation records a terminal event with the new Goal run ID and zero completed skills. A zero-edge run starts as `running` too: equality of symbolic state labels is not proof of the current UI. Only a separate terminal record can certify a successful guard observation. After a crash the latest event can still say `running`. Check the [queue receipt](QUEUE.md#ownership-and-recovery) before resubmitting. Loss of a claim or an unreadable cancellation marker stops later actions. An in-flight effect can remain unknown.

## Phase C approved composition checkpoint

Queued four- and six-step compositions use the existing sequential executor. A task-bound immutable request, a single-use attempt claim and an independently checked terminal receipt connect execution to Studio and MCP. The owned WinForms fixture belongs to a kill-on-close Windows job. An abrupt exit may leave private staging files.


## World State planner input

The read-only World State planner constructs a narrow Goal input from
the current tracked fixture and reconciled expected-value predicate. It uses
the existing deterministic edge planner and the registered owned WinForms
copy composition. It returns typed reasons for unsupported, stale, conflicting
or insufficient evidence. Its proposal expires with the required properties
and is superseded by a new frame or generation.

Execution continues through the separate queue, immutable request approval,
capability and live target checks, and independent terminal verification.
A planning report supplies no request, consent or executable authority.
See the [World State contract](WORLD-STATE.md#state-aware-planning).

## Qualified World State boundary

[World State qualification](WORLD-STATE-QUALIFICATION.md) covers the owned
WinForms observation-to-proposal pipeline and a separately authorized
composition with independent terminal verification. The preview and the
executor own different fixtures. Checkpoint E leaves the existing execution
and verification contracts in place.

## Cognitive routing

[Routing Foundation](COGNITIVE-ROUTER.md) consumes the existing read-only
World State Goal evaluation. Its diagnostic outcomes carry no queue or executor
authority. A bounded refresh reuses the owned fixture and invalidates the
previous observation sequence. Opt-in [Focused Reasoning](COGNITIVE-ROUTER.md#b-focused-reasoning)
maps a bounded synthetic preference to supported native Goal slots using one
installed local-model call. It rechecks live evidence before building a
diagnostic plan. The fixed semantic fixture passed on the explicitly selected local Qwen 4B. Deep Reasoning remains a separate checkpoint.

## Native Ollama pilot

Set REFLEXCORE_FOCUSED_TRANSPORT=native for the bounded Rust Focused transport. REFLEXCORE_NATIVE_OLLAMA_PORT selects an explicit loopback development port. The policy validates a unique local GGUF inventory entry and preserves the existing planner, one generation, typed decoder and revision checks. The async HTTP client disables redirects, proxies and retry and checks response size and UTF-8. A single deadline includes inventory, generation and response reads. Client cancellation drops the request. Server termination is unknown. A Windows share-deny handle per user and port coordinates cooperating Focused and Vision clients. External clients retain access to their own server. Vision relies on expiry by default and explicit unload only for a model observed absent at startup. The established Focused transport remains the default pending the full pinned 4B comparison.

### Provider submission evidence

Focused reports expose generation_submission and prompt_eval_ns. The former distinguishes a request that never reached the send operation, unknown state after an interrupted legacy child, a send attempt without a response, response headers from the generation endpoint and a completion reported for the selected model. A completion may still contain an invalid semantic proposal. The existing generation_requested field and model-call budget keep their published meanings. Client cancellation cannot confirm server-side termination. The optional prefill duration is supplied by Ollama in nanoseconds.

## Neural Engine managed execution checkpoint

The private [Strategy Games study](PROJECT-ORACLE.md#strategy-games) uses the existing local shared provider with one constrained decision per plan. Its [Studio session](../ui/GameXProfile.cs) owns the profile process. A plan selects a small set of options for a fresh observation. The private adapter controls the execution boundary. Its [result records](../ui/PracticeRecord.cs) grant no authority for model training or policy promotion.

The private village controller uses [one local Rust observation](../games/strategy/lab/vanguard.rs) for the hero card and the approach. The [live protocol](../ui/VillageContract.cs) separates the decision from later health and movement. A health bar supports deployment. It cannot verify an ability, identify a pet or assign damage. The viewer has no role in dispatch. The last pair also uses this observation. A recent advance can break a tie between active approaches. A retreat excludes the same area, and a missing health confirmation blocks both orders. Each new order requires a fresh card and matching field observations.

Interactive [Oracle field review](COGNITIVE-ROUTER.md#reviewed-visual-fields) and owned-folder inference use the same [native session](../src/neural_runtime/ollama/managed.rs). A session holds a local port lease. Each submission separately admits a named recipe and model through the existing campaign guard. A folder replan can retain the lease without granting another submission automatically.

The [Studio transport](../ui/NativeRequest.cs) launches only fixed routes. For non-model routes, stdin delivery and reply share one timeout; a slow reader cannot restart the acceptance clock. It reads both pipes with bounded buffers and holds stdin open after a single line. EOF or further input withdraws interest. Before sending, the runtime rechecks eligibility after provider discovery. After a possible send it waits within the original deadline, even when the owner cancels. Unknown settlement leaves the shared admission unresolved. A late reply cannot restore a cancelled review. No automatic retries or new background service.

Focused model requests use [managed execution](NEURAL-MANAGED-EXECUTION.md) alongside their existing semantic validator and separate authorization boundary.

The [frozen neural evaluator](NEURAL-EVALUATION.md) checks terminal qualification evidence and final-case prerequisites in the native diagnostic CLI. It has no model-execution, queue, promotion or operator-approval authority.
