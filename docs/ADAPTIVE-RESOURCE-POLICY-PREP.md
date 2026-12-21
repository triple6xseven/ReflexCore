# Adaptive resource admission study

This November 30 design used baseline `9678e47fed58398f72f35751b0ed4fd06e0143f1` and candidate `b24518c6a5a671a11a81b19ac87ee91e6c6b8eb7` from [draft #35](https://github.com/triple6xseven/ReflexCore/pull/35). The rules and experiments below are proposals. The [preflight](#resume-preflight) stopped before inference. See the [runtime guide](COGNITIVE-RUNTIME.md) for supported execution and [provider admission](NEURAL-MANAGED-EXECUTION.md#interrupted-model-loads) for recovery.

## Model-independent admission

Use a pure decision function over a request's existing budget and a timestamped resource sample. Supply the monotonic clock and sample as inputs. Keep model loading and all provider requests outside the function. Keep the policy above the existing router, with the existing cancellation and authority boundaries.

| Condition in evaluation order | Decision |
| --- | --- |
| Cancelled or deadline exhausted | Stop with the existing cancellation or budget reason |
| Deterministic trusted route or satisfied goal | Use Reflex without probing Ollama |
| Request blocked by evidence, capability, or authority | Preserve the existing refusal |
| No qualified profile for this contract | Refuse the profile as unqualified |
| Resource counters missing, stale, or internally inconsistent | Defer with a typed reason |
| Available RAM or commit headroom below the existing floor | Defer for resource pressure |
| Profile missing from resident models or another model is resident | Defer for residency under the warm-only contract |
| Exact single resident digest, compatible context, sufficient lease and remaining time | Admit one bounded generation |

Identity is the exact model digest, contract version, effective context and sampling configuration. Store profile measurements separately from qualification status. Use monotonic sample age and resample immediately before generation. A fit estimate cannot guarantee subsequent admission. A future cold profile must establish an observed resource envelope and reserve enough headroom for loading and validation. Retain the floors of 1536 MiB available physical RAM and 2048 MiB commit headroom. Board VRAM, reported model residency, available RAM and commit headroom are separate counters.

First tests should use synthetic inputs to cover exact boundary values, stale and absent counters, cancellation precedence, insufficient request time, unrelated resident models, profile mismatch, and deltas between the first and final samples. Assert zero provider contact for all stop decisions. Collect latency and memory evidence for each exact profile before using any ranking rule. Do not introduce loader-side effects in this checkpoint.

## Isolated Deep profile experiment

Use the already installed `qwen3-vl:2b-instruct` digest `afc393e3572c07db0bc84aa460d928a16c75f3fbb9ca9e0dccc4fbd2dafb573e` (Q4_K_M) only in a separate candidate built from the Deep source. Add a test-only profile selector that continues to pin the selected name and digest through both inventory and residency checks. Preserve the 4B path and Focused selection. Keep the existing Deep v1 graph and prompt, one generation per request, temperature 0, seed 42, requested context 1024, maximum 96 output tokens and the existing warm residency bounds. Record actual reported context and quantization and preserve the sole-resident and lease checks.

Run the unchanged frozen held-out suite twice with each admissible profile. Count exact graph semantics and native dependency validation separately. Report all genuine requests, correct graphs, false acceptances, false refusals, deferrals, tokens, warm latency, graph validation latency, minimum sampled available RAM and peak VRAM. Compare between profiles only when both have actual Deep samples under equivalent settings. Focused 2B failures are historical semantic evidence for another contract.

## Resume preflight

Available RAM was 3283 MiB, commit headroom 7589 MiB and free board VRAM 3935 MiB of 4096. Ollama had no resident models. The 4B cold-load estimate from the previous observed drop calls for 3775 MiB before warming, leaving a 492 MiB shortfall. For 2B, the archived cold Focused trace recorded a 901 MiB minimum, 635 MiB below the same floor. That trace followed a 4B run and does not establish an isolated 2B cold envelope or a safe preload threshold on this host. This preflight made zero generation calls. No Deep semantic accuracy, graph-validation latency or model token data was measured. Revisit with independently demonstrated safe headroom or a single already-resident, exact profile admitted by the existing floors.
