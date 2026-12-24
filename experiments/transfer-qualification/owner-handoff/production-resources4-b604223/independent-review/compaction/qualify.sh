#!/bin/bash
set -euo pipefail
repo=$1
here=$(cd "$(dirname "$0")" && pwd)
base=b604223f92fa3badcb3fac6b9eb2aa2946b49032
work=$(mktemp -d "${TMPDIR:-/tmp}/compact-packet.XXXXXX")
mkdir -p "$work/fixture/src" "$work/source/src"
git -C "$repo" show "$base:src/dev_context.rs" > "$work/source/src/dev_context.rs"
cp "$work/source/src/dev_context.rs" "$work/source/before.rs"
[[ $(sha256sum "$work/source/before.rs"|cut -d' ' -f1) = 109fd30feb448d7f2b475ce5f6d56dde6126d20dc280c3e9a9900120cab10ac7 ]]
(cd "$work/source" && patch -p1 < "$here/compact-packet.patch")
cp "$work/source/src/dev_context.rs" "$work/source/after.rs"
[[ $(sha256sum "$work/source/after.rs"|cut -d' ' -f1) = 6cc850ea3784562da397f867288e6dfc683927cd4904066a21e0065dda609550 ]]
cp "$here"/{Cargo.toml,Cargo.lock} "$work/fixture/"
cp "$here/main.rs" "$work/fixture/src/"
python "$here/extract.py" "$work/source" "$work/fixture/src"
(cd "$work/fixture" && cargo run --locked --offline --release > "$work/cpu.csv" && cargo run --locked --offline --release --features counted > "$work/alloc.csv")
echo "Results: $work"
