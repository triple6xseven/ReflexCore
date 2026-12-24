# Independent review, exact main 65b6f6c

Generated benign data only; no production writes, model payloads, Windows
installation or COM interaction. The campaign statement-cache patch is
**REJECTED**, not an integration recommendation. All 1,045 read-only SQLite
receipt controls match, including pinned WAL snapshot before/after writer
terminal commit, absent ledger without creation, malformed schema and u64
overflow. But 256 confirmations CPU median 1.242→2.132ms; SQLite tracked peak
delta 0→11,640B and retained delta 0→3,232B, with same 2,570 authorizer
callbacks despite cached statement path. Smaller workloads regress too. The
authorizer counts compile/re-authorization callbacks, not physical DB I/O or
proof of prepare count. SQLite memory counters exclude total process RSS.
Do not promote. Reproduce in a new scratch by applying the rejected patch
to exact src/neural_runtime/campaign.rs, run campaign-extract.py with base,
candidate and harness src folder, build campaign-fixture.rs as main.rs
using rusqlite 0.43 bundled/hooks and serde_json 1.0.154; run with a new
non-existing fixture directory. The authorizer wrapper is fixture-only.

Root recovery digest patch SHA256 1f38c3d60c0d3052abc6362baf0ad78759331eded9e4e71af87da02d5ad63a6e
applies to exact main. Independent 4,096 generated packet digests match
legacy Value Display after removing top-level arrivals; nested arrivals
remain significant; nonobject refused four times and source packet unchanged.
Build snapshot-control.rs with extracted unchanged snapshot_digest function
(in digest.rs exposed pub(super)), serde, sha2 0.10.9 and serde_json 1.0.154.
**Feature boundary:** serde_json Map::remove switches to swap_remove with
preserve_order, so the former clone/remove would reorder keys differently
than streaming original iteration order. Current project uses default
sorted map; if dependency features change, requalify before using stored
cursor digests. Source inspection confirms the conditional behavior;
optional indexmap dependency unavailable offline, so this alternate
feature combination was not compiled.

Desktop patch hash 02ee5aa077a13dd55966e5a0e91e2f5a80e1768c2ae2616c39184f712b5c1dc0
exact-source portable rerun: 90,464 bool/provider-getter-order comparisons,
plus live value change. Use owner's extract.py and replace harness main
with uia-adversarial.rs. Extra 41 alternating rounds each for 1, 32, 8192
nodes. BSTR Display source (windows-strings 0.5.1) decode_utf16 replacement
semantics and contextual Unicode preserved; actual provider values never
cached. Eager prep adds two allocations (45 bytes) for Unicode path misses
even when all provider getters bypassed; single-node miss CPU regresses,
broad traversal substantially improves. Report separately, no native COM
or whole-application latency claim.

Scanner final patch hash c4c1856e86b8cf595a39784221ce83182b2dcb8e38265a29ec534766dc6dc8ae
independent owner-source harness rerun (earlier pin 9e0212fc; final windows.rs
byte identical, local_files.rs only formatting/trailing commas outside guard) with zero benchmark rounds retains
1,113,492 name guard/fold and 4,243 observation parity, real owned Stop/
replacement controls and fallback metadata. The ASCII device and exclusion
rules preserve Unicode suffix/no-follow/metadata behavior; no Windows
GetFileInformationByHandle performance result claimed.

CLIP final projection-only patch hash 4087b3454e3ef5da9702d520ceeb9328e75b66522c6e6cd052f53c78529532e0
applies to exact main; its read_projection helper is byte-identical to the
independently tested after-chunk source. 29 exact projection
read/error cases including arbitrary f32 bit patterns, short chunks,
Interrupted, truncation/oversize/header/error incl EOF; 91 vocabulary
UTF-8/CRLF/duplicate/failure cases apply **only to the rejected streaming-vocab
alternative**, not final. Reproduce using actual owner extract.py
or equivalent exact before/after projection and vocab helpers exposed as
before_projection/read_projection/before_vocab/read_vocab in parsers.rs;
standalone package-adversarial.rs. No real weights. Hash verification,
existing cancellation boundaries and pinned handles remain separately in
the production callsite, not simulated authority here. Deferred vocab read
may change relative error timing on an I/O failure; carry can reach the
entire pinned vocabulary under a giant line, so memory claims require
the actual admitted shape, and each reader has an additional fixed stack
buffer. No universal peak RSS or model speed claim.
