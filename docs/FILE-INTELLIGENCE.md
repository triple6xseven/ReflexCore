# Reflex File Intelligence

## Send one search result to Shelf

In Windows Beta 1, select a local file in **Search** and choose **Add to Shelf**. Studio checks the current metadata. In Shelf, select or create a collection. **Hash and add** authorizes a local read of the selected file. **Dismiss** leaves it out of the collection.

The worker resolves the row against its committed scope and generation and checks the path, volume, file identity, size, attributes and timestamps. It checks the generation again after hashing. If the file or observation changes, refresh the scope and make a new selection. The reference lasts up to 24 hours. Only ordinary local files up to 64 MiB with a unique link and an eligible path are supported. A fresh digest describes the bytes observed at handoff. The earlier metadata scan did not check those bytes. The index receives no file content or digest.

## What changed?

In Windows Beta 1, open **File Intelligence**, select an indexed folder and choose **What changed?**. Type a short name and use **Save checkpoint**. After you run **Refresh scope**, choose **Compare changes**. With **Compare on refresh** checked, Studio can also compare newly committed observations for the selected scope after you open the checkpoint in this session. It starts no scans. This control is separate from Live monitoring.

Reflex Delta compares the checkpoint with a newer observation of the same identified root. Both times and coverage refer to indexed observations. A missing entry is a difference between two snapshots. An identity found under another name can be a hard link, so both names remain uncertain. If either observation contains a file without an identity, Delta cannot rule out a hidden alias. Paths seen on only one side remain uncertain and cannot match a Batch output. Known identities at the same path are still compared. A changed identity at the same path counts as a replacement. A metadata change does not establish a content edit.

The summary covers all changes within the supported scope. Inspect up to 200 changed entries and up to 20 direct directory size changes. Logical bytes count each file identity once. Incomplete coverage or unreliable identities can suppress size totals. Free space, physical allocation and the process responsible for a change cannot be inferred.

One checkpoint per scope fits up to 20,000 files and 4 MiB of serialized metadata in the existing local database. A save replaces the previous checkpoint only after confirmation and successful commit. **Forget checkpoint…** removes this metadata. It leaves the indexed folder alone. No file copies, recovery of old contents, model or MCP connection are required.

### Match Batch outputs

1. Index the destination folder itself. Open **What changed?**, name the checkpoint and choose **Save checkpoint** before converting.
2. In **Agent → Reflex Batch**, enable **Keep verified results on Shelf for 24 hours**. Preview and convert WebP files to PNG in that folder.
3. Return to File Intelligence and choose **Refresh scope**. In **What changed?**, choose **Match Batch outputs** and expand **Matched PNG files**.

Only this explicit action reads the last saved run. Ordinary comparisons and **Compare on refresh** leave it alone. Studio checks that the same ordered list is still saved before showing the result. The short identifier distinguishes lists, including a saved prefix of an interrupted run. It cannot authorize another request.

The local worker checks each receipt against the Windows user and run, the selected directory identity and the time interval between saving the checkpoint and the new observation. It matches only newly observed, unambiguous file identities with the exact output name, logical size and recorded creation and modification times. It checks all eligible changes, including entries beyond the first 200 rows. Partial coverage, a replacement at a previously observed path or ambiguous aliases cannot earn a match. **Unmatched** counts saved outputs without that evidence. **Other differences** counts observed changes that remain unattributed.

Batch verified the image when it wrote the PNG. Delta only compares metadata. An independent edit that preserves observed metadata may be undetectable. For a fresh content check use **Check saved results** in Reflex Batch. One local list holds up to 16 outputs. The entire Delta request must fit 64 KiB. Expired, mixed, invalid or oversized lists are refused as a unit. The correlation is displayed in Studio. No receipts, filenames or list IDs are added to shared activity.

## Search an indexed folder

[Windows Beta 1 Setup](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-beta.1-windows.34/ReflexCore-Setup-win-x64.exe) includes File Intelligence, Content, Shelf and Reflex Delta. Indexing reads metadata from folders you select. Content searches, hashing a file for Shelf and opening a verified folder in Explorer each require an explicit action.

1. Choose **File Intelligence → Choose folder…**, review a folder on a fixed local drive and select **Start indexing**. **Enter a folder or drive path** lets you type a path instead.
2. Wait for the first snapshot. Use **Search** for a filename or combine the extension, file type, location, size, and date filters. Select a sort order and browse the results by page.
3. Use **Storage** for the largest indexed files and directories, file-type totals and recent files. Use **Activity** for the scan counts and **Statistics & Settings** for scope coverage, index size and management.

Type in **Search by name** as soon as the first snapshot is available. Expand **Filters** for exact names, file types, location, size and dates. **Show in Explorer** verifies the selected result and opens its containing folder.

Select a result to inspect fresh metadata or copy the displayed path. The containing folder action requires a match between the cached and current file identity and metadata. Studio never opens a result file on its own.

For indexed search in **Agent**, enter
**Find file README.md** for an exact name or **Find filenames containing notes**
for a substring. Preview the request, choose an indexed folder, then select
**Search and verify**. Agent independently checks up to five matching files
and shows every verified path. Refine broader results to verify them. Changed
files and partial coverage remain visible. Cancellation and a changed snapshot
prevent publishing stale results. Search stays within the selected snapshot
and uses no model.

For a size check, select **Agent → Find largest log today**, choose an indexed
folder, and select **Search and verify**. The result shows the unique largest
indexed `.log` modified during the current local day, its verified path, size
and modification time, the matching log count, and the snapshot time. The
worker reopens the ranked file to check its identity and metadata without
reading contents. The same task can be previewed from **Ask Reflex** with
**Find the largest log modified today**.

The ranking describes the saved snapshot. Refresh the folder if it changed.
A previous-day snapshot, partial coverage, a known monitoring gap, equal
maximum sizes, an unknown size on any matching log, and a changed top result
cannot produce a selectable file. If an indexed log has no modification
time, even membership in the selected day is unknown: neither a match count
nor a winner is reported. The search does not
silently pick the next candidate. If the date changes before selection,
search again. An explicit **Show in Explorer** uses the same protected
selection path as filename search.

When exactly one file is verified, Agent offers **Show in Explorer**. This
explicit step rechecks the index generation and physical file identity. The
worker holds the file and directory handles during the request and reads the
active Windows Explorer view to confirm the exact selection. An existing
selection can be confirmed without sending another request. A cancelled or
unconfirmed result may have changed Explorer. Check the selection before
trying again. The worker never closes Explorer or retries a dispatched request.

The [interactive Explorer fixture](../tasks/Test-ExplorerSelection.py) tests
selection and a separate Shell readback in a generated folder. Run it on
the Windows desktop with the release runtime and the
**--allow-explorer** switch. The fixture can close only a new window for the
exact test folder after corroborating its selection. Add **--largest-log** to
exercise the ranked result. The [native Agent checks](../tasks/Test-AgentIndexedSearch.py)
cover the day boundaries, scope isolation, ties, stale and partial
snapshots, size and timestamp changes, and same-path replacement.

Use **Content** in Beta 1 for an explicit whole-word search in the
selected indexed folder. Enter one to eight distinct keywords and choose
**Search content**. A file must contain all the keywords. The search samples
the first 16 indexed TXT and Markdown files ordered by indexed entry ID and
reads at most 64 KiB per file. It reports how many files it checked, any skipped
files and whether more files were outside the sample. This is keyword search.
The source text stays local. Studio shows matching paths and keyword counts.

The worker holds the selected scope and each parent by handle, verifies file
identity, known creation and modification times, size, attributes and the
single-link witness before and after reading, and reopens only the inspected
object. It skips hard-link aliases, unsupported text and files whose identity
or metadata is unavailable or has changed. Results record what was read during the request. A new search or
changed index generation retires the previous display. The keyword rules
limit each input keyword to 48 UTF-8 bytes and compare lowercase whole words,
including source spellings that use more bytes than the query. These rules
are shared with the [FIDX content experiment](../experiments/file-intelligence-native/README.md#selected-text-content).
This command reuses the saved metadata index and needs no new index or model.

Combining an extension with a location uses an optional index over the selected scope and its directories. Earlier databases keep their existing search behavior until the next successful snapshot prepares the index. The first page and exact match count use the same snapshot generation.

The SQLite and FIDX search backends share one [request definition](../src/file_intelligence/search_contract.rs) and a normalized filter plan for paging, bounded ranges, file kind, sort order and folded keys. Empty name or path means no filter; an explicit empty extension still selects extensionless entries. An unknown sort or kind cannot reach either executor. A one-shot SQLite query may omit the generation; a streaming preview must identify both its query and its snapshot generation. Each store still plans and publishes its own results. Both framed search workers now use the same [session transport](../src/file_intelligence/framed_session.rs); only the backend chooses which observation to query. SQLite opens and releases a read transaction for each request. FIDX keeps the exact immutable mapped snapshot for the lifetime of its experimental session. Both use a single admitted request, bounded first/terminal/error frames and one 12-second query-and-delivery deadline. EOF, an overlapping request or a partial output failure retires the session rather than publishing a misleading terminal result. Oversized optional previews remain suppressible in SQLite, and an oversized SQLite terminal produces a diagnostic; the FIDX witness still refuses oversized responses by retiring its standalone session. The legacy one-shot SQLite preview and both stores' persisted formats do not change.

The experimental FIDX CLI also supports reading a known retained generation
with `serve-pinned`. It validates the managed binding and file independently
of directory-wide head discovery, and never reports that a requested generation
is the latest. This does not switch the installed backend or change retention.


Studio can show ordered results while the exact count is running. **Counting matches…** indicates that the current rows are available and the total is pending. A superseded search is cancelled. If counting fails after a page is shown, those cached rows remain visible and next-page navigation waits for a verified total.

Studio starts a local search process on demand and reuses it across completed queries. Each request opens and validates the index and releases its read snapshot before the next request. The process retires after inactivity. Cancellation or an interrupted response retires the affected process, and the next search starts a fresh one. Watchers, refreshes and the one-shot command-line interface keep their existing lifecycle.

Studio owns Search, Storage, fresh metadata inspection, Content and Delta requests through one dispatcher-confined operation controller. Every request captures the scope ID, root, generation, observation timestamp and coverage; only the current lease may publish a result. Switching scopes, superseding an input, hiding the page or switching sections revokes affected foreground reads, including an Explorer action waiting for metadata verification. An old completion cannot release a newer request. Delta comparisons may still finish in the background for the selected observation; a previously confirmed checkpoint write remains busy until it settles, including during graceful close. Explicit Stop can request cancellation. The existing native validation, consent prompts, monitor preferences, scan and removal ownership remain independent.

**Refresh scope** takes another snapshot. The previous committed generation stays available while a refresh runs. **Stop indexing** requests cancellation of the owned worker. A cancellation before commit preserves the previous snapshot. **Remove scope** only removes index metadata. Source folders, file contents and shell preferences are read-only. Removing an area can be stopped through Studio. After a stop or transport error, Studio checks the persisted scope list before reporting the outcome. Refresh and removal can prepare compact SQLite index keys in their write transaction. Free pages remain available for reuse and the allocated file can stay the same size.

## Live monitoring

In Studio builds with the scope status panel, select an indexed scope and turn on **Automatic updates**. New scopes start with automatic updates off. Up to four scopes may be enabled. Each requires an accessible local fixed-drive root with a stable volume and directory identity and Windows directory notification support. The existing limit of one million files and directories per scope still applies.

Monitoring continues while Studio is open, including when you switch pages. **Pause monitoring** keeps the saved snapshot and the paused setting. **Resume monitoring** checks for changes missed during the pause. **Stop monitoring** disables automatic restart for that scope. Closing Studio stops its workers and retains the selected preferences. Enabled scopes reconcile the gap when Studio opens again. **Refresh scope** remains available for an explicit full refresh.

**Cached** and **Paused** results describe a saved snapshot. While **Indexing** or **Reconciling**, search can still use the previous committed generation. **Monitoring** reports the last successful reconciliation. **Partial coverage** indicates skipped or inaccessible entries or a scan limit. **Stale** indicates an inactive watcher or a gap that still needs reconciliation. **Unavailable** indicates that the original scope could not be opened and verified. To accept a known replacement at the same path, select **Stop monitoring** and then **Refresh scope**. An unavailable or failed reconciliation retains the last committed snapshot.

Windows notifications identify areas to inspect. The worker arms the watcher before catch-up, checks notifications queued during the scan, and reads affected directories before publishing a new generation. It reconciles affected subtrees on directory moves and renames. Overflow, lost continuity, broad batches and unsuccessful incremental reconciliation trigger a bounded scope scan. Partial coverage remains visible until a successful full reconciliation establishes wider coverage.

Live Index verifies metadata on known hard-link aliases within the scope using their file identities. A write through a hard link outside the watched tree may deliver no notification inside it. Use fresh metadata inspection when changes through an external alias matter.

The scope header shows the current phase, last successful update and shared index size at the last check. During a scan it shows processed counts and elapsed time as available. Progress stays indeterminate when the scanner cannot know the total. **Activity** and **Statistics & Settings** show more detail, including recent activity and worker CPU and memory samples when available. Change counts represent notification hints for the current watcher session. Overflow or gaps leave pending work unknown until reconciliation. Results remain tied to their saved generation.

## Architecture and qualification

Studio uses the persistent SQLite index for live change reconciliation, browsing, and generation-consistent search. FIDX is the experimental native Rust snapshot format. Owned Windows fixtures compare equivalent rows, response order, integrity checks, and resource costs against the shipping store. Default adoption requires safe live updates, cancellation, recovery, migration and rollback, plus competitive cold startup and working-set measurements. [Current measurement boundaries](BENCHMARKS.md#file-intelligence-persistent-search-transport)

The [standalone FIDX experiment](https://github.com/triple6xseven/ReflexCore/tree/main/experiments/file-intelligence-native)
reuses the read-only Win32 traversal and publishes dated native snapshots.
Owned NTFS fixtures verified active generation selection, bounded retention,
notification sampling, explicit reconciliation, persisted Pause and Stop,
and stale status after watcher loss. Its private command line can also
compare two managed generations and report uncertainty for hard links and
limited coverage. Where single-link evidence is requested, the experimental
scan reuses the enumerated directory handle and verifies the leaf identity
before accepting a witness. [Windows acceptance and measurements](BENCHMARKS.md#file-intelligence-borrowed-directory-handles).
A new monitor run starts with a full scan. The experimental incremental
request can then re-enumerate just the affected parents of known files
under a continuously armed watcher. It falls back to full enumeration
after lost events or ambiguous evidence. The successor remains a full
checksummed snapshot. [Windows acceptance and measurements](BENCHMARKS.md#file-intelligence-refresh-of-affected-ntfs-directories)

### Native storage cutover

The shipping scanner and FIDX are both written in Rust. SQLite currently
owns the shipping File Intelligence persistence and query operations.
Removing that backend requires a reversible cutover with parity for the
Studio scope lifecycle, search transport and cancellation, storage
summaries, fresh inspection, safe scope removal and monitoring. Qualify
ordinary large Windows scopes, peak memory, cold startup, ranked search
and interrupted transitions on isolated installations before changing the
default. Standalone snapshot benchmarks measure a subset of those
requirements.

The bundled SQLite dependency also serves Agent and skill experience,
engineering memory and Tip-Top, and learning ledgers. Replacing the File
Intelligence store leaves those independent storage contracts in place.
Full unattended monitoring, migration and Studio adoption remain pending.

An isolated Windows harness hosts the canonical Studio assembly and routes
only its scope listing and search to a sealed experimental FIDX generation.
Studio displayed a provisional row, accepted its exact count and displayed
the empty result for a later query. The canonical installation still opens
its SQLite index. The test adapter supplies scope identity from the FIDX
receipt and cannot refresh, monitor, migrate, or remove scopes.
[Isolated Studio and real NTFS comparison](BENCHMARKS.md#file-intelligence-isolated-studio-and-real-ntfs-comparison).


## Stored observations

The Rust runtime stores versioned metadata in a private SQLite database at %LOCALAPPDATA%/ReflexCore/file-intelligence/index.sqlite3. On supported local filesystems the reader batches directory entries from a Windows directory handle, including stable file IDs, sizes, attributes and timestamps. The fallback uses ordinary directory enumeration and leaves unsupported identity fields unknown. Results retain original name spelling with locale-independent case-insensitive matching. The SQL store keeps one parent location per directory and bounded result pages.

The [index owner](../src/file_intelligence/store.rs) holds the file and directory handles until the connection closes. Only a scan of a selected local folder can initialize the database. Listing scopes on a fresh profile returns an empty list. A stale selection cannot create a store or turn an empty file into one. Read-only SQLite connections can still use WAL and shared-memory files for an existing index.

The runtime applies the current user's filesystem permissions and avoids following reparse points, offline entries, placeholder recall flags and known credential directories. Depth, scope and entry limits bound the work. Skips make coverage partial. A snapshot records observations made during a traversal. Cached results may differ from the current filesystem even when the previous scan completed. Fresh metadata checks first confirm the root identity when available, then re-open the selected entry for attributes and check its identity.

The index reports logical size per visible path, including accessible hard-link aliases. Volume capacity comes from a separate live Windows disk-space query. Physical allocation is unavailable in this version. Indexed sizes do not determine deletability or recoverable space. Growth compares two complete snapshots of the same identified scope and is unknown if that comparison is unavailable. Unsupported or corrupt databases fail closed and remain in place for recovery. The private index assumes the profile is protected from concurrent modification by other software. Scope removal removes active metadata without promising secure erasure of old database pages.

No models, network service, privileged volume access or external MCP tools participate in the metadata workspace. The Skill Library registers scoped search, metadata inspection and storage summary. The development Agent workflow combines the same native search and inspection in an explicitly selected scope. Development acceptance uses generated files to check source preservation, search, storage readback, cancellation and restart.

Opening an existing store never initializes it. The selected-scan initializer
rechecks the application ID, format version and absence of schema objects under
its write lock; a competing owner is not overwritten. Listing scopes reads the
optional monitor modes in one bounded join rather than probing separately per
scope. Starting Live Index builds its three helper indexes in one cancellable
transaction, after checking the selected root binding and current permission
again. A failed or interrupted build does not leave a partial set of indexes.
Stopping a watcher also interrupts SQLite work inside batch reconciliation.

The Studio worker publishes its first ordered page and computes the exact count in one SQLite read transaction. Both responses carry the request ID, scope, generation and page bounds. The legacy synchronous search operation and the registered snapshot skill keep their existing response contract. Closing the Studio request pipe interrupts either query phase. The worker limits native preview searches to 12 seconds and releases the snapshot on cancellation or delivery failure.

See the [source review](FILE-INTELLIGENCE-REFERENCES.md) and [runtime architecture](COGNITIVE-RUNTIME.md).
