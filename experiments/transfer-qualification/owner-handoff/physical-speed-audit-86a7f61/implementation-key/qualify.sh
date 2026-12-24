#!/usr/bin/env bash
set -euo pipefail
H=$(cd "$(dirname "$0")" && pwd)
R=$(cd "${1:?pass path to ReflexCore repo}" && pwd)
B=86a7f616e5687d5d364f6625624a842770183b58
D=$(mktemp -d "${TMPDIR:-/tmp}/experience-key.XXXXXX")
mkdir -p "$D/source"
git -C "$R" archive "$B" src/skill_registry/experience.rs src/skill_registry/admission.rs src/skill_registry/saved_text.rs src/flow.rs src/local_files.rs src/task_integrity.rs src/observer.rs src/uia_actions.rs src/uia_actions/session.rs tools/ReflexCore-Fixture.ps1|tar -x -C "$D/source"
cp "$D/source/src/skill_registry/experience.rs" "$D/source/old-experience.rs"
(cd "$D/source" && git apply --check "$H/experience-implementation-key.patch" && git apply "$H/experience-implementation-key.patch")
cp -R "$H/harness" "$D/harness"
python3 "$H/extract.py" "$D/source" "$D/harness/src"
cargo run --manifest-path "$D/harness/Cargo.toml" --locked --offline --release --quiet
cargo run --manifest-path "$D/harness/Cargo.toml" --locked --offline --release --quiet -- concurrent
for i in {1..16}; do
    if (( i % 2 == 0 )); then order=cold-after; else order=cold-before; fi
    cargo run --manifest-path "$D/harness/Cargo.toml" --locked --offline --release --quiet -- "$order"
done
