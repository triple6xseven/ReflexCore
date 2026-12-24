#!/usr/bin/env bash
set -euo pipefail
H=$(cd "$(dirname "$0")" && pwd)
R=$(cd "${1:?pass path to ReflexCore repo}" && pwd)
B=86a7f616e5687d5d364f6625624a842770183b58
D=$(mktemp -d "${TMPDIR:-/tmp}/handoff-readback.XXXXXX")
mkdir -p "$D/src" "$D/fixture"
git -C "$R" show "$B:src/handoff.rs" > "$D/src/handoff.rs"
cp "$D/src/handoff.rs" "$D/original.rs"
(cd "$D" && git apply --check "$H/stream-report-readback.patch" && git apply "$H/stream-report-readback.patch")
cp -R "$H/harness" "$D/harness"
python3 "$H/extract.py" "$D/original.rs" "$D/src/handoff.rs" "$D/harness/src"
cargo run --manifest-path "$D/harness/Cargo.toml" --locked --offline --release --quiet -- "$D/fixture"
