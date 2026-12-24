# Exact integer nearest-neighbor scaling for generic Windows desktop capture

Base: `b604223f92fa3badcb3fac6b9eb2aa2946b49032`. Owner candidate, not integrated or installed. Target only `src/bin/reflex-vision-capture/wgc.rs`; patch SHA-256 `d73efb9f0685d50d9cf028c541103d03e9de65d4073db77739340cc4166af0ac`. This is the generic desktop WGC BGRA resizer, not the CLIP image preprocessing route or a game-specific path.

## Why

A downscaled capture's existing nearest-neighbor loop evaluates integer division `x * source_width / output_width` for every pixel of every output row. That is hundreds of thousands of variable divisions per captured frame. The candidate uses the exact quotient/remainder identity at the already-bounded dimensions. With `q=sw/dw`, `r=sw%dw`, starting at byte offset zero and carry zero, each step advances by `4q` bytes, adding a further four when the accumulated `r` crosses `dw`. Inductively the current byte offset remains `4 * floor(x*sw/dw)`, with carry `(x*r)%dw`. For integer ratios `r=0`, only a fixed byte stride is needed. The same-width path still uses the original row copy; vertical sampling and row padding handling are unchanged. No changing pixels, capture dimensions, interpolation policy, or sampling frequency.

No mapping/graphics allocation, GPU texture changes, extra frame buffering, process identity, permissions, source checks, minimization, clock/hash/counter behavior, status packets, publication, readback or Stop logic changes. The pure loop operates on the same already-authorized source and destination bytes with zero additional heap allocation. It has no new unsafe code.

## Qualification

Run `bash qualify.sh /path/to/ReflexCore` with the exact base commit and Rust available. The runner extracts exact original and candidate scale functions, exact packet writer and exact RVF1 definitions into isolated scratch. It asserts changing only the scaling function restores the exact original file. No screen, GPU, input or external account is accessed.

- 206,746 paired tests: all small widths 1–31, heights 1–13, all same/up/down output dimensions within the enumerated panel, padded strides 0/3/17, trailing destination bytes unchanged; exact BGRA output and three independently computed coordinate witnesses per case. Complete valid packet bytes match. Invalid generation/sequence/capture, excess width, inconsistent signal/geometry and truncated payload all reject before writing the header. Seven large representative capture geometries also independently compare complete bytes at every timing sample.
- 65 alternating release samples per geometry, two runs, preallocated synthetic input/output. Elapsed and process CPU p50/p95 are paired; all allocator call counts, cumulative requested bytes and peak additional live heap remain exactly zero for both versions. Native capture/Map/Unmap/GPU/transport costs excluded.
- Final patched actual standalone Windows helper and exact RVF1 module cross-checked with original Cargo.lock and dependency feature set: `cargo check --offline --locked --tests --target x86_64-pc-windows-gnu --bin reflex-vision-capture` passed (final run elapsed 6.17 s including waiting for the build lock). `qualify-windows.sh` reproduces this isolated helper check with the matching cross-toolchain. It replaces only scratch crate's lib root to expose the identical RVF1 module; no game code or complete runtime builds required. Windows native capture execution has not been run.

### CPU timing, independent repeat

| Source → output | Process CPU p50 before → after | Process CPU p95 before → after |
|---|---:|---:|
| 1920×1080 → 1280×720 | 1.583 → 1.110 ms | 1.664 → 1.175 ms |
| 1920×1080 → 640×360 | 380 → 120 µs | 427 → 150 µs |
| 3840×2160 → 1280×720 | 1.940 → 1.243 ms | 2.132 → 1.360 ms |
| 1365×767 → 800×449 | 605 → 395 µs | 650 → 453 µs |
| 4096×2160 → 1280×675 | 1.977 → 1.692 ms | 2.125 → 1.809 ms |

Both lower-resolution CPU p50 and p95 improve on all five geometries in both runs. The same-width copy branch is effectively neutral (1280×720 repeat CPU p50 82.5 → 83.3 µs, p95 138.4 → 142.9 µs, first run slightly faster). The two CSVs contain complete paired metrics; no native capture-throughput or FPS claim. This is measured CPU time of the pure BGRA scaling component on the cloud host, with exactly the same bytes and no extra allocation.

Integrator: apply the one-file patch and cross-check the full native Windows target as appropriate. Actual authorized generic desktop capture and resize/source-loss/heartbeat qualification still need the native GPU and window acceptance path.
