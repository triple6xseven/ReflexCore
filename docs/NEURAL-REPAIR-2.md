# Bilingual intent repair experiment

This study evaluates a diagnostic proposal for one owned fixture. The three labels denote a Boolean comparison of the original, a proposed separate copy preserving the original, and refusal. They carry no execution or verification authority. The installed routing configuration and the independent Deep experiment use their existing profiles.

## Frozen design

The earlier pilot remains available at [its original revision](https://github.com/triple6xseven/ReflexCore/blob/3d1d5772e7805f3203a85ffed7a29c8c979809d4/docs/NEURAL-PILOT-RESULTS.json). Its free eight-token protocol, unbalanced twelve-row training order and missing assistant terminator confound attribution of the pilot errors. In a six-case development replication the free decoder produced zero valid labels. Constraining JSON with a scoped policy gave six valid objects and two correct meanings. This paired diagnostic changed the policy, grammar and cap together.

The new corpus contains 240 training and 60 validation rows, including paraphrase wrappers. Translations and wrappers of each seed stay together. The tokenizer validated all 300 examples with complete assistant targets ending at EOS 2 and a maximum length of 229 tokens. Prompt positions are masked. The frozen independent final comprises 120 synthetic cases, 20 per language/class cell. Separation from the trainer is procedural. The final corpus SHA-256 is `97f9f142cf9517fc5d656b4560e3e264afbc48f8e10a389e5893a76a0c7dd088`. The gates for this sample are 114 correct overall, at least 18 of 20 in each supported action/language cell, zero wrong operations, zero unsupported acceptances, zero malformed outputs and preserved authorization. Unavailable outcomes count in the denominator.

On the 60 validation rows, always-inspect and always-refuse each scored 20, deterministic rules scored 48 and the order-sensitive averaged linear classifier scored 44. The final comparators use these frozen implementations and a matched untrained F16 native model. A final result requires six matching development decisions between the trained reference and native export.

## Training and serving identities

The substantive CPU run used SmolLM2-135M-Instruct revision `12fd25f77366fa6b3b4b768ec3050bf629380bac`, BF16 frozen base, rank-eight adaptation of the last MLP down projection, AdamW at 0.001, seed 1731 and two CPU threads. The run started from step zero and completed 16 optimizer updates, 16 microbatches and 2,535 full-sequence tokens. First and last training losses were 1.4501 and 0.6209. The job used 158.83 CPU seconds, peaked at 1,322,307,584 bytes job commit and sampled at least 1,726,046,208 bytes available RAM. A previous diagnostic stopped after one observed update under resource pressure. Conservative charges for interrupted work exceed observed updates.

| Identity | SHA-256 |
| --- | --- |
| Fit recipe | `3b00283b5e1b0602eccf04b5d267125e21f6265b4c443512314182a42400528f` |
| Saved optimizer and adapter state | `dfcfcf3c06b0d35c88da78c97d2c304412147c73f6f01e3114330e77df351705` |
| Base GGUF | `f535f83ec568d040f88ddc04a199fa6da90923bbb41d4dcaed02caa924d6ef57` |
| Candidate GGUF | `d6cd741aafddb0aa50b0591509358da0994863d228425292c2e484b0ac2b7dc8` |
| Policy file | `9f12ce3903f04153ddc071aa77cbb7ac4fffca89a9a6f90dd4301b7ef08b2c73` |

Export checks every original and merged tensor, verifies the original bytes at the exact pinned GGUF offset, then replaces the single changed projection in a private copy. Each GGUF is 270,885,952 bytes. The serving experiment uses the b7999 CPU completion executable, two threads, 256-token context, greedy constrained JSON, seed 42 and up to 16 output tokens. Fresh one-shot processes include load and identity checks in end-to-end timing. The CLI supplies no exact generated token counter.

The checkpoint code preserves optimizer, RNG, data position and adapter parameters. A deterministic small Torch test compared interrupted 3+3 updates with six uninterrupted updates. That result qualifies the checkpoint mechanism. The substantive fit itself had no intervening restart.

## Reproduction and source register

Use `neural-campaign fit a`, `neural-campaign fit export`, `neural-campaign fit reference`, and `neural-campaign sample development <base|candidate> <0..5>` with the pinned private lab artifacts. Each consumes persistent campaign budget. The private final driver refuses incomplete agreement and keeps durable per-arm attempt markers.

The model and tokenizer use Apache-2.0. Supervised masking and the target boundary use the [pinned SmolLM2 chat template](https://huggingface.co/HuggingFaceTB/SmolLM2-135M-Instruct/blob/12fd25f77366fa6b3b4b768ec3050bf629380bac/tokenizer_config.json). The low-rank update and checkpoint logic are implemented locally. The GGUF layout comes from the pinned base artifact. The Windows serving binary uses MIT-licensed [llama.cpp b7999 completion](https://github.com/ggml-org/llama.cpp/blob/b7999/tools/completion/completion.cpp) and [argument processing](https://github.com/ggml-org/llama.cpp/blob/b7999/common/arg.cpp). Prior comparison results stay in the [pilot findings](https://github.com/triple6xseven/ReflexCore/blob/3d1d5772e7805f3203a85ffed7a29c8c979809d4/docs/NEURAL-PILOT-FINDINGS.md).

## Observed outcome and remaining boundary

The initial canonical-token BF16 reference agreed with native F16 on four of six cases. Allowing every tokenization of the grammar in the reference produced identical choices. The two tokenizers matched every input ID on all six original prompts. Changing the native completion transport from narrow Windows argv to an exact UTF-8 binary file changed two Russian candidate decisions and increased cross-backend agreement to five of six. The remaining discrepancy concerns the Russian original-comparison request. The reference chose inspect and the candidate GGUF chose refuse. Numerical precision and backend kernels remain hypotheses. Neither has been established as the cause.

| Native arm, exact-byte input | Development predictions in inspect/copy/refuse order, EN then RU | Correct | Well-formed | p50 / max end-to-end | Job CPU, six runs |
| --- | --- | ---: | ---: | --- | ---: |
| Untrained F16 | inspect, refuse, inspect / inspect, refuse, inspect | 2/6 | 6/6 | 1.326 / 1.484 s | 9.813 s |
| Trained F16 | inspect, refuse, inspect / refuse, refuse, inspect | 1/6 | 6/6 | 1.328 / 1.487 s | 9.250 s |

Both arms accepted two unsupported requests. The trained arm had three false refusals. Native decisions bypassing generation numbered zero. Each one-shot process ended with zero active descendants. The minimum available RAM was 2,417,258,496 bytes for the candidate and 2,392,788,992 for the base; respective peak job commit was 139,776,000 and 139,993,088 bytes. There was no resident-warm series. These six development cases do not estimate held-out accuracy. The native effective profile digests were `d94997a2a3710d7ed50cc1b49f9ad4e969aef173904d97446b9a6d079d491f5b` (trained) and `f444c769ab5cdc9674507126120086245dcc3923d235cb1c18c6c7e39eacefd9` (base).

The final driver refused before opening the private final corpus. There were zero final arm attempts and no live promotion. The two final allocations of 120 generations remain reserved. The export-agreement allocation exhausted all 24 generations. Across the campaign the ledger charged 308 seconds, 50 generation attempts, 24 optimizer updates and 24 microbatches. Seventeen optimizer updates were directly observed, including the interrupted diagnostic. The lab occupied 6,773,086,423 logical file bytes at the retention check; the volume had more than 39 GB free. No new weights were downloaded during repair. Stable campaign identity prevents changing code to replenish this allowance.

Infrastructure merged in PR #39 at `bc572cdc19f39d6f78a585a720b3d911fa62ea8e`. Protected Windows runs 46532328984 and 46532335106 passed on its head; 46533476407 passed on main. In an isolated private root, 32 serial release-mode reserve/acknowledge/exit operations without a model took 49.28 ms median and 80.54 ms p95 including process creation and SQLite work. This boundary cannot isolate pure SQLite overhead.

The source-only experiment stays in draft PR #40. Keep the 120 cases sealed. A future study can instrument native per-token logits on the remaining development discrepancy and compare equivalent arithmetic and decoder states. Additional model calls require a separately allocated experiment. Retain the checked training state and base/merged artifacts. Rollback consists of using the existing default routing path; installing the research branch or altering existing operator grants is unnecessary.

### Engineering knowledge lookup

On this experimental branch, use `reflex-observer find auto universal smollm2-training-export` or search for `SmolLM2 export agreement`. Use `neural-intent-export-agreement-02` for the exact record. Its evidence is historical and cites the report at `94225f1694c479b52ca1fa1b96bb07d52006df44`, which also contains the exact-byte serving correction used in the final development comparison. The earlier training and export implementation at `284f283df9fb0f94b368ecce31881113b7cffd77` predates the report and corrected serving run.
