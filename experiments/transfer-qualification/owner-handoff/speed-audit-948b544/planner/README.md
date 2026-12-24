# Compact deterministic desktop skill planning

Base: `948b54412b53c85e5e79190c6c8f917cc3157e3b`. Owner candidate; not applied, merged or installed. Target only `src/agent/planner.rs`. Patch SHA-256 `80995f01f93c2ff024b91d8443c63d392b5dbca6f0d126fb1bba03c579b5289e`.

## Why

The shared deterministic Goal/Flow planner allocates a separate vector per source state, a separate hash table for tentative shortest costs, and another for the predecessor path. It allocates 289 times on a 256-edge simple chain even though an equivalent search can use 26 allocations. The candidate uses one state record for cost/hops and the predecessor, and one flat array of successor indices per graph. A sentinel is outside the legal input index domain. Stable sorting by skill ID is retained: adjacency insertion in reverse order exactly restores the same sequence of every state's outgoing edges, preserving duplicate-ID tie behavior and avoiding extra stale queue entries that can result from removing the sort. Heap comparison and relaxation are unchanged. Manifest validation, flow admission, state/window binding, consent, input preparation, cancellation and verification all remain with their current callers. The candidate never reads or writes real windows or files; it changes only route calculation.

## Reproduction

`bash qualify.sh /path/to/ReflexCore` with the exact base commit present and Rust available. The runner extracts exact original and candidate modules into owned temporary scratch. It compiles both in the same standalone executable using only Rust standard library, so it does not call native Windows/UIA. The stub validator cannot be reached; only the pure graph entrypoint is under test. Production manifest/output calls are unchanged, but their interactive behavior is not measured by this harness.

- 4,096 exhaustive four-valued six-edge graph configurations × six distinct endpoint choices = 24,576. Another 2,048 seeded graphs × 42 distinct endpoint choices = 86,016; total 110,592 exact route-index/error-text comparisons plus five explicit controls (including parallel equal weights and IDs, equal-cost paths through distinct predecessors, zero-cost cycles, initial==target, no route, and max-u32 cost).
- Original production planner test in both versions and new candidate tie-break regression test all pass (3 unit tests). Every returned route is checked for continuity and actual target. No authority is inferred from route existence.
- All 101 alternating 256-edge chain samples individually fail the 128-allocation regression guard before and pass after. Full table in `measurements.csv`; allocation counts are allocator calls including reallocations and route output, bytes are cumulative requested sizes rather than peak memory. Timing is local release-mode CPU, excluding input generation, capture, filesystem, native application actions and independent verification. 2,048 is the original manifest maximum; the pure edge entrypoint accepts other bounded caller inputs. Randomized hash seeds and system load vary between measurements.

### Result examples

| Edges / topology | Calls before → after | Median before → after |
|---|---:|---:|
| 32 chain | 53 → 17 | 10.396 → 6.880 µs |
| 256 chain | 289 → 26 | 81.090 → 50.125 µs |
| 2,048 chain | 2,094 → 36 | 809.753 → 518.160 µs |
| 2,048 branching | 1,067 → 34 | 336.530 → 209.912 µs |
| 2,048 mostly unreachable | 2,065 → 17 | 215.551 → 114.390 µs |

Degenerate all-parallel decreasing-cost case has the lowest potential gain and varies in timings: in this particular run 52.939 → 56.283 µs for 2,048 edges, while previous runs of the equivalent algorithm improved from 65.107 to 60.530 µs. No universal acceleration claim. Allocation calls on the degenerate 2,048 case are 17 → 7, and all 18 workload configurations have fewer allocator calls and cumulative requested bytes.

Integrator: review/apply this patch and type-check the normal Windows target, then run ordinary verified Goal Agent and Flow acceptance tests; neither native execution nor cancellation behavior was requalified in this portable experiment.

Independent repeat in `measurements-repeat.csv` reproduced every allocation and byte median exactly across all 18 workloads. Timing of the 2,048 chain was 519.772 → 339.845 µs; branching 333.606 → 217.223 µs; degenerate descending parallel 55.322 → 58.708 µs. The latter is a real synthetic tradeoff to keep visible: approximately 6% slower in each of the two final release runs, despite reduced allocation volume.
