# Native File Intelligence snapshot experiment

This package builds a stand-alone Rust executable with no SQLite dependency. It
runs on Windows x64 and exercises a persisted metadata format in owned test
profiles. It has no Studio, scanner, watcher, installer or production-store
entry point.

The importer takes one bounded JSON Lines stream from a synthetic fixture. It
writes a new snapshot file and refuses to overwrite a path. Version 1 stores
scope and generation, directory references, ordered fixed-width rows and a name
arena, with a SHA-256 digest binding the header and payload. The reader opens an
immutable read-only file view, validates the digest, layout, strings and row
order before serving queries, and holds the file against ordinary writers and
replacement until that view closes.

Name-sorted searches use the order already stored in the snapshot. An exact
name bounds the key range. A substring scans the folded keys and name sorting
can return the first page before completing the count on that same generation.
Other kinds of sort compute the exact total while ranking and use a bounded
top-k heap or a compact vector of ordinals for deep pages. The wire replies
match the v144 first page and terminal frame shape on the tested queries.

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
commit are separate metrics. Snapshot allocation excludes the retained
reference file. Export timings include the reference read and IPC, so they do
not represent native enumeration or a direct index-build comparison.

The fixture exporter supplies unique row IDs from the existing primary key.
General import, source identity admission, scanner ingestion, runtime
cancellation under stalled output, deltas, recovery publication and migration
require their own qualification. The reader retains the mapping for its owned
process lifetime. Test cancellation can stop that process through its owner.
The fixture uses the default user permissions and leaves the canonical store
outside the experiment.
