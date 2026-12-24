# Exact CLIP RGB(A) center-crop preprocessing

Owner patch against 65b6f6cc73829d8c43834f1a9244beb88e55a288: only src/vision/clip/pixels.rs. Patch SHA-256 256a82287c4c32a45e23a2b769b83560dfc74c4aead403413d9bda9bb0f2f2ed. No CLIP model inference, model change, runtime permission, source or cache change; the exact previously authorized byte buffer enters the same preprocessing.

For source crop size <=112, original 224-cell span is exactly one source pixel; compute the normalized value once for consecutive equal x positions and copy already-produced equal y rows. 113..224 preserves the original loop: initial 224 native-size attempt showed an occasional tail regression and was not promoted. For >224, precompute x spans once, use exact source area for count, specialize RGB vs RGBA contiguous row slices. Opaque RGB integer sums multiply by 255 after accumulation; all integer terms are equivalent without overflow under the existing pixel limit. Alpha compositing onto white, crop, rounding and f32 normalization remain unchanged.

Final paired runs, each 31 alternating release samples. CPU p50 (microseconds) from final CPU table:

| Input | old → new |
|---|---:|
| 32×32 RGB | 215.28 → 16.56 |
| 96×64 RGBA | 229.36 → 38.70 |
| 640×480 RGB | 448.80 → 337.31 |
| 1920×1080 RGB | 1493.64 → 943.41 |
| 3840×2160 RGB | 5068.00 → 2528.42 |
| 3840×2160 RGBA | 7059.01 → 5448.08 |

Repeat: 4K RGB 5795→2947 us; RGBA 7975→5810 us; 96×64 RGBA 232.58→38.54 us. Near-native legacy computation remains similar and cloud tails vary. Heap allocation count is one output tensor, peak-live 602,112 requested bytes in both arms. Downscale precomputed x spans add fixed stack ~3.5 KiB on 64-bit, no heap/RSS reduction. This is measured CPU preprocessing only, not Windows ML inference or actual UI time. Both final raw CSVs preserved; prior attempts rejected.

286 generated source pairs including all extreme axes/pixel limits, both alpha modes and 256 varying aspect ratios; all 43,051,008 scalar bits equal, 5 malformed input controls, and both original unit tests pass. Independent additional 256 paired cases, including all small sizes, tested the prior exact-size variant; final 224 uses the original branch. Reproduce: python3 qualify.py /path/to/ReflexCore /new/empty-fixture-path; then cargo test --release --offline and cargo run --release --offline. Host fixture uses Linux process CPU clock; no actual images, weights or user data stored. Integrator owns applying and qualifying.
