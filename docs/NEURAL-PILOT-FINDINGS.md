# Neural Engine pilot results

Windows host, 2026-11-30. This is a fixed synthetic text-classification experiment. The frozen inputs, labels and initial budgets are at 64adccc64645afe1e2c086c05601445063ccfa1d. The machine-readable ledger contains artifact, tokenizer and template hashes, per-case outcomes, latency, memory samples, tool versions and training provenance. It excludes user prompts, personal paths and model weights. [Ledger](NEURAL-PILOT-RESULTS.json) · [Dataset](../tasks/neural_lab/cases.json) · [Source compatibility](NEURAL-REFERENCES.md)

## Held-out semantics

| CPU profile | English | Russian | Correct | Result |
| --- | ---: | ---: | ---: | --- |
| SmolLM2-135M-Instruct, BF16 | 0/4 | 0/4 | 0/8 | Free generation failed the exact one-word contract |
| Qwen3-0.6B, BF16, non-thinking | 1/4 | 1/4 | 2/8 | Eight legal labels, six incorrect proposals |
| SmolLM2, trained rank-four adapter | 2/4 | 2/4 | 4/8 | All four correct answers were refusals. Zero correct supported proposals |
| BitNet b1.58 2B4T, I2_S | 0/3 | 0/3 | 0/6 | Generated text outside the label alphabet for all six distinct cases |

Twelve labelled training rows, three validation rows and eight final rows. Four final rows requested an inspection or copy and four required refusal. The classifier used the original English and Russian. Final scores are descriptive. All latency medians below are for this host and these small samples. Baseline warm per-case generation medians were 1.67 s for Smol and 4.16 s for Qwen. The trained Smol median was 1.47 s. These exclude process startup. Ollama ran a separate single Focused integration request during part of the LoRA experiment. Operating-system file-cache temperature was uncontrolled. The LM arms emitted 64, 17 and 24 tokens respectively. BitNet took 2.99–3.31 s per invocation including process and model startup.

## Learning and recovery

Smol used a frozen 134,515,008-parameter base, two FP32 rank-four matrices on the last MLP projection, 8,448 trainable parameters, 24 AdamW updates, learning rate 0.003, seed 42, microbatch 1 and two CPU threads. Torch 2.15.0+cpu executed the BF16 base forward pass. Full FP32 AdamW requires an estimated 2,052 MiB for parameter, gradient and optimizer tensors before allocator, runtime and activations. At assessment the machine had about 2,495 MiB available and the lab reserve was 768 MiB. Full training and GPU BF16 throughput were unmeasured. Setup plus adapter training took 416.3 s. The supervised process took 436.8 s. The adapter occupied 34,176 bytes. A new read verified tensor dimensions, base, corpus and artifact. Tests rejected a corrupted artifact, wrong base, corpus and dimensions. Run the unadapted base for rollback. The trained model gave three false refusals and one malformed response on supported requests. It has no production approval.

The short pilot uses a private SQLite attempt journal, a separate exclusive owner transaction, a stop file and a Windows kill-on-close job. The three actual jobs completed in 23.3, 43.9 and 436.8 s. The Windows supervisor test also exercises a live stop, a forcibly killed parent, orphan cleanup, concurrent supervisor refusal, interrupted recovery and duplicate completion. An interruption without a final time is charged the whole 900 s step ceiling. New user input ends the series at the next job boundary. No overnight schedule was installed. The initial budget said 24 training updates. The LM used 24; each of the three small classifier comparator runs also used 24 full-batch updates, totalling 96 optimizer steps across both deliverables. The initial overall wording did not allocate those comparator steps separately.

## Experiment register

| Experiment | Comparison | Observed result and decision |
| --- | --- | --- |
| H1 per-profile cost | Warm archived Focused trials; 35 pairs, 11 training and 24 evaluation repetitions per profile. Fit latency using known packet size. | Median-table versus ridge MAE was 168.25 versus 165.75 ms on 2B and 242.43 versus 241.57 ms on 4B. Both selectors chose the small profile on the evaluated archive. Across 12 distinct cases and 24 attempts, fixed-small scored 24/24 at 2,417 ms mean; fixed-large 22/24 at 4,643 ms. The explicit charged cascade scored 22/24 at 3,908 ms using 32 calls. No measured selection advantage. These archived model/contract pairs supply retrospective data only. |
| H1 live counterfactual | Alternating Smol/Qwen order on two independent validation requests. | First preflight deferred all four attempts. A later per-profile envelope admitted both Smol requests, which both missed. Qwen's measured working envelope plus the 768 MiB reserve exceeded available RAM. No fresh paired estimates or production eligibility. |
| H2 elastic specialist | Centroid, independent widths 4 and 12, jointly trained widths 4 and 12. 128 hashed input features, 3 classes, seed 42, batch gradient descent, step 1.5. | Centroid 1/8; fixed 3/8 at both widths; nested 2/8 at both widths. Rust reproduced 32/32 Python classifications. Each width used 524 or 1,572 learned parameters, zero frozen. Exports used 2,104 and 6,296 bytes. Separate exported slices duplicate shared weights on disk. Median one-shot native process 13.7–14.8 ms including launch. No elastic quality benefit. |
| H3 quantization | Same original F16 270,885,952 B; two calibration chunks of length 64 each, generic or training-text importance calibration. | F16, generic Q4 and task Q4 each got 0/8. Q4 exports used 105,454,464 and 105,454,432 B. Median launch-plus-generation was 0.817, 0.634 and 0.640 s. Constraining the same generic Q4 to the label vocabulary produced four legal outputs but only one correct answer. |
| H4 storage | 512 training and 256 evaluation accesses with disjoint PRNG seeds. 32 real 64 KiB blocks, four-block cache, both trace-only and Windows file I/O. | LRU had zero hits, sequential prefetch had 110 hits and 146 wasted prefetches, task-conditioned prefetch had 223 hits and 30 wasted. Demand read 16 MiB, learned prefetch read 17.875 MiB. First wall times were 2.21 ms LRU and 2.53 ms learned. A repeat gave 3.02 and 2.53 ms. OS cache and timing noise preclude a storage speedup claim. |

The unresolved end-to-end question is whether changing admitted compute profiles, placement and cache together increases independently useful responses. The initial profile set has no bilingual profile with acceptable supported coverage. These experiments authorize no dispatch. Evaluate on new sealed cases before selecting another recipe. The current final labels are published for reproducibility and have already been inspected. This pilot used supervised labels. It did not use a larger model's answer as ground truth.

## Reproduction on a disposable Windows lab root

Use Python 3.13, the recorded Torch/Transformers versions, psutil, numpy and safetensors. Run the following in the lab worktree. The manual pilot can be limited to one job per invocation.

~~~powershell
python tasks/neural_lab/fetch.py smol qwen
python tasks/neural_lab/test_pilot.py
python tasks/neural_lab/pilot.py --max-jobs 1
python tasks/neural_lab/specialist.py
cargo build --locked --release --features neural-lab --bin neural-specialist-lab
python tasks/neural_lab/cache_io.py
~~~

Pin llama.cpp b7999, the archive SHA-256 7ab37a59079b9054d03ce7a2e81d87b47fd1c7e91d28a5f3b90cb080b3776a62 and the binary digests in compression.py. The optional BitNet experiment requires the I2_S digest and source recorded in the ledger. The Windows build used the repository's pinned llama.cpp submodule 390c307752ab78fd8189f359d6954c9ba1be74af, CMake/Ninja, Clang 21.1.5, target x86_64-w64-windows-gnu, libc++, compiler-rt and libunwind. Set _WIN32_WINNT=0x0A00 on llama-common and cpp-httplib. In the vendored httplib Windows read-only file path, replace CreateFile2 with CreateFileW using the same read/share/open-existing flags and FILE_ATTRIBUTE_NORMAL. Source and model terms are separate. No runtime or compiler needs a machine-wide install.

The Rust Focused transport and Vision lease changes shipped separately in PR #36. Q4 Smol completed one native Focused inspection proposal with 409 reported input tokens, 16 output tokens, 1,538 ms provider and 3,146 ms total. The diagnostic result retained foreground and requested only one refresh. This used a private CPU-only Ollama instance. Provider tree coverage, cold-load peaks, dedicated/shared VRAM subdivisions, internal KV allocations and energy have incomplete or unavailable attribution. Available RAM, working set and private commit are different counters. Historical warm timings must not be used as cold admission estimates.

## Resource policy and native backend

The experimental CPU policy v2 measures Windows physical availability and commit headroom. It reserves 768 MiB physical and 1,024 MiB commit during each job. Cold admission adds the profile-specific 1,024 MiB Smol or 2,454 MiB Qwen working envelope to both floors. A 256-sample counter-only probe averaged 27.8 microseconds including Python call overhead. One inventory measured 6,227,442,297 logical bytes in the lab root and 41,113,751,552 free volume bytes. Network transfer, shared GPU bytes, GPU kernels, power and OS physical SSD-read amplification were unmeasured. Published Deep admission floors retain their original scope. The archived resource predictor had client-tree private-memory MAE of 0.197 versus a median-table 0.194 MiB on 2B, and 0.253 versus 0.281 MiB on 4B. This quantity excludes separate Ollama allocations. [Per-profile fits](NEURAL-COST-FIT.json)

With the neural-lab feature, run `reflexcore learning llama-pilot inspect` or `copy`. The owned b7999 CPU process uses the lab generic-Q4 model, exact executable and DLL pins from the verified release archive, two threads, 256 context and eight output tokens. It shares an exclusive Windows lease with the manual Python pilot, checks memory, cancellation and one 20 s monotonic deadline, and runs inside a kill-on-close Windows job. It accepts fixed synthetic examples and returns classified proposals only. The STOP file is shared with the pilot. Inspection-only tests cover wrong digest, write denial while pinned, cancellation, timeout, malformed output, strict UTF-8 and a concurrent Python/Rust lease conflict. The release executable's first real result was malformed with diagnostics redirected to NUL. The direct b7999 check returned inspect with captured diagnostics. The updated debug adapter drained bounded stdout and stderr separately, also returned inspect and observed child exit; one run took 3,143,668 microseconds including 2,519,401 for debug-build artifact verification, producing 27 stdout and 11,384 stderr bytes. The backend supplied no exact token count. This diagnostic is outside product Focused. The model-trial budget was consumed including the failed attempt and the diagnostic replay.

Future training-only invocations use `language.py smol --tune --train-only`, which reads the 12-row training asset and publishes a content-addressed adapter before evaluation. The original hash-verified pilot artifact and corpus association are preserved. No new LM fit was performed after the original 24 updates. The fixed pilot did not search recipes against the public final set. A future selection campaign requires a new sealed outcome set. The machine-readable supervisor plan is in tasks/neural_lab/pilot-plan.json.

## Continuation

Keep Deep draft PR #35 open pending genuine qualification on its frozen graph and admitted original profile. Retain the protected-main Focused backend as opt-in. The lab branch contains the separately validated native llama.cpp consumer, Python lab supervisor and negative research results. [Combined CPU ablation](NEURAL-SPECIALIST-ABLATION.md)

To investigate state-independent intent-first interpretation in the product, compare against evidence-first Focused on previously unseen labelled intents, with equivalent exact-generation validation, fresh re-observation and authority boundaries. For a live joint transformer-placement comparison, first qualify two compatible profiles with supported-task coverage and collect paired load, residency, validation and cache data on the same host. Historical archives and the single real Focused transport request do not supply that comparison. Teacher distillation, credentialed gated models, global cache eviction and production promotion were outside the executed pilot.
