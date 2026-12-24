#!/usr/bin/env bash
set -euo pipefail
H=$(cd "$(dirname "$0")" && pwd)
R=$(cd "${1:?pass path to ReflexCore repo}" && pwd)
B=b604223f92fa3badcb3fac6b9eb2aa2946b49032
D=$(mktemp -d "${TMPDIR:-/tmp}/uia-session-frame.XXXXXX")
mkdir -p "$D/src/uia_actions"
git -C "$R" show "$B:src/uia_actions/session.rs" > "$D/src/uia_actions/session.rs"
cp "$D/src/uia_actions/session.rs" "$D/original.rs"
(cd "$D" && git apply --check "$H/coalesced-session-frame.patch" && git apply "$H/coalesced-session-frame.patch")
cp -R "$H/harness" "$D/harness"
python3 "$H/extract.py" "$D/original.rs" "$D/src/uia_actions/session.rs" "$D/harness/src"
cargo run --manifest-path "$D/harness/Cargo.toml" --locked --offline --release --quiet
