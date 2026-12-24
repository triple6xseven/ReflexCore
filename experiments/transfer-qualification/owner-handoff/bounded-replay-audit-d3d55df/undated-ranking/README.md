# Unknown day membership in indexed log ranking

Owner handoff against `d3d55df1daa354382b0588237f1b29afb360080b`. Neither applied to the production branch nor installed. Pair the Rust change with the Studio response handler. Patch SHA-256: `a5e6318bc8c2cff9a7c95094cfc9ae679083a0f265b1a1d90066ed07f7a2b450`.

The scanner's `windows::milliseconds(0)` returns `None`. A regular entry with a known size need not increment `scan_walk`'s skip count when the modification time is absent. Thus complete directory enumeration is not complete date evidence. In Agent's day selector, both comparisons with SQL NULL evaluate as unknown and remove the row before the aggregate can see it.

Minimal counterexample: an otherwise complete selected scope contains only one regular `.log` with NULL modification time. The old rank is `none, 0`; Studio reports “No .log files modified today in this snapshot.” Two-row variant: add a known 10-byte log inside the day; if the undated log is 20 bytes, the old rank forwards the 10-byte entry for independent verification. Reopening that entry can confirm its own metadata but cannot establish whether the larger undated entry is eligible. We did not reproduce a physical Windows device emitting the unavailable time, or perform a UI selection.

The aggregate now counts possible and dated matches in one read snapshot. If they differ, an explicit `undated` reply carries neither an exact count nor a file. Even a small undated log leaves the *count* uncertain. Otherwise size validation, tie detection, scope checks, physical verification, cancellation, deadline and final-day check remain as before. No migration or per-file probe.

Reproduce with Python 3 and Cargo (cached rusqlite 0.43.0 or a normal crates installation):
```sh
python3 qualify.py /path/to/ReflexCore /new/empty-fixture-path
cd /new/empty-fixture-path
cargo run --offline
```
The script extracts both ranking functions from the base and candidate, the actual SQLite schema and SELECT/JOIN constants, and the production FILETIME conversion. SQLite rows are generated and rolled back per case. The decoder only reads the selected row ID; there is no claim of physical verification or UI automation. A separate enumerative oracle checks ordered sequences of length 0–3 from 12 row types (bounds, unknowns, invalid sizes, ties, directory, scope and extension controls).

Run: bundled SQLite 3.54.1; baseline 1,111/1,885, candidate 1,885/1,885; 774 cases had unresolved membership. Both versions interrupted on an armed SQLite progress callback; transaction rollback and subsequent ordinary query succeeded. All current Studio C# sources plus the project's linked sources compiled with Roslyn against .NET Framework 4.8 reference assemblies. No physical Windows/native GUI or installer qualification.

Integrator: on Windows generate a complete indexed fixture containing a nullable modified timestamp, assert unknown-day copy and no Reveal target, then reindex with known times and verify the ordinary unique-winner route remains selectable. Do not select or inspect real user files.
