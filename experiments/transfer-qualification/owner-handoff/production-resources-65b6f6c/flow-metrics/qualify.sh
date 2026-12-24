#!/usr/bin/env bash
set -euo pipefail
H=$(cd "$(dirname "$0")" && pwd)
R=$(cd "${1:?pass path to ReflexCore repo}" && pwd)
B=65b6f6cc73829d8c43834f1a9244beb88e55a288
D=$(mktemp -d "${TMPDIR:-/tmp}/flow-report-qualification.XXXXXX")
mkdir -p "$D/src"
git -C "$R" show "$B:src/flow.rs" > "$D/src/flow.rs"
cp "$D/src/flow.rs" "$D/original.rs"
(cd "$D" && git apply --check "$H/move-flow-metrics.patch" && git apply "$H/move-flow-metrics.patch")
cp -R "$H/harness" "$D/harness"
python3 "$H/extract.py" "$D/original.rs" "$D/src/flow.rs" "$D/harness/src"
cargo run --manifest-path "$D/harness/Cargo.toml" --locked --offline --release --quiet
