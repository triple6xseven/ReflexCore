# Review candidate: bounded browser CharacterData extraction

BASE `b604223f92fa3badcb3fac6b9eb2aa2946b49032`.
Patch `f7d4501b94fcf9ad3c1ec6e4a29e43dbbeb0a7e401e7feeedf68dd525529a4d3`.
Only `browser/chrome/document.js` and
`browser/chrome/disclosure-document.js`; exact base/candidate digests are
recorded in `prepare_harness.py`.

## Issue and equivalence

Both bounded text extraction routines request a full Text.nodeValue (often
twice) for an arbitrarily large visible text node despite requiring either
a 100-UTF-16-unit heading prefix or a maximum 480-unit disclosure label.
The patch bounds the requested string itself, not just the output.

For a text node V, CharacterData.length equals V.length in UTF-16 code
units. The existing heading path appends V.slice(0, remaining) and stops
with incomplete evidence when V.length > remaining. For a node that fits,
append V once. If it does not fit, append only the corresponding bounded
CharacterData.substringData(0, remaining), or nothing if remaining is zero,
then stop with the same incomplete flag. Splitting a surrogate pair at
that boundary preserves the original UTF-16 string behavior. The disclosure
path refuses before reading the string if CharacterData.length exceeds the
remaining budget; otherwise reads the same string once.

No changing labels, normalization, visible/hidden checks, forbidden elements,
DOM traversal budgets, semantic uniqueness, observation lease, route,
actual native actuator, independent verification, authorization,
document binding, Stop or stale refusal. No new DOM values are returned or
cached, and no content is serialized unbounded. Only visible text already
eligible for inspection reaches CharacterData.

## Reproduce

From this directory, extract the exact paired source files from BASE (or a
checkout with the same original-file hashes) into new scratch:
```sh
python3 prepare_harness.py --base /path/to/ReflexCore --out /new/scratch
node /new/scratch/harness/simulate.mjs /new/sim-results
```

The extraction script verifies base, patch and candidate SHA-256 for both
files and applies the patch only in new scratch. The simulation runs the
identical test body as the retained Chromium harness against a controlled DOM
with modeled CharacterData UTF-16 behavior, visible/hidden fixtures,
lease/Stop state, and native-actuator *model* state. It is not proof of actual
browser layout, animation, memory allocation or isolated-world acceptance.

For native acceptance on an authorized fixture computer with Playwright and
a compatible local Chromium:
```sh
CHROME_BIN=/path/to/chrome node /new/scratch/harness/bench.mjs /new/native-results
```
This uses a fresh isolated headless profile, an owned loopback HTTP fixture,
no real user browser/profile and aborts other page requests. The current
cloud execution environment rejected the Chromium process singleton socket
(and ptrace) even after a scoped isolated test retry; native browser launch
did not succeed. No further bypass attempt was made.

## Controlled fixture result

Nine targeted layouts plus 256 deterministic UTF-16/malformed/multinode
fixtures, exact normalized reply or exact error per matched pair. Random
UUIDs compared by use and normalized receipt shape rather than requiring
equal generated UUIDs. The modeled independent state tests preserve the
normal heading exact check/highlight/verification, outline disappearance on
Stop, stale refusal, truncated heading exact-highlight refusal, disclosure
visible lookup/open/verification/Stop and refusal after the bound label grows
beyond its budget. Tests include visible display:contents, hidden huge text,
forbidden interactive descendants, bidi controls, multi-node bound,
surrogate pair clipping and zero remaining units.

| Fixture | Full string getter UTF-16 units before→after | Bounded substring units before→after |
|---|---:|---:|
| Eight visible headings ×262144 units | 4194304→0 | 0→800 |
| Eight visible summary labels ×262144 units | 2097152→0 | 0→0 |
| Full heading then oversize second node | 64200→100 | 0→0 |
| Surrogate clipped at 100-unit boundary | 204→0 | 0→100 |
| Small normal heading/link | 42→21 | 0→0 |
| Small normal disclosure label | 34→17 | 0→0 |

All matched visible/hidden fixtures show **zero hidden text value reads**.
Counters measure string units *requested from the DOM getter*, not actual
physical bytes allocated; V8 may share backing storage or cache wrappers.
The 800-unit prefix is unchanged, and the complete/partial evidence agrees.
Simulation timing data are included only as diagnostic, with explicit no
native Chrome CPU/heap/resource claim. Native qualification remains pending.
REVIEW_ONLY; no product edit, merge, or deployment.
