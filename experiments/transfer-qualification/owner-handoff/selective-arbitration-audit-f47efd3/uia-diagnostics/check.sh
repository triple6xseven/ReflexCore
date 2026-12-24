#!/usr/bin/env bash
# Run from any location with an f47efd3 source checkout and offline Cargo cache.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
repo=${1:?pass baseline source root}
dir=$(mktemp -d "${TMPDIR:-/tmp}/reflex-uia-privacy.XXXXXX")
for mode in before after; do
  p=$dir/$mode
  mkdir -p "$p/src" "$p/tests"
  cp "$repo/src/privacy.rs" "$p/src/privacy.rs"
  (cd "$p" && echo '0e8444544109e314f26e1d22ef649b0c13d5b5a7d553574533e0c142ace52390  src/privacy.rs' | sha256sum -c -)
  if [[ $mode == after ]]; then
    (cd "$p" && git apply --check "$here/uia-private-diagnostics.patch" && git apply "$here/uia-private-diagnostics.patch")
  fi
  cat > "$p/Cargo.toml" <<'TOML'
[package]
name = "privacy_fixture"
version = "0.1.0"
edition = "2021"
[lib]
path = "src/privacy.rs"
[dependencies]
serde_json = "=1.0.154"
TOML
  cp "$here/persistence.rs" "$p/tests/persistence.rs"
  if (cd "$p" && CARGO_TARGET_DIR="$p/target" cargo test --offline) > "$dir/$mode.log" 2>&1; then status=0; else status=$?; fi
  grep -E '^test |^test result:' "$dir/$mode.log"
  if [[ $mode == before ]]; then
    test "$status" = 101
    grep -q '^test result: FAILED. 3 passed; 2 failed;' "$dir/$mode.log"
  else
    test "$status" = 0
    grep -q '^test result: ok. 5 passed; 0 failed;' "$dir/$mode.log"
  fi
done
