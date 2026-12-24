# Batch independent verification: RGB transparency metadata

Base f47efd375dbeb8a7f0d00d98043e0bd40dc2b3de, `src/batch.rs` only.

The raw RGB sample stream does not uniquely determine displayed alpha: a PNG
`tRNS` chunk can mark one sample as transparent while IHDR remains RGB. The
existing readback decoder uses identity transformations by default. Its
header and row comparisons therefore accept an image with different decoded
RGBA output. The verifier intends to compare the exact decoded source pixels,
not just the stored RGB channels. The encoder writes explicit RGB or RGBA
and never needs `tRNS`, so reject that extra semantics-bearing chunk.

The supplied local test generates a lossless, opaque 2×1 WebP with pixels
`[10,40,80,45,33,99]`, then a valid CRC-protected PNG with RGB8, perceptual
sRGB, exactly the same RGB bytes, and tRNS selecting the first sample. A
separate PNG reader using EXPAND confirms the actual alpha sequence 0,255.
The original `Image::verify` incorrectly accepts it; the candidate rejects
it and still accepts a normal output of `Image::encode`. Existing three
image contract checks run unchanged. Red 3 passed/1 failed; green 4 passed.

This is a demonstrated failure of the independent image verification
boundary. It is not evidence that the present encoder intentionally writes
tRNS or that a third party can alter an exclusively owned Windows staging
file. Native NTFS publication, Windows resource sampling, and full worker
qualification remain separate.

## Reproduction (portable Linux)

```sh
export PATH=/tmp/reflex-rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin:$PATH
export CARGO_HOME=/tmp/reflex-cargo RUSTUP_HOME=/tmp/reflex-rustup
python make-harness.py red.rs
cargo test --locked --offline
python make-harness.py patched.rs
cargo test --locked --offline
rustfmt --edition 2021 --config skip_children=true --check patched.rs
```

The generator extracts the actual `active`, `inspect`, `Image` and tests
from the selected single-file source. Portable `media` shims reproduce the
small-image dimension and buffer checks, refusing >8M pixels instead of
probing Windows host headroom. The fixture uses 2×1 only. Pinned dependencies
are `png 0.18.1`, `image-webp 0.2.5`, matching the base lockfile.

No project files, live user storage, branches, Git commits or installed
runtime were modified. `batch.patch` is the proposed owner handoff.
