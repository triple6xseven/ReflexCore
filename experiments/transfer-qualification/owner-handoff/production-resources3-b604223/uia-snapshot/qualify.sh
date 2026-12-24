#!/usr/bin/env bash
set -euo pipefail
H=$(cd "$(dirname "$0")" && pwd)
R=$(cd "${1:?pass path to ReflexCore repo}" && pwd)
B=65b6f6cc73829d8c43834f1a9244beb88e55a288
D=$(mktemp -d "${TMPDIR:-/tmp}/uia-snapshot.XXXXXX")
mkdir -p "$D/src" "$D/original"
for name in privacy uia_explorer; do
    git -C "$R" show "$B:src/$name.rs" > "$D/src/$name.rs"
    cp "$D/src/$name.rs" "$D/original/$name.rs"
done
(cd "$D" && git apply --check "$H/typed-private-uia-snapshot.patch" && git apply "$H/typed-private-uia-snapshot.patch")
cp -R "$H/harness" "$D/harness"
python3 "$H/extract.py" "$D/original" "$D/src" "$D/harness/src"
cargo run --manifest-path "$D/harness/Cargo.toml" --locked --offline --release --quiet
