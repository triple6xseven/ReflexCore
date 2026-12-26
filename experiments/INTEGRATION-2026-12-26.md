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
