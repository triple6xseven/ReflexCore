#!/bin/bash
set -euo pipefail
repo=$1
here=$(cd "$(dirname "$0")" && pwd)
base=b604223f92fa3badcb3fac6b9eb2aa2946b49032
work=$(mktemp -d "${TMPDIR:-/tmp}/observer-inline.XXXXXX")
mkdir -p "$work/fixture/src" "$work/source/src" "$work/native/src"
git -C "$repo" show "$base:src/observer.rs" > "$work/source/src/observer.rs"
cp "$work/source/src/observer.rs" "$work/source/before.rs"
(cd "$work/source" && patch -p1 < "$here/observer-inline.patch")
cp "$work/source/src/observer.rs" "$work/source/after.rs"
[[ $(sha256sum "$work/source/after.rs"|cut -d' ' -f1) = 1cc55218589615d1b4e366084a2f3fa158276c26139c591156c85a381110ef5b ]]
cp "$here"/{Cargo.toml,Cargo.lock} "$work/fixture/"
cp "$here"/{main.rs,provider.rs} "$work/fixture/src/"
git -C "$repo" show "$base:src/privacy.rs" > "$work/fixture/src/privacy.rs"
python "$here/extract.py" "$work/source" "$work/fixture/src"
(cd "$work/fixture" && cargo run --locked --offline --release > "$work/cpu.csv" && cargo run --locked --offline --release --features counted > "$work/allocation.csv")
cp "$here"/{Cargo.toml,Cargo.lock} "$work/native/"
cp "$work/source/after.rs" "$work/native/src/observer.rs"
cp "$work/fixture/src/privacy.rs" "$work/native/src/privacy.rs"
printf 'mod observer; mod privacy;\n' > "$work/native/src/lib.rs"
(cd "$work/native" && cargo check --locked --offline --target x86_64-pc-windows-gnu)
echo "Results: $work"
