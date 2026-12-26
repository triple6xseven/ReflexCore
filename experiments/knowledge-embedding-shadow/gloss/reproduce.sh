#!/bin/sh
# Cloud/offline shadow only; use the parent's pinned local model and catalogue.
set -eu
if [ "$#" -ne 5 ]; then
  echo 'usage: sh reproduce.sh BASELINE_REPO LEXICAL_BINARY CATALOGUE MODEL_DIR NEW_OUT' >&2
  exit 2
fi
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
repo=$1 binary=$2 catalogue=$3 model=$4 out=$5
mkdir -- "$out"
phase() {
  name=$1
  shift
  python3 "$here/prepare.py" --panel "$here/$name-blind.json" --translations "$here/$name-translations.json" --output "$out/$name-paired.json" --catalogue "$catalogue" --model "$model" --encoder "$here/../encoder.py"
  python3 "$here/join.py" "$name" --repo "$repo" --binary "$binary" --catalogue "$catalogue" --blind "$here/$name-blind.json" --gold "$here/$name-gold.json" --translations "$here/$name-translations.json" --paired "$out/$name-paired.json" --output "$out" "$@"
}
source_id() { python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["identity"])' "$1"; }
phase cal
source_sha=$(source_id "$out/cal-source.json")
python3 "$here/evaluate.py" calibrate --catalogue "$out/cal-catalogue.json" --panel "$out/cal-panel.json" --source-sha "$source_sha" --baseline-minimum .82 --baseline-margin .01 --out-config "$out/frozen.json" > "$out/calibration-report.json"
frozen_sha=$(sha256sum "$out/frozen.json" | cut -d' ' -f1)
# Only after one calibration configuration was frozen do we touch final inputs.
phase final --frozen "$out/frozen.json" --frozen-sha "$frozen_sha"
test "$(source_id "$out/final-source.json")" = "$source_sha"
python3 "$here/evaluate.py" evaluate --catalogue "$out/final-catalogue.json" --panel "$out/final-panel.json" --source-sha "$source_sha" --config "$out/frozen.json" > "$out/final-report.json"
