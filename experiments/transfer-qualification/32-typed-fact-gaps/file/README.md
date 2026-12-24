# File predicate review: targeted evidence vs inventory

Research-only study on generated, owned, regular files. It does not import, change
or run ReflexCore runtime code, train a model, control a game, access a user file
or claim a production performance gain. Input source inspected at main
`876a17c52a0aea6b606e592926479a16480b7e88`.

## Reproduce

Python 3.10+ standard library; from this directory:

```sh
python3 -B file_query.py --out proof
python3 -B fast_baseline.py --out fair
python3 -B -m unittest -v test_file_query.py
python3 -B summarize.py
```

All logical outcome rows are deterministic. Two physical full runs and the
predicate-aware fair comparator were repeated with the final code; logical JSONL
files were byte-identical. The wall files are separate, non-deterministic
measurements from earlier full executions of the same logical algorithms.
The fair comparator was run separately, so its wall timing is not a matched
latency claim. Re-running overwrites the corresponding logical and wall files;
preserve the supplied wall sample if regenerating only the deterministic evidence.

| File | SHA-256 |
| --- | --- |
| `file_query.py` | `14e1601d2c0a50655fd20c013db65ba7f6259d70982dbbab95ddf97839be640b` |
| `fast_baseline.py` | `fc440ee2038ce65826aa3a55495d1930b1393d687c43e791dbffd362597f7f92` |
| `proof/rows.jsonl` | `72979d0d7426aa7a659932a50c143ecca865aa747d7b1ab54ae34d08402bac9a` |
| `fair/rows.jsonl` | `4855b4538ba8ad6e404f9fe9ea84cebd102c2c75640b188277f02df24cfa75ba` |
| `proof/wall.jsonl` | `a0b618d50337e31657b149a53ed935f1fa1d86270fbdba827bc69945c9c0c1f4` |
| `fair/wall.jsonl` | `df82691fd2400f9042aab5f8e4a709fb6daa1e58a5a9b6b153a7671d3093048d` |
| `summary.json` | `96258b810b53b340bf59537139fa86aa7231fdfc5b0197c218635db629d714c7` |

## Preconditions and semantics

The 288 episodes are a fixed 3-predicate x 12-scenario x 8-repeat panel (not
a sample of production usage); ID `file-query:i`, seed
`0x32F120261224 + i`. Vary target length (64, 513, 2048, 4097 bytes), unrelated
directory workload (8, 24, 64, 160 files) and state (healthy, renamed,
missing, same-size wrong content, duplicate paths, blocked or partial listing,
blocked direct path, hidden aliases and moved identities). Each arm independently
creates a physical clone from the same frozen spec; after timing, an independent
oracle computes full state SHA and reads all files without using the tested query.
All clone SHAs and independently expected outcomes agree by case. Fixture directory
members are immutable while the query runs; the permission and completeness masks are
controlled sim inputs, **not** tests of NTFS ACL, real index journals, links,
concurrent deletion, path normalization, or live filesystem consistency.

There are three different questions, not one interchangeable "confidence":

1. **Exact path:** does the named authorized path currently have the specified
   exact size and SHA-256? Direct verified answer at that path is match,
   mismatch, missing-at-path or Unknown. A missing path does not imply the
   identity is absent in the directory. A blocked direct path is Unknown.
2. **Existence in scope:** is there at least one verified path matching exact
   size and SHA-256 in the declared one-level `work`, `archive`, `side`
   directories? One direct verified positive is decisive. To answer absent,
   exhaustive usable scoped listing and relevant identity checks are required.
3. **Unique path in scope:** a singleton claim needs complete usable scoped
   evidence. Two distinct verified matching paths prove ambiguity even if an
   unrelated directory remains inaccessible. Ambiguity concerns names within
   the declared scope, not distinct inodes; no hard links are generated.

A direct probe consumes the expected path and identity from the **old** plan.
Neither candidate sees the scenario label, current hidden path or generation
manifest; the `View` only exposes scope, observation masks, predicate and exact
identity to the query code. The underlying fixture prevents writes, escaping paths
and races by construction, not runtime enforcement. The stale cached path is a
candidate to *verify*, not evidence to trust. In particular, uniqueness from a
previous complete inventory cannot be carried over without qualified fresh
coverage. If cached observation is missing, mismatched or unavailable, the
identity query falls back to actual enumeration as required. Size mismatch
safely skips content I/O; no similarity substitution. Counterexample:
`partial_archive` contains a physically hidden identical alias; one visible
match does not prove a singleton. `partial_cache` direct old path can verify
existence even though listing omitted it; unique remains Unknown. The physical
truth in receipts is a regression oracle, not admissible policy information.

## Controls and resource accounting

- **Full inventory:** enumerates all declared directories. For named-path
  predicate it only hashes the named path, already avoiding unnecessary content
  reads. For identity predicates it uses expected-size prefilter and exhausts
  the accessible listings, with a direct cached-path probe if not listed.
- **Predicate-aware scan-first:** fairer comparator; direct exact-path lookup,
  and for identity predicates stops at a decisive witness (one positive, two
  for ambiguity). It does not foreground the old path; it probes that path
  after the listing if necessary.
- **Targeted:** same proof rules, but candidate cache is verified upfront.
  Uses the direct exact path for named-path predicate, otherwise falls back to
  scoped scan when the direct positive isn't sufficient.
- **No-read:** deliberately invalid negative control returns old cached
  success without observation. It is not a deployable policy.

Logical counters include list and stat attempts/failures, physically examined
entries vs returned entries, open attempts/failures, and bytes read for
identity verification. For partial listings the mask hides entries but charges
**all physically traversed directory entries**, not only those delivered.
Failed/incomplete listing attempts and blocked/missing stat attempts remain
charged. Independent post-query verification and symmetric state creation
are excluded from the timed path. `proof/wall.jsonl` separates raw host
elapsed ns from deterministic I/O measures; cases alternate arm order. Both
arms are recently constructed warm local temporary directories, not cold disk,
Windows, general filesystem performance or real product timings.

## Outcome

All 288 full and targeted answers, and all 288 predicate-aware scan-first
answers, agree with independent accessible-evidence oracle. 64 answers are
Unknown (8 named path,16 existence,40 unique). All matched witness paths were
independently verified. The stale no-read control disagrees with the required
evidence answer on 168/288 cases; some are merely unjustified under incomplete
visibility, not necessarily different hidden physical truths. Thirteen unit
tests cover all archived rows and exact known-path, missing/rename semantics,
same-size replacement, controlled denial, hidden aliases, predicate-dependent
partial visibility, uniqueness completeness, no current identity leakage, and
physical branch order.

| Logical counter | Full | Scan-first | Targeted |
| --- | ---: | ---: | ---: |
| Directory attempts | 864 | 480 | 416 |
| Entries physically examined | 22,584 | 11,152 | 10,280 |
| Stat attempts | 14,976 | 9,432 | 8,832 |
| Open attempts | 7,076 | 4,477 | 4,189 |
| Identity bytes read | 11,757,621 | 6,843,710 | 6,001,531 |

Named-path avoids all listings (96/96) with identical verified content reads
under full and targeted; it is identical to predicate-aware direct baseline.
Identity-exists avoids all listings in 48/96 cases. Unique-path avoids none,
and same bytes as fair scan-first (8 extra stat attempts). Healthy verified
unique exact logical counters are identical for full and targeted. Ambiguous
unique path can sometimes end earlier because two matching paths suffice,
but this is not a license to skip uniqueness checks for a successful singleton.
Across the full panel, targeted lowers bytes vs full by about 49%; against the
fair comparator by 12.3% (8 cases cheaper, 280 equal). Most savings are
therefore **typed predicates and sound short-circuit witnesses**, not a
learned skill or general improvement of file-index throughput. Do not claim
speed from the no-read negative. A cache-first probe can be extra overhead
when global complete scope is mandatory.

Wall sample p50 (not a general benchmarking claim): exact named-path
89.5->24.8 us; existence 734.7->166.9 us; unique 707.5->470.4 us
(full vs targeted). Across this deliberately mixed panel p50 376.1->107.8 us,
p95 2.85->2.34 ms. Logical counting and answer parity are the robust result;
wall observations are exploratory.

No action permission, final state verification beyond this observation,
policy promotion, real-user distribution, transfer efficacy or live game
result follows from these measurements.
