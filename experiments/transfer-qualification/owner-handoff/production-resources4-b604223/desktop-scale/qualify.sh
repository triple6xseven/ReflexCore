#!/usr/bin/env bash
set -euo pipefail
H=$(cd "$(dirname "$0")" && pwd)
R=$(cd "${1:?pass path to ReflexCore repo}" && pwd)
B=b604223f92fa3badcb3fac6b9eb2aa2946b49032
D=$(mktemp -d "${TMPDIR:-/tmp}/capture-scaling.XXXXXX")
mkdir -p "$D/src/bin/reflex-vision-capture"
git -C "$R" show "$B:src/bin/reflex-vision-capture/wgc.rs" > "$D/src/bin/reflex-vision-capture/wgc.rs"
cp "$D/src/bin/reflex-vision-capture/wgc.rs" "$D/original.rs"
(cd "$D" && git apply --check "$H/nearest-pixel-quotient.patch" && git apply "$H/nearest-pixel-quotient.patch")
cp -R "$H/harness" "$D/harness"
git -C "$R" show "$B:src/vision/rvf1.rs" > "$D/harness/src/rvf1.rs"
python3 "$H/extract.py" "$D/original.rs" "$D/src/bin/reflex-vision-capture/wgc.rs" "$D/harness/src"
cargo run --manifest-path "$D/harness/Cargo.toml" --locked --offline --release --quiet
