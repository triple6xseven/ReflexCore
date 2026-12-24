# UIA snapshot: drain the reserved frontier at the node limit

Owner proposal for f47efd375dbeb8a7f0d00d98043e0bd40dc2b3de, only production path `src/uia_explorer.rs`. Patch SHA-256 `61540658a60fb70b1ca82b55e4928fc3a3a741471df06aab8f21fe14ee40f1bc`.

## Defect and scope

The read-only explorer counts described nodes, pending frames and freshly collected children against one node budget. When it sees another sibling after reserving the last slot, the original code queues the admitted children, then immediately exits the **outer** loop and never emits those frames. For a root with three children and a limit of three, the output used to contain only the root instead of the root and two children. This can cause a broad application's bounded snapshot to omit almost the entire useful tree.

Only a time stop should drop work already admitted. On a node-budget stop the candidate drains existing reservations without requesting any more children. Normal time checks still apply before describing each pending frame; the worker's outer process deadline is unchanged. The fix preserves discovery policy, traversal order for existing output, parent/index/path format, caps and report redaction. Because sibling slots are reserved before descending, this is **not** a promise of the exact first N nodes of unbounded DFS. Depth-limit reporting and provider failure classification are unchanged.

## Before/after

The portable harness extracts the exact worker traversal body from each revision; temporary Rust bindings replace Win32 COM enumeration and the time source with a generated tree and a deterministic clock. No live desktop was used. Same broad root with 1,000 child elements and node limit 256:

| | Described | GetFirstChild calls | GetNextSibling calls | Report reason |
| --- | ---: | ---: | ---: | --- |
| Old | 1 | 1 | 255 | node_budget |
| Candidate | 256 | 1 | 255 | node_budget |

These counts exclude COM property reads inside the real node description; describing 255 additional admitted nodes is intentional extra work. No elapsed speed claim. Cases cover nested queued siblings and parent indexes, all-small-tree structural checks, exact/under/over limits, deadline exhaustion before and during drain, depth limit, unlimited traversal and no extra discovery once saturated.

## Reproduce

From a disposable checkout of baseline with Rust and Python 3 available. Set `H` to this handoff folder; use a new temporary directory for the fixtures. The helper does not compile or run a UI provider.

```sh
set -eu
D=$(mktemp -d)
git show f47efd375dbeb8a7f0d00d98043e0bd40dc2b3de:src/uia_explorer.rs > "$D/before.rs"
git apply --check "$H/uia-frontier-budget.patch"
git apply "$H/uia-frontier-budget.patch"
for version in before after; do
  src="$D/before.rs"; [ "$version" = before ] || src=src/uia_explorer.rs
  python3 "$H/extract.py" "$src" > "$D/test.rs"
  rustc --edition 2021 --test "$D/test.rs" -o "$D/test"
  if [ "$version" = before ]; then ! "$D/test" --test-threads=1; else "$D/test" --test-threads=1; fi
done
```

Integration acceptance: run the regular UIA CLI on a deterministic, locally owned Windows fixture with more immediate children than its node budget. Confirm report count, depth/path/index references, truncation and time-budget behavior; do not capture real desktop labels. The portable tests prove the traversal logic, not real provider or desktop timing.

Baseline 4/10, candidate 10/10 portable test groups. The structural test checks 6,787 small tree/budget combinations, distinct node IDs, count, truncation status and parent order. Whole-project Windows-GNU target typecheck including tests passed (11.33 s warm). No native Windows session, execution of controls or live installation.
