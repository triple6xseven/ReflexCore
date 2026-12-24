# Can Game X price one more observation?

**Answer now:** the current owner can expose *what was visible, when, and at what observed wall-time cost* for an independently reviewed neutral scalar. Its current reply cannot tell whether asking again improved the user's task. One extra read can even make the next otherwise-readable number unavailable. These are replay findings, not measurements from a match.

**Boundaries.** Inspected main `876a17c52a0aea6b606e592926479a16480b7e88` and Study 30 `504b766c34a4a36818a6e8b3dca97304f6fe9b0a`. No controller change, new poller, actual capture, trained weights, task execution, real label or user log. The sample label is a generated “Progress” counter in a generic test carrier. No supported neutral Game X scalar for a particular activity is asserted sight unseen. Do not select an arbitrary percent just because it is legible.

## A paired replay that changes the conclusion

The owner's actual correspondence keeps **one previous reading**, not an immutable, independently classified stream: `src/world/visual/labels.rs:382,410–421,461–465`, `src/world/visual/spatial.rs:220–245`; the UI requires repeated label and numeric anchors for a stable group (`ui/WindowTextReader.cs:1101–1118`). We call the pinned Rust `Layout::compare` / `retain` on synthetic labels and an empty raster, in two fresh histories. Frame identities 2, 9 and 17 have captured times 100, 500 and 710 ms; branches share the exact same first and last raw inputs. The baseline omits the middle frame **before** association; the other processes it. These are capture schedules, not a complete simulation of Studio, OCR or the game.

| Raw neutral label at first / optional / final frame | No optional read: final stable count | With optional read: final stable count |
|---|---:|---:|
| 4 / 5 / 5 | unknown | 5 |
| 4 / temporarily absent / 4 | 4 | unknown |

For every triple from {absent, 1, 2, 3}, **9 gained, 9 lost, 46 tied** in final stable-field availability. See `fields-pairs.jsonl` for all 64 pairs. Constructed exhaustive finite panel, not frequencies in an app. Equal correctness at identical *underlying* final state is not guaranteed by equal raw inputs; an independently verified task effect was **not** measured at all. Filtering an already emitted optional row, keeping the subsequent results, is **not** a valid no-read counterfactual. Neither “one more reading is always helpful” nor “more display confirmations mean the skill improved” follows.

## Cost is not just OCR milliseconds

`src/world/visual/labels.rs:195–236,410–421,451–457` provides elapsed worker phases (prepare, recognize, reconcile) and the original capture timestamp. These phase durations are not CPU measurements, total latency, or independent task utility. They exclude parts of UI copying, queue/IPC, scheduling, and final presentation. `ui/WindowTextReader.cs:680–699` calls Finish before considering a new read, does not queue a second pending request, throttles routine submissions, and copies pixels **before** Submit. `:724–735` schedules a task; `:759–773,1127–1154` validate and expose it or refuse; `:1191–1210` clears on fail/Stop. Delayed UI availability does not by itself prove the worker was busy. At the next ordinary opportunity check the owner's actual pending/completed state. An optional read may compete with or replace a normal one; compare against **normal cadence**, not against no observations at all. Never change current cadence for shadow replay.

`timing_replay.py` uses identical 9 ms of synthetic phase timings. At the ordinary next slot, one branch is ready, the other explicitly still pending. Exact request wall time in the first is 40 ms; the second is only known to be **at least 500 ms** at cutoff and later completes at 510 ms. Both eventually return the same observed status. The output also preserves Unknown/Stop, checks inclusive exact cutoff and 650-ms freshness ±1 tick, and refuses inverted/out-of-scope stamps. These numbers and completion flags are constructed, **not real Windows timing claims**. A pending attempt is right-censored, not free and not evidence for a retry. No marginal-utility target or CPU value is fabricated.

## Smallest owner handoff

1. Reuse **Watch & review → Watch in Oracle** and **Read text** (`docs/PROJECT-ORACLE.md:165–169`, `docs/REFLEXVISION.md:27`). For an owner-selected neutral screen only, bind a locally validated scalar identity, units and direction before logging anything. No raw text, title, labels, screenshots, coordinates or paths leave the owner.
2. Piggyback on **existing** operations: assign the Study 30 ordinal before each admitted measurement, mark the context as ordinary/eligible, bind source/session/generation/goal and decision cutoff, and sample the same monotonic clock immediately before copying, after submission/admission, and at acceptance/refusal. `VisionFrameInfo.Now100ns()` in `tools/ReflexVision-WindowSession.cs:82–103` is the established QPC-in-100-ns domain. Do not mix those values with the private Stopwatch's elapsed milliseconds. Preserve the existing freshness gate, every unknown and censored attempt. If resource-price measurements are absent keep them unknown; do not convert the file/SQL fixtures' logical cost units to milliseconds.
3. At cutoff the observer may report how often the scalar was readable and approximate avoided/extra observation opportunities; a later independently visible result must never become a predecision feature. To estimate an **effect on task quality**, the owner needs either resettable matched safe tasks replayed from before optional processing with independent settlement or a separately authorized randomized read schedule across independent owner-qualified sessions. Existing traces from one trajectory cannot provide that counterfactual. Until then use the diagnostics as shadow-only, not training labels, nor authority for extra OCR, replanning, or replaying a state-changing action.

### Reproduce

From this directory, supplying the Study 30 evidence directory at the same commit or in this evidence branch:
```sh
python3 run_fields.py ../../30-progress-review/visual-fields --receipt /tmp/fields31.jsonl
cmp /tmp/fields31.jsonl fields-pairs.jsonl
python3 timing_replay.py | cmp - timing-result.json
```
`run_fields.py` stages a new temporary crate; it verifies the two shipped source digests, appends two local tests only there, runs offline Rust tests, and independently checks one result for every input triple. Requires Rust plus the previously cached locked Cargo dependencies (or explicitly fetch them beforehand). First/output fields retain missing values as null. SHA-256: `d6d9157b8dc09ae9c4881dc7c3b00eca9f67193c25716a59b2b5ad23b94f4e28` (64 pairs), `288a7848d85a6a52e5ff20dfbe68af73646c5dbe358a287397cce97f5395fa4c` (timing control).
