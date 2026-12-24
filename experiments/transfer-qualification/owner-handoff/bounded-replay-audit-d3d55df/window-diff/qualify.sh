#!/usr/bin/env bash
set -euo pipefail
H=$(cd "$(dirname "$0")" && pwd)
R=$(cd "${1:?pass path to ReflexCore git repository}" && pwd)
B=d3d55df1daa354382b0588237f1b29afb360080b
D=$(mktemp -d "${TMPDIR:-/tmp}/window-compare.XXXXXX")
mkdir -p "$D/src"
git -C "$R" show "$B:src/window_diff.rs" > "$D/src/window_diff.rs"
git -C "$R" show "$B:src/privacy.rs" > "$D/privacy_in.rs"
cp "$D/src/window_diff.rs" "$D/before.rs"
(cd "$D" && git apply --check "$H/borrow-window-diff.patch" && git apply "$H/borrow-window-diff.patch")
cp "$D/src/window_diff.rs" "$D/after.rs"
export QUAL_SOURCES="$D"
cargo test --manifest-path "$H/harness/Cargo.toml" --locked --offline --quiet
cargo run --manifest-path "$H/harness/Cargo.toml" --locked --offline --release --quiet
