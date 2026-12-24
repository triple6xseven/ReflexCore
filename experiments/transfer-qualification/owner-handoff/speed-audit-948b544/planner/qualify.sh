#!/usr/bin/env bash
set -euo pipefail
H=$(cd "$(dirname "$0")" && pwd)
R=$(cd "${1:?pass path to ReflexCore repo}" && pwd)
B=948b54412b53c85e5e79190c6c8f917cc3157e3b
D=$(mktemp -d "${TMPDIR:-/tmp}/planner-qualification.XXXXXX")
mkdir -p "$D/src/agent"
cp -R "$H/harness" "$D/harness"
git -C "$R" show "$B:src/agent/planner.rs" > "$D/src/agent/planner.rs"
cp "$D/src/agent/planner.rs" "$D/harness/src/before.rs"
(cd "$D" && git apply --check "$H/single-state-planner.patch" && git apply "$H/single-state-planner.patch")
cp "$D/src/agent/planner.rs" "$D/harness/src/after.rs"
cargo test --manifest-path "$D/harness/Cargo.toml" --locked --offline --quiet
cargo run --manifest-path "$D/harness/Cargo.toml" --locked --offline --release --quiet
