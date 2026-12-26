#!/bin/sh
# Offline, exact source and public pinned local model; no runtime installation.
set -eu
if [ "$#" -ne 6 ]; then
  echo 'usage: sh reproduce.sh BASELINE_REPO LEXICAL_BINARY E5_CATALOGUE E5_MODEL NLI_MODEL NEW_OUT' >&2
  exit 2
fi
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
repo=$1 binary=$2 catalogue=$3 e5=$4 nli=$5 out=$6
mkdir -- "$out"
source_id() { python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["source"])' "$1"; }
reg_sha=$(sha256sum "$here/source.py"|cut -d' ' -f1)
nli_sha=$(sha256sum "$here/nli.py"|cut -d' ' -f1)
phase() {
  name=$1
  shift
  python3 "$here/prepare.py" --blind "$here/$name-blind.json" --repo "$repo" --revision fd2cfaea84ae6c16e0b7089b9d213d921c6a7760 --corpus "$here/../corpus.py" --catalogue "$catalogue" --e5-encoder "$here/../encoder.py" --e5-model "$e5" --registry "$here/source.py" --registry-sha "$reg_sha" --nli-encoder "$here/nli.py" --nli-encoder-sha "$nli_sha" --nli-model "$nli" --output "$out/$name-scored.json" --metadata "$out/$name-meta.json"
  python3 "$here/join.py" "$name" --repo "$repo" --binary "$binary" --catalogue "$catalogue" --blind "$here/$name-blind.json" --gold "$here/$name-gold.json" --scored "$out/$name-scored.json" --metadata "$out/$name-meta.json" --output "$out" "$@"
}
phase cal
source_sha=$(source_id "$out/cal-source.json")
if python3 "$here/evaluate.py" calibrate --catalogue "$out/cal-catalogue.json" --panel "$out/cal-panel.json" --source-sha "$source_sha" --out-config "$out/frozen.json" > "$out/calibration-report.json"; then
  frozen="$out/frozen.json"; fsha=$(sha256sum "$frozen"|cut -d' ' -f1)
  phase final --frozen "$frozen" --frozen-sha "$fsha"
  test "$(source_id "$out/final-source.json")" = "$source_sha"
  python3 "$here/evaluate.py" evaluate --catalogue "$out/final-catalogue.json" --panel "$out/final-panel.json" --source-sha "$source_sha" --config "$frozen" > "$out/final-report.json"
else
  python3 -c 'import json,sys; assert json.load(open(sys.argv[1]))["status"]=="no_feasible_config"' "$out/calibration-report.json"
  test ! -e "$out/frozen.json"
fi
