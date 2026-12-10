# Reflex File Intelligence

File Intelligence is a Windows Studio workspace for searching a saved local metadata index and reviewing storage. It is available in qualified development builds that include the workspace. The public Windows Preview 4 predates this feature.

1. Open **Studio â†’ File Intelligence â†’ Index folder or driveâ€¦** and select a folder on a fixed local drive.
2. Wait for the first snapshot. Use **Search** for a filename or combine the extension, file type, location, size, and date filters. Select a sort order and browse the results by page.
3. Use **Storage** for the largest indexed files and directories, file-type totals and recent files. Use **Activity** for the scan counts and **Statistics & Settings** for scope coverage, index size and management.

Select a result to inspect fresh metadata or copy the displayed path. The containing folder action requires a match between the cached and current file identity and metadata. Studio never opens a result file on its own.

**Refresh scope** takes another snapshot. The previous committed generation stays available while a refresh runs. **Stop indexing** requests cancellation of the owned worker. A cancellation before commit preserves the previous snapshot. **Remove scope** only removes index metadata. Source folders, file contents and shell preferences are read-only.

## Stored observations

The Rust runtime stores versioned metadata in a private SQLite database at %LOCALAPPDATA%/ReflexCore/file-intelligence/index.sqlite3. On supported local filesystems the reader batches directory entries from a Windows directory handle, including stable file IDs, sizes, attributes and timestamps. The fallback uses ordinary directory enumeration and leaves unsupported identity fields unknown. Results retain original name spelling with locale-independent case-insensitive matching. The SQL store keeps one parent location per directory and bounded result pages.

The runtime applies the current user's filesystem permissions and avoids following reparse points, offline entries, placeholder recall flags and known credential directories. Depth, scope and entry limits bound the work. Skips make coverage partial. A snapshot records observations made during a traversal. Cached results may differ from the current filesystem even when the previous scan completed. Fresh metadata checks first confirm the root identity when available, then re-open the selected entry for attributes and check its identity.

The index reports logical size per visible path, including accessible hard-link aliases. Volume capacity comes from a separate live Windows disk-space query. Physical allocation is unavailable in this version. Indexed sizes do not determine deletability or recoverable space. Growth compares two complete snapshots of the same identified scope and is unknown if that comparison is unavailable. Unsupported or corrupt databases fail closed and remain in place for recovery. The private index assumes the profile is protected from concurrent modification by other software. Scope removal removes active metadata without promising secure erasure of old database pages.

No models, network service, privileged volume access or external MCP tools participate in this workspace. The first increment refreshes on request. The Skill Library registers scoped search, metadata inspection and storage summary. Studio invokes these typed operations through the same native entry point a future cognitive consumer can use. Automatic monitoring, event reconciliation and general Agent access require separate qualification. The development acceptance runner uses generated files exclusively. It verifies source preservation, search and storage readback, cancellation, restarts and refresh before reporting performance.

See the [source review](FILE-INTELLIGENCE-REFERENCES.md) and [runtime architecture](COGNITIVE-RUNTIME.md).
