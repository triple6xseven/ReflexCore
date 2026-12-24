# Batch readback: cancel before the effect, verify after it

Owner candidate for baseline `f47efd375dbeb8a7f0d00d98043e0bd40dc2b3de`, one production path `src/batch.rs`. Patch SHA-256 `101373e8ffc4f79321a6c8c1625c1138394550cb5b73c0b152de80ddf6ff774f`. Applies independently of the earlier PNG validation patch. Not integrated or activated.

## Why

After staging but before publishing a PNG, the worker digested the complete staged object, and then the original source again, without polling its existing cancellation token inside either readback digest. A later check already prevented a known cancellation from reaching the normal publication path: this is unnecessary I/O and delay, not evidence that the old path published after Stop. The same reader also verifies a file *after* publication; abandoning that check would discard useful knowledge of a completed effect.

Both precommit readbacks now poll before opening, between bounded reads (including short reads and interrupted reads), and around the EOF probe. On the other side of the commit boundary the caller deliberately passes an unconditional continuation. Identity, length, exact-byte SHA-256, end-of-file, decoded image checks, and existing Shelf call semantics are retained. The local preview also rechecks cancellation before returning ready. This does not preempt a kernel call in progress, interrupt arbitrary decode/driver work, or assert a physical Windows Stop-time bound.

## Differential proof

Same 4 MiB generated file and same injected stop at the first read:

| Reader | Old digest | New precommit digest |
| --- | ---: | ---: |
| 32 KiB maximum read | 4,194,304 bytes, 129 calls (includes EOF), completed digest | 32,768 bytes, 1 call, cancelled |
| 19-byte short reads | 4,194,304 bytes, 220,801 calls, completed digest | 19 bytes, 1 call, cancelled |

The byte counts measure the instrumented reader boundary, not OS-level device traffic. In both versions the postcommit control consumed all 4 MiB despite Stop, matched the expected hash, and rejected trailing bytes. Tests also cover already-stopped, interruption, stop during EOF observation, short file, empty file, and known SHA-256 of abc. Baseline 5/10; candidate 10/10. The missing preview terminal poll is visible at its call site; these portable tests exercise the digest, not a synthesized full preview. Production patch includes a native Rust short-read regression. No user media or Windows session was used.

## Reproduce

From a disposable checkout of that baseline, apply the patch only after extracting the baseline file. The harness compiles the target digest function bodies directly from each source; only the outer File implementation is a counted reader around a real generated disk file.

```sh
# Run from a scratch copy of this handoff directory; set SRC to the disposable checkout.
mkdir -p src
cp "$SRC/src/batch.rs" baseline.rs
git -C "$SRC" apply --check "$PWD/batch-readback-phase.patch"
git -C "$SRC" apply "$PWD/batch-readback-phase.patch"
python3 extract.py baseline.rs
CARGO_TARGET_DIR=target-before cargo test --locked -- --nocapture # five expected failures
python3 extract.py "$SRC/src/batch.rs"
CARGO_TARGET_DIR=target-after cargo test --locked -- --nocapture  # ten expected passes
```

Owner acceptance: in Windows CI run the Batch tests, then verify a cancellation during an actual large-file conversion leaves no newly published output and that an already published output still gets verified on disconnect. The small Linux fixture models Stop using the same sticky flag but does not run the Windows installer, UI, publication, or device path.

Qualification: the full unmerged candidate type-checked with cargo check --offline --locked --tests --target x86_64-pc-windows-gnu (11.75 s warm); no native Windows execution.
