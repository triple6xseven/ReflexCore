# Verify media ranking input and retain its exact bytes in one pass

Owner proposal against d3d55df1daa354382b0588237f1b29afb360080b. Affects only src/local_files.rs, src/browser_media.rs, src/browser_media/queue.rs and src/browser_media/queue/subjects.rs. Patch SHA-256: 6ec3c3486f15e8ceae593c86ba56ca191378fa0983fa9a1e6a4c4851f3b034f4. No change to public command/IPC, cached vector schema, model, scoring, policy or permissions.

On a vector cache miss, the old ranking loop hashed the retained file, checked EOF, rewound it and then read all bytes a second time for the visual encoder. The second pass did not incrementally poll Stop. The candidate builds an optional, explicitly size-limited byte buffer during the existing verification pass and returns it only after successful EOF, digest and rewind checks. The cold path retains at most the approved configured byte limit (8 MiB); reservation is fallible. Hits do not reserve a payload buffer, but still read and rehash every byte. Lookup before open is only a non-mutating hint to choose whether to capture. A hit moves in the cache only after the file passed the unchanged parent, attributes, identity, bounded length and digest checks. The original opened directory and read handle still reach pins and the final journal recheck. The default helper used by model files, publishing and crash verification continues to return a rewound stream with no capture.

## Paired observations

Generated ordinary file, identical cold payload and SHA-256, same Rust compilation settings:

| Case | Baseline bytes read | Candidate bytes read |
|---|---:|---:|
| Cold 8 MiB | 16,777,216 | 8,388,608 |
| Warm 8 MiB | 8,388,608 | 8,388,608 |
| Cold 65,539 bytes, reads capped at 7 bytes | 131,078 | 65,539 |

Measures bytes crossing the instrumented reader boundary. It is not disk I/O, elapsed time or a WinML benchmark. The harness compiles the full production digest function(s), with a counting seekable file and the matching ranking byte handoff (not a running model). Synthetic input contents and the retained pins are independent concerns: Win32 binding/metadata/identity checks remain in production and are typechecked but not emulated. Seven of ten paired cases passed before, ten after; three previously unmet expectations are single-pass cold input, single-pass short reads, and cursor zero on a miss (previously at EOF, only retained as a pin). Digest mismatch, short/extra data, cancellation before and during verification, failed rewind, bounded capture, and full verification on a hit are covered. Only the original block boundary has a cancellation poll; no claim to interrupt a kernel call or to add cancellation coverage inside decoding.

Whole project cargo check --offline --locked --tests --target x86_64-pc-windows-gnu passed (11.67s warm). Earlier proposed EXIF cache epoch and publication watch-order patches still apply to this candidate. No production files were changed on a shared branch. Native ranking and media-selection acceptance remain for Codex.

## Reproduce

From a disposable checkout of this baseline, pointing H at this handoff. Cargo must have the included locked dependencies cached (or resolve them normally). Use a new directory for the portable proof:

```sh
set -eu
D=$(mktemp -d)
mkdir -p "$D/proof/src"
cp "$H"/Cargo.* "$D/proof/"
for v in before after; do
  if [ "$v" = after ]; then git apply --check "$H/verified-rank-input.patch"; git apply "$H/verified-rank-input.patch"; fi
  python "$H/extract.py" src/local_files.rs src/browser_media/queue/subjects.rs "$D/proof/src/lib.rs"
  if [ "$v" = before ]; then
    (cd "$D/proof"; ! CARGO_TARGET_DIR="$D/target-before" cargo test --offline --locked -- --test-threads=1 --nocapture)
  else
    (cd "$D/proof"; CARGO_TARGET_DIR="$D/target-after" cargo test --offline --locked -- --test-threads=1 --nocapture)
  fi
done
```

Native acceptance: with an owned static image and valid receipt, compare ranked rows on a cache miss followed by a hit, verify unchanged scoring and storage identity refusal, and test an intervening Stop. Do not treat portable input-byte counts as end-user latency.
