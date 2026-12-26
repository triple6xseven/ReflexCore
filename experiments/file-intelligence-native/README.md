# Native File Intelligence snapshot experiment

This package builds a stand-alone Rust executable with no SQLite dependency. It
runs on Windows x64 and exercises a persisted metadata format in owned test
profiles. It provides bounded native watcher commands for explicitly selected
NTFS fixtures. Studio, the Windows installer and the production store do not
use this executable.

The importer takes a bounded JSON Lines stream from a generated fixture or an owned scan export. It
writes a new snapshot file and refuses to overwrite a path. Version 1 stores
scope and generation, directory references, ordered fixed-width rows and a name
arena. Version 2 moves folded names into a packed byte lane with a 32-bit end
offset per ordinal. The same ordinal addresses its 52-byte metadata row, which
holds no additional search key. A display name that equals its folded key
uses the key bytes. A SHA-256 digest still binds the header and payload. The reader opens an
immutable read-only file view, validates the digest, layout, strings and row
order before serving queries, and holds the file against ordinary writers and
replacement until that view closes. The experimental serve-remap mode performs
the same validation, then opens a new view on the still-pinned file handle.
This drops the validation mapping from the process and keeps the full integrity
contract. The lifetime peak includes validation, and Windows may retain file
pages in its system cache. Both framed serving modes share the production
request/reply transport: a single admitted request, bounded frames, one
12-second query-and-delivery deadline, and retirement on EOF, overlapping
requests or ambiguous pipe writes. The mapping remains pinned throughout
each serving session. Existing sequential requests use the same P/F/E wire
format; a benchmark owner should await the terminal frame before sending
another request. Oversized responses still retire the native session rather
than changing its diagnostic contract. No snapshot
format, remapping rule, or import contract changes. Rebuild a v1 fixture from the same authorized export
to read version 2. The v2 executable refuses v1 snapshots.

The v2 importer writes directories, key offsets, metadata rows and the arena
in bounded buffers through one output handle. Packed keys wait in fixed-size
memory chunks because their final position depends on the arena length. The
importer reads back and digests the completed payload before writing the header.
The writer caps logical snapshot bytes at the smallest of the 512 MiB format
limit, the caller's available space on the destination volume at admission,
and the optional `build <snapshot> --max-snapshot-bytes <bytes>` limit. It
rejects an oversized fixed layout before creating a staging file and checks
variable-size data during import. The available-space check is advisory.
It does not reserve clusters or account for all filesystem metadata.

The writer uses one same-directory staging file. It writes and syncs that
file before publishing the held file by a Windows rename without replacement.
Caught write, sync and rename failures leave the destination untouched.
The writer marks its own staging file for removal through the held handle.
An abrupt process termination can leave an unserved `.fidx-partial` file.
If the OS reuses that writer PID, a new writer tries up to eight exclusive
staging names. Occupied names are never opened, adopted, or deleted. If all
eight are occupied, the request fails without publishing; unrelated errors
stop immediately. The fixture owner is responsible for identifying and
removing its interrupted files. This experiment does not replace existing snapshots or qualify
directory-entry durability across system power loss.

An opt-in source binding in the import header produces version 3. Supply the
same `volume` field as the Windows scanner (16 lowercase hexadecimal digits)
and a `root_binding` object with `file_id` (32 lowercase hexadecimal digits)
and `coverage` (`complete` or `partial`). The version 3 header adds 20 bytes.
The existing SHA-256 covers both new fields, the other header fields and the
entire payload. A version 2 import without the binding retains its byte layout.

Use `refresh <previous> <snapshot>` to publish a successor to a new path.
Refresh fully validates and retains the preceding snapshot, checks the same
scope, path and source identity, and requires the next generation. The writer
pins the local source and its ordinary directory ancestors against rename while
it imports. It verifies the source path again after syncing and holds the pins
through the existing no-replace publish. Coverage records the supplied
scanner observation. It does not prove that the imported rows still describe
the current directory.

All supported formats remain queryable as cached observations while the source is
unavailable or replaced. A version 2 snapshot cannot authorize a refresh
because it lacks a source binding. The fixture verifies the previous filename,
file identity, checksum and cached query after interrupted or refused refresh.
No active-generation pointer, watcher or automatic rollback is introduced.

### Direct Windows scan

`scan <root> <snapshot> <scope> 1` writes the first timed source-bound
generation. `refresh-scan <root> <previous> <snapshot> <scope> <generation>`
checks the exact root identity, volume and adjacent generation. The source and
destination directories must be disjoint. The commands reuse the production
Win32 traversal and feed typed rows to the same FIDX snapshot writer. This
path needs neither a SQLite database nor a JSONL export. The experiment keeps
a private row buffer for sorting and refuses work above 100,000 collected rows
and directory IDs combined or 16 MiB of estimated string payload. The payload
limit excludes allocator and snapshot-writer overhead.

The test owner holds stdin open during scanning and writing. The
`ready_to_publish` checkpoint provides a fresh challenge on stderr. To authorize
the staged rename, reply with ASCII `P` followed by the 16 raw challenge bytes.
A closed pipe, an incorrect response or a timeout leaves the previous
generation in place. The normal FIDX write checks and full reader
verification still apply. The test command reports an observation receipt on
stdout after publication. If the receipt is lost after the rename, the owner
must reopen the intended generation before considering another operation.

The qualification uses disposable NTFS fixtures. Studio, live FIDX
reconciliation, active-generation selection and production defaults are
outside this experimental entry point.


### Managed generations in one private scope

`scope-init <root> <new-directory> <scope>` creates a dedicated NTFS
directory with a binding to the exact source and storage identities.
`advance <root> <directory> <scope> <expected-generation>` reuses the direct
scanner. Use expected generation zero to start an empty scope. Pass the
current generation for subsequent observations. These commands produce
FIDX v5 snapshots. A token in the checksummed header binds each snapshot to
its scope directory. Existing individual v2–v4 files remain readable.
JSON Lines import does not assign managed ownership.

A new generation becomes visible at the synced, no-replace rename to its
canonical name. Writers may prepare simultaneously. The scope descriptor
is opened exclusively for final revalidation and the rename, so an older
expected generation cannot be published after another writer advances.
The owner replies to the same synchronized-stage challenge before commit.
EOF or interruption before commit keeps the previous pair. If the receipt
is lost after commit, reopen the scope before deciding what to do next.

`active <directory> <scope>` opens one validated adjacent pair under the
same lease. It reports empty and first-generation scopes separately.
It refuses a corrupt, misnamed, mixed-scope or unowned current pair.
It never silently selects an older generation after corruption.
The lease is released after reading the response data and closes on
process exit.

`serve-pinned <directory> <scope> <generation>` serves cached search frames
for exactly one known retained generation. It opens the bound scope and the
canonical generation filename under the lease and checks snapshot integrity,
token, root and generation before serving. It neither enumerates siblings nor
claims to know the current head. Thus an over-budget directory can still
serve a prior receipt's generation; `active`, writes and retention still
refuse an ambiguous directory. A missing, invalid or retired file is an
error, not permission to fall forward or back. A request for another generation
cannot retarget an open session.

`retain <directory> <scope> <expected-generation>` is explicit maintenance.
It keeps the newest three generations and verifies every canonical entry
before retiring any older one. Each retirement validates and marks the same
Windows file handle for deletion. A reader pin defers that and all newer
deletion candidates. Unknown names and stages are untouched. Admission
pauses at eight committed generations until retention frees capacity.
This cap covers committed files; concurrent writers may still allocate stages.
The directory scan inspects at most 64 total entries, including unrelated
names and abandoned stages. If the directory is over budget, both `active`
and `retain` refuse without modifying it; retention cannot clean up the
entries behind this refusal. Keep the scope directory private. Checksums bind
integrity, and the scope token distinguishes managed files from ordinary imports. This
experiment does not authenticate a hostile writer that already has access
to its private files. It does not repair externally removed generations,
recover whole-volume power loss, reclaim abandoned stages or alter the
Studio index. Interruption before the initial scope binding is published can
leave an uninitialized directory that the managed commands refuse rather
than treating it as an empty scope. A new `scope-init` needs a new directory.

### Notification samples and explicit resume

`watch-check <root> <directory> <scope> <generation>` binds the expected
committed generation and exact source directory, then samples the shared
Windows directory watcher for up to two seconds. A change or notification gap
requires reconciliation. A replaced or unavailable source is unavailable.
An idle sample means the worker observed no hint during that window. It does
not certify a cached snapshot as fresh or make a claim about a prior gap.

`resume <root> <directory> <scope> <generation>` fully re-enumerates the
source using an already armed watcher, regardless of earlier events. The
existing confirmed publication and exclusive generation check still apply.
A delivered change or loss at the final pre-rename sample aborts publication
and preserves the old committed pair. An accepted successor records one
completed observation at its stored scan time. There is no persistent worker,
automatic retry or guarantee of continuous freshness across the scan and
subsequent source changes.

### Bounded monitoring controls

On one initialized private NTFS scope in the current Windows session,
`monitor-status <root> <directory> <scope>` reports the persisted mode,
control revision, active generation and current watcher status. A scope
with no saved control initially reports Stopped. An explicit Start or
Resume uses `monitor-run <root> <directory> <scope> <generation> <revision>
<start|resume>`. It arms the existing native watcher before a full scan.
The existing publication challenge still applies. After publishing, the
foreground worker observes that generation for up to 30 seconds.

`monitor-pause <root> <directory> <scope> <revision>` and
`monitor-stop <root> <directory> <scope> <revision>` save the requested mode
and revoke the older control revision. Neither starts a process. Resume is
explicit for a paused or previously enabled scope. A stopped scope
requires Start. A staged worker cannot publish after its revision is
revoked. While enumerating or waiting for the publication challenge, it
may still take time to exit. The challenge wait is bounded to 15 seconds.

A shared NTFS scope lease serializes control changes and snapshot
publication. An OS mutex bound to the private scope prevents two monitoring
owners in the same Windows session. A lost owner, an observed change, a
notification gap or an expired window leaves an enabled scope Stale. A
replaced source reports Unavailable while preserving the chosen mode. An
idle one-shot probe cannot clear a gap. Monitoring describes a live owner
and the exact generation it observed. Read coverage and observation time
from the validated snapshot pair.

The private control log is bounded to 128 KiB and reserves capacity for
Pause and Stop before admission. This logical reserve does not reserve
disk blocks. A malformed tail fails closed for monitoring and preserves
read access to the committed pair. On a write or sync error, reread the
persisted mode before treating a control change as durable. Manual
`advance`, the one-shot `resume`, and `active` remain available separately.
The control log assumes its private directory stays application-owned.
There is no automatic monitor restart, journal repair, cross-session
qualification or Studio integration in this experiment.

### What changed between two committed observations

On an initialized private managed scope, `advance-changes <root> <directory>
<scope> <expected-generation>` uses the ordinary staged scan and final
watcher check. It captures explicit single-link evidence for eligible files
through read-attributes-only NTFS handles. Every successful witness matches
the enumerated volume and file ID. It uses neither the contents nor live
evidence at comparison time. Entries without an exact observation retain
unknown link status.

This opt-in path writes version 6. The bounded arena offset leaves one bit
available to bind the single-link witness inside the sealed row. Older
snapshots remain readable, and ordinary scans and the importer keep their
existing format and work. A standalone v5 reader refuses v6. The additional
metadata opens are restricted to this explicit scan option.

`changes <directory> <scope> <generation> <offset> <limit>` reads the exact
adjacent managed observations with both full checksums and scope bindings
verified. Keep the owner input open while reading the JSON reply. Closing it
requests cancellation between bounded work stages. The response includes
both observation times and coverage, exact category totals, and at most
128 requested rows. A new head rejects requests for an older page. The
first generation has no comparison baseline. An oversized relative path
refuses the requested page. The comparison accepts up to 200,000 total rows
and materializes relative paths only for its output page.

A known stable identity observed at a changed path can be classified as
moved or renamed. For files, both observations must establish a single
link and compatible creation time. Visible multiple aliases and missing
single-link evidence produce Uncertain. A replaced object at the same path
is distinct from a change of name. A partial observation prevents confident
directional claims. Matching identities and paths can still report
metadata changes with limited coverage.

Missing means the path was absent from the later recorded observation.
Two snapshots do not establish which NTFS operation occurred between them,
whether a missing object exists elsewhere, or whether the source is fresh
now. A directory move can change its descendants' observed paths too.
Metadata differences do not verify a content edit.

### Reading two committed observations

A source-bound import may carry an explicit positive `observed_utc_ms` from
the completed scanner observation. This makes a version 4 file, adding eight
bytes to the header. The existing full checksum covers the time and the other
source fields, and the same staged sync and no-replace rename publish the file.
The importer preserves the supplied observation time. The owner must bind it to
the trusted scanner generation. The importer cannot authenticate the scanner
from the timestamp alone. File timestamps and import time carry no such claim.

`pair <current>` and `pair <previous> <current>` return one framed description
of the explicitly selected snapshots. The reader validates each entire file
and keeps read-only handles pinned through the reply. A pair must have equal
scope, root path, volume and physical root identity, with adjacent generations.
Order comes from generation numbers even when the wall clock moves backwards.
`complete` describes the coverage of the two historical observations.
`limited_coverage` carries partial coverage and cannot support a confident
absence claim. Missing, incompatible or untimed predecessors report
`no_baseline`. A corrupt selected snapshot fails validation. The operation
does not inspect source paths, discover the active generation or compare rows.

Version 2 and 3 files still open using the existing search and content rules.
Imports without an observation time continue to produce the existing format.
An older snapshot with unknown time cannot form a timed baseline. Experimental
files are kept outside the production store. The installed Studio continues to
use its existing SQLite index until native ingestion, live and stopped lifecycle,
generation selection, old index compatibility and resource regression gates
are qualified separately.


### Selected text content

`content <snapshot>` accepts one existing length-prefixed JSON request with
`scope`, `generation`, `ids`, `terms` and optional
`modified_since_utc_ms`. Keep it within a local, explicitly authorized
selection. The command accepts 1–16 distinct FIDX v3 row IDs for ordinary TXT
or Markdown files of at most 64 KiB each and 1–8 distinct whole-word keywords.
Independent callers may supply a lower bound on modification time. The
terminal frame returns each eligible selected ID, its live content SHA-256,
counts for the requested terms found, and a match when all keywords occur.
A row before the date filter adds to the skip count without reading its body.

The existing full snapshot validation still runs first. The reader pins the
bound root and ordinary source ancestors, checks file attributes before data
access, then reopens the inspected object rather than its path. This uses the
same metadata witness as installed File Intelligence: the volume, file
identity, size, known creation and modification times, attributes and unique
link are checked before and after reading. It rejects ambiguous IDs, reparse
descendants, hard-link aliases, unavailable or changed indexed metadata,
unsupported encodings and control-character content. A failure emits no result frame. The hash describes bytes read now.
The metadata scan does not attest historical content or equality between
byte sequences with the same metadata.

The command uses local Unicode whole-word matching and stores no content
index. It returns neither the file body nor unrequested terms. Treat results
and content hashes as private. This experiment is outside the production
engine and Studio.

Name-sorted searches use the order already stored in the snapshot. An exact
name bounds the key range. With a path filter, ranges smaller than the directory
catalogue test only the candidate rows’ parent keys (zero for a missing exact
name); broad ranges reuse a single deadline-checked directory mask.
A substring scans the folded keys and name sorting
can return the first page before completing the count on that same generation.
Other kinds of sort compute the exact total while ranking and use a bounded
top-k heap or a compact vector of ordinals for deep pages. When a deep
offset is near the end of the candidate range, keep at most its final 256
ranks instead, provided this costs no more than storing all ordinals. Filtering
can shorten the suffix; an out-of-range request counts without ranking rows.
Filters read only the fields they apply, and ranking reads the selected sort field and row ID.
Paths use the folded directory and filename keys. The reader decodes complete
rows only for returned entries. These queries use the same validated snapshot
and match the v144 first-page and terminal frames on the tested workloads.

Use the qualified v144 executable as the reference. The benchmark harness
seeds an isolated SQLite fixture and exports the same generation to the native
format. Its second profile contains no SQLite state. The offline check moves
the owned fixture's SQLite files aside and starts a fresh native reader.

```powershell
cargo test --locked --manifest-path experiments/file-intelligence-native/Cargo.toml
cargo build --release --locked --manifest-path experiments/file-intelligence-native/Cargo.toml
py -B tasks/Measure-FileIntelligence-Native.py experiments/file-intelligence-native/target/release/reflex-file-index-native.exe <exact-v144-reflexcore.exe> --rows 100000 --samples 21 --cold-samples 7
```

The measured boundary is the framed native process, from request to first
page and terminal result. Cold samples include process startup with the system
file cache left in its normal state. Windows user-mode working set and private
commit are separate metrics. The standby snapshots are separate experimental artifacts. Snapshot allocation
and temporary coexistence with the reference files are reported separately. Export timings include the reference read and IPC, so they do
not represent native enumeration or a direct index-build comparison.

The fixture exporter supplies unique row IDs from the existing primary key.
General import, source identity admission, scanner ingestion, runtime
cancellation under stalled output, deltas, recovery publication and migration
require their own qualification. The reader retains the mapping for its owned
process lifetime. Test cancellation can stop that process through its owner.
Scoped block verification was explored separately on a synthetic exact-search
witness with a trusted manifest root. An unrelated cold-block error stayed
undetected until a dependent query. Both v2 serve modes keep whole-file
validation. The fixture uses the default user permissions and leaves the canonical store
outside the experiment.
