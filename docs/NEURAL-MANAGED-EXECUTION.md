# Managed neural execution

The source runtime serializes cooperating heavy work through a per-user SQLite database in LocalAppData/ReflexCore/neural-runtime. All worktrees resolve the same location. Isolated Windows tests set LocalAppData in each child process before startup. A local administrator or another client can bypass cooperation. This facility is independent of skill admission and task execution authority.

## Reservation and failure boundary

A 250 ms SQLite busy timeout bounds admission waits. An immediate write transaction checks spending and reserves a row. A unique partial index covers all campaigns and provider clients. The transaction ends before process creation or network submission. Status and explicit operator Stop/StopAll run outside the heavy slot. Focused and Vision obtain the durable reservation before taking their endpoint lease. Model Console Load and Watch obtain a reservation before issuing a mutating POST. Failed admission leaves a previous model lease intact. Idle residency is independent of request completion.

Model Console serializes cooperating Load, Watch and Stop endpoint mutations for installations sharing the same user profile and Windows session. Load holds its owner and native reservation from before the load POST through residency verification and lease publication. Watch checks the exact lease after taking ownership, including before clearing a missing lease. Stop records a bounded cancellation request under the short publication lock. An in-flight owner may finish a confirmed load response and perform the pending unload without publishing a successful lease. List remains independent. Stop reports pending, confirmed or unknown cleanup. Studio lets a superseded process exit under its own lifecycle rather than killing it and assuming the provider stopped.

If completion is unknown, the pending cleanup remains visible and the shared heavy reservation remains occupied. A later explicit Stop can attempt cleanup, but its own acknowledgement does not prove that the earlier shared computation ended. External clients are outside the console ownership fence.

Native and legacy Focused record a complete bounded non-streaming response containing exactly one typed completion flag and model identity for the admitted request. Terminal accounting is evaluated before the response is eligible for semantic use. A Stop or deadline at the completed-response boundary can discard the proposal while releasing that exact reservation. Headers, incomplete HTTP bodies, ambiguous fields and foreign model identities do not release it. Semantic validation can still refuse a terminal response. Vision and Model Console acknowledge completion to the native coordinator through a private anonymous pipe. On cancellation after possible submission, loss of a response, or EOF without any completion evidence, the reservation survives. Provider residency, elapsed time and a closed client socket cannot release it. There is no forced reset exposed by the CLI. The runtime cannot prove when an uncooperative shared server stopped computing. Existing clients outside these source versions, including archived pilot scripts, are unmanaged.
The terminal pipe accepts the exact acknowledgement byte with or without the UTF-8 preamble emitted by some Windows PowerShell process hosts. A preamble alone is not acknowledgement.

Shared Control navigation and its standalone local-vision command use the same managed pipe and Ollama port lease. The transport requires numeric loopback, disables proxies and redirects, checks bounded local-model metadata, and caps the response body at 128 KiB under the request deadline. A trusted local provider must report completion for the selected model before the reservation is released. An interrupted request sends an explicit negative receipt, even if a second writer still holds the pipe. A negative receipt or an unexpected end of input leaves the reservation unknown. Closing a connection or stopping the script does not prove that Ollama stopped. This boundary cannot attest the implementation behind the local port.

The one-shot CPU inspection uses the pinned b7999 Windows distribution and generic Q4 model from lab revision 3d1d5772e7805f3203a85ffed7a29c8c979809d4. It verifies and holds the manifest-listed binaries and the model open during use. The standalone supervisor joins a named kill-on-close Windows job before launch. The worker inherits containment from birth. A nested job permits cancellation while the supervisor stays alive to measure terminal state. The supervisor samples physical availability and system commit headroom. It records release after the worker exits and the job reports zero active processes. Job CPU time and peak job commit are separate from physical RAM measurements. Sampling cannot rule out a transient pressure spike.

The reservation transaction persists the unique kernel job name, owner PID and process creation time. Recovery requires absence of the exact global job object. An access error, existing job or unrelated shared-provider row cannot qualify. Recovery retains the interrupted reservation's full debit. Job handle semantics follow the Windows platform contract. [Microsoft job objects](https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects)

### Interrupted model loads

In the development build, the Model Console’s **Load model** command keeps the shared slot through the residency check and lease update. A successful POST alone never proves that the model is still loaded. If the console exits during readback, use **Refresh** in the console to check current residency. A new managed request can settle a witnessed interruption before admission. It never repeats the interrupted POST.

For a diagnostic check, run `reflexcore neural-campaign status`. On a fresh profile this reports no active request and no charges without creating a ledger. For an existing ledger it reads the last committed state without initializing the schema or changing journal mode. Older reservation rows without console-completion evidence have no recovery ticket. The `provider` field identifies the held client, model, attempt and state. A non-null `recovery_ticket` means the original console child independently verified a bounded completion for that exact request before losing the final acknowledgement. To settle only that hold without starting work, pass the ticket to `reflexcore neural-campaign recover-provider TICKET`. A stale ticket returns `recovered=false`. A numeric attempt ID alone is insufficient because SQLite can reuse IDs.

The private console pipe accepts a terminal frame of at most 32 KiB. It checks UTF-8, the exact model and a single Boolean `done=true`. While the caller still owns readback, recovery is unavailable. If the owner exits after that observation, the child publishes the hold and ticket in one transaction. Only the matching zero-debit console row can settle. No prompt, response body or lease is reconstructed. The runtime cannot settle an old unwitnessed hold, a lost HTTP response or a killed observer without evidence. A timeout, an unload, a closed connection and a resident model are insufficient.

The shared .NET transport binds the admitted model to the bytes actually sent: its request must contain exactly one top-level `model` equal to the selected model and one boolean `stream: false`. A mismatched or ambiguous request creates no reservation and sends no catalog or generation request. For settlement it verifies a single response object with one matching top-level model and one boolean `done: true`; duplicate or case-conflicting control fields do not release the hold, even if a dictionary parser would collapse them. Nested fields do not supply terminal evidence. These checks do not change the port lease, output limits, or grant any action authority.

The [Windows regression](../tests/managed_console.py) uses two installation roots under one user profile and session. With a held Load, the second root's Watch and Load cannot mutate the endpoint, but its Stop can register intent. The fixture terminates the first controller during residency readback, verifies recovery from the second root and tests replacement with the same model. Separate Windows profiles, redirected state directories, different logon sessions and external clients are outside this cooperation test.

## Accounting and inspection

The compiled intent-repair-v2 plan sets campaign and bucket limits. Reserved budgets for the model comparisons cannot be spent by diagnostics. The immutable campaign ID survives recipe and source changes. The ledger conservatively charges failed and interrupted work. Charged ceilings can exceed measured optimizer updates or tokens. The model experiment supplies training evidence separately.

```text
reflexcore neural-campaign status
reflexcore neural-campaign inspect-cpu inspect
reflexcore neural-campaign recover-owned
```

The inspection command requires the previously pinned local lab artifacts. It emits diagnostic information only. The shared-pipe subcommand is the cooperating scripts' internal IPC. No command downloads weights. The protected Windows workflow exercises lock contention and fake provider responses without live models.

## Qualification limits

Two processes in different working directories raced for the same slot. A separate observer read status while a reservation was live. A blank acknowledgement retained the slot after restart. A Windows fixture forcibly ended the owning supervisor after job creation, observed its descendant exit and recovered the reservation exactly once. Synthetic memory pressure and cancellation terminated actual disposable processes. The fake loopback provider deliberately stayed alive after the cancelled client returned; new managed work remained refused.

The Model Console Windows barrier fixture reproduced an expired Watch issuing an unload while Load was paused at residency readback. The revised path prevents that request and rejects a competing Load. A second barrier pauses a load POST while Stop records cancellation and List reads it. Confirmed replies drain pending cleanup, and nonterminal replies leave an unknown durable reservation. These checks use a synthetic loopback provider without loading a model.

The CPU snapshot used during the original development run predates addition of the job CPU counters. One release-mode inspection completed in 987,326 microseconds, including 242,252 microseconds for identity checks. One sample carries no throughput or speedup claim. The owned CPU and shared Ollama profiles have different identity strengths. Shared model names and observed metadata cannot establish immutable model contents over the entire request. [Ollama residency API](https://docs.ollama.com/api/ps)

## Frozen evaluation

The read-only [evaluation contract](NEURAL-EVALUATION.md) checks terminal receipt identities against an additive table in the existing campaign ledger. No model is loaded by the evaluator.
