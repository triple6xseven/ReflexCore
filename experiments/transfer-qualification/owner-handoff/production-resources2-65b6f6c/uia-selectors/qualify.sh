#!/usr/bin/env bash
set -euo pipefail
H=$(cd "$(dirname "$0")" && pwd)
R=$(cd "${1:?pass path to ReflexCore repo}" && pwd)
B=65b6f6cc73829d8c43834f1a9244beb88e55a288
D=$(mktemp -d "${TMPDIR:-/tmp}/uia-selectors.XXXXXX")
mkdir -p "$D/src"
git -C "$R" show "$B:src/uia_actions.rs" > "$D/src/uia_actions.rs"
cp "$D/src/uia_actions.rs" "$D/original.rs"
(cd "$D" && git apply --check "$H/prepared-uia-selectors.patch" && git apply "$H/prepared-uia-selectors.patch")
cp -R "$H/harness" "$D/harness"
python3 "$H/extract.py" "$D/original.rs" "$D/src/uia_actions.rs" "$D/harness/src"
cargo run --manifest-path "$D/harness/Cargo.toml" --locked --offline --release --quiet
