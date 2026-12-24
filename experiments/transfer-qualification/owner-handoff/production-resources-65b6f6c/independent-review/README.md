# Independent review, exact main 65b6f6c

Generated benign fixtures only. No production changes, physical Windows UI or
model inference. Patch identities must be checked before combining with any
integration checkout. The Shelf fixture was regenerated via the committed
follow-on qualify-wire.py and preceding streaming patch; replace generated
src/main.rs with shelf-wire-adversarial.rs. The independent 14 image shapes
probe around 30,624-pixel conservative cap, all three timestamp/revision
encodings, exact alpha arithmetic, 6 invalid dimension headers and real
same-byte timestamp changes. Stub Selected/Stamp verify host boundaries only,
not Windows receipt authority. The native regression patch applies to exact
main and Python syntax compiles, but is not executed on Windows.

One nuance: an old wire-accepted 207x148 image (30,636 pixels) now shrinks to
206x147 because conservative reserve exceeds actual metadata overhead. Claim
unchanged only for old dimensions inside the conservative pixel cap, not all
prior accepted frames. This is a small intentional reserve tradeoff.

CLIP control: copy exact src/vision/clip/pixels.rs at main to before.rs and
apply final patch 256a82287c4c32a45e23a2b769b83560dfc74c4aead403413d9bda9bb0f2f2ed
for after.rs, compile clip-control.rs as parent in standalone release Rust
project. 256 asymmetric, boundary and max-size cases (every source size 1..112,
both RGB/RGBA), 38,535,168 exact f32 bits, 8 invalid refused. Legacy branch
size 113..224 retained. CPU timing output 9 alternating 15-call batches;
column maxima are maximum batch means, not request p95. New wide-image span
array adds fixed stack storage; no lower heap or process RSS claim.

Ollama control: extract exact fn identity prefix (new Projection block
included) through before async fn exchange; wrappers expose identify as
(digest,quantization) and request_model as model-only predicate. The 474
admission cases compare discarded malformed floats, depth, invalid surrogate
and control characters, duplicate/escaped keys and wrong retained-field types.
No HTTP, model execution, cancellation or Windows test in this fixture.
Projection retains full values for every field needed by non-null/type checks.

Desktop response transfer: independent rerun of current source-derived mocked
Flow harness, all 220 response and 59 Flow controls exact after eliminating
timing variation. Allocation counts exclude prebuilt inputs and report vector
setup; incremental live peak is not total RSS. No actual desktop action.

Skill experience cache uses exact raw identity text only for consecutive rows
within one SQLite SELECT snapshot. Malformed TEXT/type behavior falls back to
original conversion. Prior cache may coexist with a new parse on alternating
identities; report allocation traffic and worst-case/peak separately. Delta
byte-equal persisted readback plus independent digest and typed validation is
stronger than former ID-only reload, and the bounded counter preserves
serializer escaping; count transient SQLite memory separately from Rust.

Independent Delta 20,000-row current patch rerun: normal save/status/replace/
compare/forget parity, 9 negative and 2 actual overlimit refusals per arm;
coherent same-ID document substitution rejected/rolled back by candidate.
Replace peak Rust heap 17,244,180→10,345,646 bytes, CPU 92.26→55.23ms. However,
the compare serializer length-counter variant reduces allocated traffic
34.35→25.96MB while leaving peak 16,364,497 unchanged; CPU 93.37→137.42ms in
three noisy paired rounds. This is negative evidence against promoting the
compare-only change as an optimization absent a convincing repeat; separate it
from the verified save/readback improvements. SQLite peak unchanged.
Independent registry source-derived six tests passed.
