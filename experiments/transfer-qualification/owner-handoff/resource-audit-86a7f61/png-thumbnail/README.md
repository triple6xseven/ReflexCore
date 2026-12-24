# Shelf / Media preview: stream verified PNG rows into a thumbnail

Owner handoff against `86a7f616e5687d5d364f6625624a842770183b58`. Only proposed production file: `src/batch/shelf/inventory/thumbnail.rs`. Patch SHA-256 `1d19ce0a3f09e9b5e58c92aa76cd51084f4f51bd616cf5eee93622ec6faefcfa`.

The old PNG preview decoder allocated an entire normalized RGB(A) frame (up to 32 MiB at 4K), then traversed it again for a tiny preview. Gray/gray-alpha data first expanded to three/four channels. The candidate reads and validates the same pinned compressed bytes, but averages one normalized PNG row at a time into the exact same premultiplied integer region sums. A bounded output row holds the sums, source spans are precomputed, no full-frame RGB(A) allocation is made for a noninterlaced downscaled PNG. Gray layouts need no expansion. Adam7 interlacing and images already fitting the thumbnail retain the whole-frame decoder using the same reader (no extra parse). CLIP subject decoding remains full-frame. JPEG and WebP dispatch stay on the original decode/scale path.

Two supported call sites have fixed 224×160 and 96×64 bounds. Internal bounds now explicitly require nonzero axes no larger than 224×160; the previous private scaler did not enforce that input contract. No public image dimensions or format limit is expanded. The existing UHD headroom check and codec memory limit remain. The same compressed input length, SHA-256 and before/after `Stamp::capture` are required, and the final inventory revision check remains outside the changed helper. No new disk access, cache, persistent data, file/namespace mutation, image inference or change to Stop controls.

## Animation counterexample

The PNG library can ignore a CRC-correct `acTL` ancillary chunk placed after IDAT. The baseline accepted this malformed animation marker as a static preview. Reading `reader.info()` after `finish()` alone does not close that gap. The candidate walks only chunk headers in the already acquired byte buffer, checks all chunk lengths and the exact IEND boundary, and refuses acTL/fcTL/fdAT anywhere, then uses the original strict decoder checksum/CRC configuration. The header walk does not replace decoder integrity checking. Streaming reads exactly the expected number of correctly-sized transformed rows, explicitly verifies frame exhaustion, consumes to IEND with `finish`, rejects animation metadata again, and checks the actual cursor equals the input length. Same terminal check also protects whole-frame subject decode.

## Measurements

Generated static PNGs written to owned physical host files, complete `frame` path extracted from both exact source versions: file read, SHA-256, twice captured host physical witness, PNG decode, region averaging, base64 JSON. The host implementation of the witness uses a linked regular file, descriptor device/inode, resolved path, timestamps and length; production Windows `Stamp` and pinning are unmodified. The source-derived media budget check executes against a simulated sufficient UHD headroom (not a Windows memory measurement). Fifteen alternating paired repetitions after warm-up; each branch captures the same two witnesses. Measured thread CPU time, wall time and requested Rust allocator live-byte high-water, not actual process RSS, native allocator overhead, device disk traffic or physical Windows latency. `result.json` retains all metrics, including p95 values.

| Generated workload | Peak requested live heap, before → after | Wall p50 ms, before → after | Wall p95 ms, before → after |
| --- | ---: | ---: | ---: |
| 4K RGBA / 224×160 | 66,396,121 → 33,357,529 B | 95.902 → 95.965 | 107.681 → 201.997 |
| 4K RGB / 96×64 | 50,052,246 → 25,205,910 B | 26.223 → 23.320 | 65.774 → 27.488 |
| 4K gray / 224×160 | 33,180,461 → 8,706,469 B | 20.149 → 9.036 | 24.872 → 9.759 |
| 1080p gray-alpha / 224×160 | 11,438,141 → 3,552,949 B | 16.653 → 13.688 | 19.248 → 15.671 |
| Small RGBA control | 265,610 → 265,610 B | 0.427 → 0.438 | 0.473 → 0.473 |
| Adam7 RGBA control | 5,860,355 → 5,860,355 B | 12.111 → 12.030 | 24.671 → 14.150 |

Large PNGs retain their compressed bytes in memory throughout decode: one source read/lower bound identical, then one SHA-256. A 4K incompressible-ish RGBA test was 32,936,798 encoded bytes; the reduction is from the decoded plane, not tighter file limits. Source limits for Media and Shelf remain distinct; generated RGBA/RGB UHD applies to Shelf-sized files, not a claim that the 8 MiB Media ceiling accepts them. Gray-alpha and compact images demonstrate the shared preview path. Allocation/reallocation **event count** can increase 27/28→29 because the renderer owns small span/sum buffers, while requested allocated bytes and live heap fall strongly. RGBA p95 regressed in this run and its median is unchanged; do not claim a uniform speedup. Other colored/gray cases improve, and controls retain exact heap usage. These host timings are variable; an independent repeat is included separately.

### Independent repeat (21 paired rounds)

`repeat-result.json` records a second full run without replacing the original:

| Workload | Wall p50 ms | Wall p95 ms |
| --- | ---: | ---: |
| 4K RGBA | 92.243 → 89.991 | 99.881 → 97.181 |
| 4K RGB | 32.576 → 25.985 | 34.032 → 27.137 |
| 4K gray | 20.733 → 9.255 | 22.892 → 9.893 |
| 1080p gray-alpha | 16.458 → 13.412 | 17.252 → 14.287 |
| Small RGBA control | 0.353 → 0.351 | 0.501 → 0.439 |
| Adam7 control | 12.616 → 12.749 | 14.537 → 18.528 |

The RGBA tail spike did not repeat, but that is not proof of a universal speed or tail gain. Gray and RGB improvements repeat. Adam7/small paths are controls intended to keep their previous resource bounds, not optimization targets. PNG allocation reductions repeated exactly on both runs (except tiny differences in host test path strings), including both identical control allocations. The patch also passed the root's independent combined Windows-target type check.

## Verification

Reproduce the exact source-derived host fixture with cached crates:

```sh
python3 qualify.py /path/to/ReflexCore /new/empty-fixture-path
cd /new/empty-fixture-path
cargo test --release --offline
cargo run --release --offline -- ./out 15
cargo run --release --offline -- ./repeat 21
# non-timing qualification
cargo run --release --offline -- ./qualification-only 0
```

Four imported/native source unit test instances pass. 68 complete preview comparisons are byte-identical across RGB, RGBA, grayscale, gray-alpha, palette+tRNS, 1-bit/16-bit transforms, extreme aspect sizes, small and Adam7 inputs, both preview sizes. 16 independent integer RGBA oracles match exact output. 28 valid subject tensor output comparisons match exactly. Six malformed/animated fixtures (bad late CRC, corrupted payload, truncated, trailing, bad signature, ordinary APNG) are refused by both models. Eight physical host witness refusals cover wrong SHA, same-size data change, stale same-byte replacement, hard-link alias. Five invalid bounds refuse before the frame read. CRC-correct late acTL is rejected where the baseline accepted it; late fcTL/fdAT and ordinary APNG remain refused. Late animation also cannot reach subject pixels. Native full Windows x64 GNU target type check succeeded (11.58s); no Windows UI or actual resource headroom measured. The existing render-time inventory authorization and any controller-owned Stop semantics are untouched; this synchronous thumbnail helper has no new cancellation channel.

Integrator: apply the one-file patch and run native Windows Shelf/Media preview qualification on owned PNGs with and without alpha, actual process working set/CPU, expired revision/physical replacement, and unsupported media errors. No original screenshot, filename or actual user data is published.
