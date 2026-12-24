#!/usr/bin/env bash
# Requires the matching Windows GNU cross toolchain and crate cache.
set -euo pipefail
H=$(cd "$(dirname "$0")" && pwd)
R=$(cd "${1:?pass path to ReflexCore repo}" && pwd)
B=b604223f92fa3badcb3fac6b9eb2aa2946b49032
D=$(mktemp -d "${TMPDIR:-/tmp}/capture-windows-check.XXXXXX")
git -C "$R" archive "$B" Cargo.toml Cargo.lock src/bin/reflex-vision-capture.rs src/bin/reflex-vision-capture/wgc.rs src/vision/rvf1.rs | tar -x -C "$D"
(cd "$D" && git apply --check "$H/nearest-pixel-quotient.patch" && git apply "$H/nearest-pixel-quotient.patch")
# Isolate this actual helper from other runtime areas. Keep package version,
# dependency versions and Windows features intact; this library exposes only
# the identical RVF1 module consumed by the capture binary.
sed -i '/^default-run/d' "$D/Cargo.toml"
printf '#[path="vision/rvf1.rs"]\npub mod rvf1;\n' > "$D/src/lib.rs"
cargo check --manifest-path "$D/Cargo.toml" --offline --locked --tests --target x86_64-pc-windows-gnu --bin reflex-vision-capture
