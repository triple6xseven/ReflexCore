# What the December research can reproduce

These experiments run separately from Studio. The Windows installer excludes this directory. The revisions below retain the original sources, including unsuccessful candidates. None of the temporary workflow launchers are active on main.

## Search and desktop decisions

- [Frozen retrieval panels](knowledge-embedding-shadow/baseline377) preserve the three independent query sets and their scorer from #377. Use the original commit for that observer. In panel three it recovered 13 of 16 English cases and 0 of 16 Russian or mixed cases. The shipped observer keeps its current ranking, cursor and scope checks.
- [Embedding](knowledge-embedding-shadow), [gloss](knowledge-embedding-shadow/gloss), [reranking](knowledge-embedding-shadow/cross) and [span evidence](knowledge-embedding-shadow/span) include their own evaluation conditions. The source tree contains no model weights. A supporting record can still yield an unsupported claim.
- The [free-form parser](literal-nl-parser-shadow) answered 1 of 76 applicable queries exactly and abstained on all 52 negative cases. [Guided choices](guided-query-shadow) and [read-only session ownership](guided-query-shadow/OWNER-README.md) are separate, explicitly confirmed experiments. The [Find evaluation](find-source-shadow) uses a simulated driver. These results do not measure real user success.

## Windows image measurements

The [Shelf comparison](transfer-qualification/owner-handoff/doty-shelf-ab-4c4759a) preserved image output. JPEG and WebP median process cycles improved by 7.95% and 3.71%, below the 10% goal. [Windows run](https://github.com/triple6xseven/ReflexCore/actions/runs/51615653107)

The [Media Hunter burst harness](transfer-qualification/owner-handoff/doty-media-burst-7279fb3) measures the original private command in revision #420. The command stays out of the product. [Windows run](https://github.com/triple6xseven/ReflexCore/actions/runs/51619029192)

| Images | Existing p50, ms | Burst p50, ms | Existing median peak commit, bytes | Burst median peak commit, bytes |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 26.46 | 27.05 | 1,540,096 | 1,579,008 |
| 4 | 148.93 | 77.85 | 1,978,368 | 2,084,864 |
| 8 | 269.02 | 102.45 | 1,982,464 | 2,269,184 |

The single-image case was slower. At eight images median peak committed memory rose by 14.5%, exceeding the 5% allowance. These measurements cover the worker on the hosted runner. They do not measure perceived speed in the Studio window.

## Recover the exact source

The original commits are parents of the integration history. From a full clone, use `git show <commit>` to inspect one change or `git archive --format=zip --output=study.zip <commit>` for a separate, inactive source copy. Run each study only in its documented environment.

| PR | Source commit |
| --- | --- |
| [#377](https://github.com/triple6xseven/ReflexCore/pull/377) | `fd2cfaea84ae6c16e0b7089b9d213d921c6a7760` |
| [#387](https://github.com/triple6xseven/ReflexCore/pull/387) | `13a1eeff93e29d052a8433ac3dc69489b7e9ce17` |
| [#394](https://github.com/triple6xseven/ReflexCore/pull/394) | `a187d2b9ee5c9637587b2b4f860e53e93fcddebb` |
| [#398](https://github.com/triple6xseven/ReflexCore/pull/398) | `13b693321fdb0f002e58ae885f0ce03ff98380d9` |
| [#401](https://github.com/triple6xseven/ReflexCore/pull/401) | `a7d7e3145a0e67234b9ad4a44e2d873c54382a2a` |
| [#409](https://github.com/triple6xseven/ReflexCore/pull/409) | `7e5f8839e1a3e28e11ae05ee1fac4e91ca8b477f` |
| [#413](https://github.com/triple6xseven/ReflexCore/pull/413) | `e961b8de8c9b53b80ee269c48bb5e77a41f8df74` |
| [#415](https://github.com/triple6xseven/ReflexCore/pull/415) | `b7ce8249a732a3a63a316edc7a388af9648f32d6` |
| [#411](https://github.com/triple6xseven/ReflexCore/pull/411) | `4f6cfc515b9c8904884e5fcaa50888c7e4dc58bf` |
| [#420](https://github.com/triple6xseven/ReflexCore/pull/420) | `6775446ef794875d83b0e7268b3972491353b5df` |

## Earlier experiments and how to resume them

The live lab sessions below need a separate environment. Review the exact revision in a new directory with `git worktree add --detach ../reflex-review <commit>`. Replace `<commit>` with the full hash from the source link. Keep a separate runtime and use only the experiment's own fixtures. A suggestion, a dispatched action and a verified outcome are three different results.

| Source | Available in this tree | What is still unproven |
| --- | --- | --- |
| [#35](https://github.com/triple6xseven/ReflexCore/pull/35) · [a37f54a8](https://github.com/triple6xseven/ReflexCore/tree/a37f54a8252319cc49d3ee03c3d1e170fa413fd9) | The current Focused planner and its evidence checks remain available. | Deep decomposition deferred all eight supported cases with no resident model. Run the frozen suite with the pinned resident model and adequate RAM before adopting the new route. |
| [#37](https://github.com/triple6xseven/ReflexCore/pull/37) · [c6454915](https://github.com/triple6xseven/ReflexCore/tree/c64549153101c647b9f3d6e8ad800585901f335b) | `cargo test --locked --example inspect_rns1` checks the legacy reader on synthetic bytes. Given a trusted receipt, `cargo run --locked --example inspect_rns1 -- <file> <sha256> <width>` inspects a checkpoint without launching a model. | The factorial trial missed its 10% target. The original weights and training ledger are outside the distribution. |
| [#53](https://github.com/triple6xseven/ReflexCore/pull/53) · [025e124c](https://github.com/triple6xseven/ReflexCore/tree/025e124c0780edcc30bc7a5fab37f452ded5c134) | The route reader measures static overlap and corridor reuse. The archived replay from #78 is in the experiment history. | The adaptive rollout was reversed. New trials require a separate interactive evaluation. |
| [#60](https://github.com/triple6xseven/ReflexCore/pull/60) · [0094ff98](https://github.com/triple6xseven/ReflexCore/tree/0094ff98b6360da84ba1169a78cb73593431c0fe) | The geometry report distinguishes equal and unequal travel distances. | Recovery needs matched reversible obstructions and independent witnesses for the decision and its effect. |
| [#81](https://github.com/triple6xseven/ReflexCore/pull/81) · [603f2343](https://github.com/triple6xseven/ReflexCore/tree/603f2343498e49b406c5db09c6d994879ccc591e) | The existing practice controls retain their defaults. | Verify the optional H and J controls across player, target and round changes in a controlled local session. |
| [#102](https://github.com/triple6xseven/ReflexCore/pull/102) · [06cec3c5](https://github.com/triple6xseven/ReflexCore/tree/06cec3c587c923027418c9bcf3fe84dce44de210) | Existing lobby admission stays in place. | Check player admission, spectator camera and F9 effects in the same live Dev run before enabling the revised path. |
| [#125](https://github.com/triple6xseven/ReflexCore/pull/125) · [132f87f0](https://github.com/triple6xseven/ReflexCore/tree/132f87f0773372f8a0eacb717f81be2320938c77) | Observe rejects early or repeated movement as evidence for a new step. | A live actor, route and engine terminal event must agree before the movement can inform an adaptive policy. |
