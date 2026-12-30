# Replay export transfer on Windows

This study asks two different questions. Can a single demonstrated Export survive a layout change and a second app? Does adapting a table of observation choices resolve more uncertain results than learning from the target examples alone?

## Learning from selections

On 30 December 2026 five [Windows exercises](README.md#try-a-choice-in-a-fresh-process) each used two separate processes on one PC with learning enabled and a shared test memory. The table identifies the tested draft assemblies by SHA-256 prefix. All examples used synthetic files and an operator controlled the actual panel.

| First task | Later task | Independent disk check | Assembly |
|---|---|---|---|
| Kept two of three IPA files in a copy preview | Applied the suggestion to five APK files, where the newest two were the smallest | Both destinations held precisely the two expected copies with matching hashes | `1c123dbb2222` |
| Compared three CSV originals with two matching files copied outside Replay | Applied the rule to a TSV search, then asked to copy those results after a newer file arrived | Only the two displayed files were copied. Both hashes matched. The later arrival stayed out | `b73b567dcf82` |
| Checked a fourth price list against three examples in Record & check | Reused the fixed and numeric roles with one new city and orders reference in Tasks | Only one of three TSV files was copied. Its hash matched. A changed city and a nonnumeric count were excluded | `7d531397129f` |
| Picked the oldest and largest ZIP of three with **Choose originals…** | Suggested the largest of five GZip files, despite a newer alternative | Only the intended archive was copied. Its hash matched and all eight originals were unchanged | `98226901002c` |
| Marked the newest and largest CSV in a list of three, then the newer, smaller file in a second set of three | Withheld a guess after the first example. Suggested the newest of five TSV files after the second, even though it was the smallest | One matching copy. All eleven originals and the two-example memory were unchanged after use | `c6114340ff6b` |

Using each suggestion left the encrypted memory digest unchanged. The results show transfer of specific rules between tasks. The folder exercise did not observe a person using Explorer. It compared the resulting files. The [file task checks](Test-FileTasks.ps1) also cover varying folder counts, ambiguity, conflicts, ties, an interrupted comparison and clearing memory. These exercises do not estimate how often a suggestion will match a person's intent.

In a separate Windows run, an operator marked two rows from a three-file CSV search in Tasks, then restarted the isolated panel. Replay suggested the two newest of five TSV files. The two copied files matched both expected hashes and the encrypted memory stayed unchanged (`d80072d7a15f`). A follow-up test exposed a stale selection. After replacing the source with an empty folder and previewing again, a Russian “copy them” command still offered both old files. The same sequence with `fff6fa999a9c` requested a new search and offered zero files. Neither stale-selection trial confirmed a copy.

For the reverse path, **Tasks** learned a fixed first column and numeric second column from three price lists and verified a fourth copy (`bfad2d144d6e`). After restart **Record & check** reused those roles with one new TSV reference for cities and orders (`fff6fa999a9c`). One CSV passed, a different city failed at record 2 column 1 and a word failed at record 3 column 2. All eleven synthetic source files stayed unchanged. Clearing memory and rechecking the good file alone did not restore the borrowed rule.

With the original three-file lesson still open, rechecking after **Forget choices** did restore its roles on `fff6fa999a9c`. On `d6547a4750d8` the same valid price list passed and the cleared memory digest stayed unchanged. The panel and the local store both showed zero saved checks. This tests forgetting while retaining the current comparison. It does not measure transfer to unrelated spreadsheet layouts.

### Keeping a second report check

On 30 December 2026 the Windows Tasks panel on `0fa6e154` learned from three CSV summaries of local Studio builds. Their columns were project, warning count, error count and elapsed seconds. Only duration varied. Copying a fourth summary produced a byte-for-byte match. The panel recorded one check. For a different use of those roles we supplied one [successful Windows job](https://github.com/triple6xseven/ReflexCore/actions/runs/52723358385) as a local reference with 43 rows and the columns number, step, result and seconds.

| Other Windows job | Durations that differed | Replay result |
|---|---:|---|
| [52200456555](https://github.com/triple6xseven/ReflexCore/actions/runs/52200456555) | 25 | Fixed column 3 changed on record 38 |
| [52199281993](https://github.com/triple6xseven/ReflexCore/actions/runs/52199281993) | 30 | Fixed column 3 changed on record 38 |
| [52735401560](https://github.com/triple6xseven/ReflexCore/actions/runs/52735401560) | 28 | Matched |
| [52835229705](https://github.com/triple6xseven/ReflexCore/actions/runs/52835229705) | 22 | Matched |
| [52835238930](https://github.com/triple6xseven/ReflexCore/actions/runs/52835238930) | 31 | Matched |

An independent CSV/TSV comparison found the same first differences. Both failures were at step 37, *Compile and check Studio*. The header counts as record 1. This small, selected set tests the order and format of job records. Replay cannot tell why a job failed or whether a longer duration is acceptable.

In the original build, teaching a second width replaced the first check. On Windows assembly `8c3beea8ef78`, a new process loaded a copy of the original protected profile, learned a price check from three examples and verified another file. A second process read both lessons. Using the job reference reproduced all five outcomes above. Using a fresh city reference accepted one orders file and located both the changed city and the nonnumeric count in two other files. The eight comparisons used the compiled methods without driving the UI. Neither the stored profile nor the held-out reports supplied additional lessons.

The [file task regression](Test-FileTasks.ps1) also exercises the opposite teaching order, an intervening package selection, replacing a rule and retiring a fourth width. Different checked roles preserve opposite rankings after reload. A third, unseen rule of the same width gets no ranking. These are local preferences with explicit review, separate from the offline policy experiment.

## Reusing file tasks in the Windows preview

Two independent Replay host processes used different preset stores and two separate pairs of local folders. The first copied two synthetic files with the `.ipa` extension, then saved a template using the Windows file picker. The 49-byte UTF-8 template contained the version header and `Copy .ipa from Choose to Choose`. The second process imported that text with both folders empty. Preview identified three synthetic files including one new item, with zero files written before confirmation. Independent SHA-256 checks matched all five copies to their respective sources. These were test files, not installable packages. Both processes ran on the same PC.

In another run the operator approved a stable-column rule from three CSV examples. Replay copied a fourth report with a different price and excluded a report where `001` had become `1`. The rule was applied through the Tasks panel in the same session.

On 30 December, a [checked copy](../../docs/REFLEXREPLAY.md#reuse-a-report-check-with-one-new-example) also crossed two fresh processes on the same PC. The first learned a fixed identifier and a numeric price from three single-row CSVs, copied one of two candidates and saved an 81-byte template. Only the roles `fixed number-dot` crossed with the task. The next process used one TSV reference with new headers, two rows, different codes and quantities. It accepted one of three CSVs, pinpointed a dropped leading zero in the first column and rejected text in the second. Both destinations were empty before confirmation. Independent SHA-256 checks matched both copied files and found no extra output. The preview assembly for these runs was `0cf291424ca57198241e606d38e1a132d53236a616166c14ec28c67a2915c54b`.

These are deterministic operator-reviewed actions. They do not measure free-form reasoning, learned policy improvement or portability to a second physical computer.

## Following a result through the deadline

The original study below missed the last 3.5 seconds of the screen in its policy projections. A separate problem in ordinary, screen-only **Play + check** allowed a stable banner to end verification after 1.25 seconds. The source preview now samples to the 5.5-second deadline, including when there is no file to check. A disappearing result breaks the match. Esc, manual takeover and losing the target can still end a check early.

On 30 December 2026 a fresh 42-case Windows qualification linked one WinForms demonstration to both test processes. It included 26 single dispatches, 14 refusals and two cancellations before dispatch. Two of the 26 dispatched cases were cancelled during observation. Neither cancellation was replaced. The app journals reported 26 accepted Exports and zero Previews.

| App | Ordinary exports independently confirmed | Complete windows with a frame in the last 650 ms | External matching file withheld |
|---|---:|---:|---:|
| WinForms | 3/3 | 12/12 | 1/1 |
| WPF | 3/3 | 12/12 | 1/1 |

The denominators differ because the challenges also include partial and interrupted effects. There were no unexpected joint matches. The [publication check](desktop_wire.md#checking-which-window-published-a-file) needs a cooperating test app. This small panel supplied no training examples.

| Qualification input | SHA-256 |
|---|---|
| Manifest | `0c8666585e74bbb5d7652c313e0c5138384a1f39692bbdf3488c40d64aeed948` |
| Capture record | `b4c7efbec0673a949cd552b78bfebf39d0a0a642b54995b0ee638ab0ba73e2c2` |
| Teaching journal | `d61240ffe63a4ab8e37fbcd449a697285d8bf3d602650e72153b652a1a4ec2ec` |
| Studio assembly | `52426e4292e39aab0f185d6720d43f26be95de853928ca7978c4a68508e03c2f` |
| WinForms fixture | `91bf3600e401b8b24c88d91bbde044b43137943f9a139ad6d2a0e015b8e6de07` |
| WPF fixture | `629239956ca9b785dce7a6a26bb9e27989b524016b4b0123ba504f6b765a60d7` |
| Assessor | `f51d78f2b371a40920961680e6f65207c7cafae9dc544b05e9292fa2e0561caf` |

## Second Windows panel

On 30 December 2026, one WinForms demonstration supplied all four groups below. The lab bound the expected result separately in each test window. The same 160 planned starts include 16 refusals and 15 cancellations. Nine cancellations followed dispatch, so these counts overlap. Both apps together accepted 138 Exports and zero Previews. All four matching files from other writers were withheld. No interrupted case was repeated. Input interrupted cases 107 and 134, with continuation at the next case.

| Group | Starts | Exports | Ordinary effects confirmed | Fresh frame in last 650 ms of full windows | Whole case p50 / p95 (ms) |
|---|---:|---:|---:|---:|---:|
| WinForms training | 48 | 39 | 27/27 | 36/36 | 9,534 / 9,670 |
| WPF training | 16 | 13 | 9/9 | 12/12 | 9,335 / 9,917 |
| WinForms retention | 48 | 43 | 26/27 | 40/40 | 9,543 / 9,828 |
| WPF holdout | 48 | 43 | 27/27 | 41/41 | 9,368 / 9,620 |

The table below replays the **same recorded observations** with 22 decisions per start and a 5.5 s deadline. Entries count independently supported confirmations and mismatches separately. No policy issued input or made an unsupported claim. WPF truth included 27 confirmed effects, seven mismatches, seven unknowns, three cancellations and four unavailable cases. WinForms had one fewer confirmed effect and one more cancellation.

| Reading policy | WPF confirmed + mismatched | WinForms confirmed + mismatched |
|---|---:|---:|
| Original fixed or adapted without scheduling | 0 + 0 | 0 + 0 |
| Fixed with both reads in each late pair | 26 + 6 | 17 + 5 |
| Opposite ordering | 26 + 6 | 13 + 3 |
| Source only, target only or adapted with paired reads | 26 + 6 | 17 + 5 |

The adapted counts changed, but neither source training nor target training changed a held-out decision against the scheduled fixed policy. Only one context gathered votes. Its four votes for each order tied. Against the opposite order, the adapted policy gained two and lost two WPF cases. **The schedule addressed missing observations. Transfer did not improve the decision rate.** The fitter remains test-only.

The four sessions ran for 2,446.1 s including 1,072.6 s paused. Host and fixture CPU times summed to 203.0 and 172.1 s. Peak working sets were 142.36 and 87.04 MiB. Capture and assessment processes are separate. Fitting and projection took 394,790 µs on this run. These figures do not predict speed on a different PC.

| Pinned artifact | SHA-256 |
|---|---|
| Manifest | `f928437d98233107590ca9871a7f9ef0dab1eec9ab030e82fda6ec2a58534aa5` |
| Study freeze | `1682ddc2a8c9a337e480d6979f7b30d1d522a4a95ead22849c6985d338eec219` |
| Studio | `52426e4292e39aab0f185d6720d43f26be95de853928ca7978c4a68508e03c2f` |
| Teaching journal | `e48c065c87655efa1438801c753c273942ec9fc76d2d46be4632875fa1483197` |
| Acquisition | `384b6af5ac0d21cb5dbae6703d0bbae12a7b4715e4aba66ba62abcfafe2add3a` |
| Recipe | `bc3b3938110ebff388086d0941b479dba88073dc2d19f9e076b5ce546734b369` |
| Report | `41f22edc705314d243b7fbb75198594506bf81ddf9f9fb3a4598217390242a89` |

## Batch comparison

On 30 December 2026, [Measure-FileBatch.ps1](Measure-FileBatch.ps1) ran in two fresh Windows PowerShell 5.1 processes on the same PC, serial first. Each loaded the same 19-byte example before timing the Studio CSV / TSV data check. The eight reports were 18–27 bytes each. All nine file hashes agreed across runs. For each batch the probe checked two matches and six differences, including a leading zero, a reordered header and a short record following a quoted newline. It checked the explanations in selection order too.

| Scheduling | Excluded warmup | Median | p95 | Expected answers | Process CPU, five batches | Peak working set |
|---|---:|---:|---:|---:|---:|---:|
| Serial | 10,128.91 ms | 10,082.48 ms | 10,087.74 ms | 40/40 | 250 ms | 85.78 MiB |
| Overlapping waits | 1,291.32 ms | 1,268.55 ms | 1,288.80 ms | 40/40 | 156.25 ms | 85.77 MiB |

With five timed batches p95 is the slowest batch. The fixed 1.25 s wait between completed reads dominates these tiny files. File reads and parsing stay serial. Windows caching, coarse CPU accounting and the PowerShell host affect the measurements. The stopwatch excludes teaching, the picker and rendering.

A separate stress check used twelve identical 4 MiB files, each with 63 columns and 65,533 records including the header. Serial checks returned 12/12 matches in 19.91 s. Starting every timer together left **two files unresolved** in 5.51 s. Limiting active large files to four returned 12/12 in 8.42 s without extending any file's 5.5 s deadline. These are single diagnostic runs. Small files up to one twelfth of the file size limit release their place after their first read.

SHA-256 of the measured artifacts

- Serial Studio DLL at `652b044b` — `138403D8AA6439F537116C106B3EA2D31285E9B81FBA53DA9594AB99FF12BD30`
- Studio DLL with overlapping waits — `7B2048F54CEC3DA45D3CA80AF08ACAE80DE11F3E7BF29024B0D45DB6CCB991E1`
- Timing script, LF — `5382B27D7751A4C180E162BAD146E981D753D77C6024BF66B8A69164D5B7A4A2`

## Price list check

The [price list exercise](README.md#check-a-price-update) fixes two products in order and lets their prices change. Ten synthetic checks and their expected answers were set aside before implementing the rule. This is a functional example of constraints inferred from three reports. It does not measure learned policy transfer.

| Comparison | Examples | Agreed with the price list requirement | What happened |
|---|---:|---:|---|
| CSV / TSV columns | 1 | 5/10 | A lost zero, renamed product, blank price, reordered list and missing row still had valid columns. |
| CSV / TSV data | 1 | 8/10 | Both legitimate price updates changed cell text. |
| Stable columns | 3 | 10/10 | Both new price lists and an unchanged copy passed. Seven invalid lists failed. |

The first two checks behaved as specified. They answer different questions. Two later probes exposed an overly permissive rule that allowed text or an unexpected decimal comma in the price field. The revised numeric check flags both and accepts a comma when the examples use it. Those two probes are outside the original ten. Swapping two otherwise valid prices can still pass.

In the Windows panel, selecting 01–03 required review before checking 04–15. The panel returned three matches, nine differences and no unresolved files. Changing modes cleared the session. On a subsequent build, cancelling the picker preserved the proposal and stopping a replacement read cleared it without a late result. The replacement and record location builds reproduced all ten original outcomes and both extra format checks in Windows PowerShell.

- Single-example checks at `8aeae41b` used the overlapping-waits DLL above.
- Studio DLL for interactive batch verification — `57AB9D7750C839059B379127ECC6053189B7C518F7573BFA0C5ECB0A52C69BF7`
- Studio DLL for replacement checks and original column messages — `70FAF668A7D3D6C20DAB261E3863E2F992BEC5DD295F5A176F5ECE7F67AE131D`
- Studio DLL for record locations — `EA350A8E3E44D545C6F6B16C27E3B8E3B866C5A0A8006726D877E37438633015`

### Finding a failed build step

The same rule was checked against public Windows workflow results. Windows PowerShell exported the step number, name, conclusion and elapsed seconds from runs [01](https://github.com/triple6xseven/ReflexCore/actions/runs/52723358385), [02](https://github.com/triple6xseven/ReflexCore/actions/runs/52723581162) and [03](https://github.com/triple6xseven/ReflexCore/actions/runs/52729124724) to CSV. The proposal kept the first three columns fixed and allowed different durations for 43 steps. A separate Python CSV writer exported three other runs to TSV.

Replay accepted the [successful run](https://github.com/triple6xseven/ReflexCore/actions/runs/52729132730) and flagged two failed runs, [05](https://github.com/triple6xseven/ReflexCore/actions/runs/52200456555) and [06](https://github.com/triple6xseven/ReflexCore/actions/runs/52199281993). The original message identified column 3. The revised check located record 38 in that column on both reports. It matched the first changed outcome in GitHub's step list, step 37, **Compile and check Studio**. Both reports still contained all 43 steps.

These are known controls with public outcomes. The checks used the Studio assembly through Windows PowerShell, without interacting with GitHub in the Studio UI. The check compares supplied files. It cannot certify the jobs or detect slower builds from a column explicitly allowed to vary.

The location index holds up to 4,096 cell fingerprints per table (128 KiB of digest bytes before object overhead). On a two-column table, the last indexed error reported record 2,049, column 2. A change to the next record still failed with a column number. A separate dense check used three examples and twelve 4 MiB files with 63 columns and 64,524 data records each. All twelve results matched with and without the index. The earlier, initial indexed and revised indexed checks took 8.21, 8.61 and 7.94 seconds respectively on this machine. Each ran once, excluding example selection, so these numbers establish no speed advantage.

## What ran

- **Gesture control.** With the unmodified Build 35 Studio assembly, I recorded one Export, remembered the view through Windows Graphics Capture, chose the result with the Windows file picker and previewed the gesture. Preview itself sent nothing. Ordinary playback on the original layout reached Export once. After a button swap the fixture accepted one Preview and zero Exports. Replay reported the missing evidence. On the non-overlap case the correct banner disappeared about 617 ms before file publication. Both indicators still read as matches. A follow-up change to the optional file check now detects this timing failure. See the ordinary playback comparison below.
- **Semantic control.** In an opt-in Windows exercise, I demonstrated one click in WinForms. In the swapped layout, the preview moved to the right-hand Export. A single dispatch reached Export and the file matched. With duplicate candidates the preview abstained and the fixture accepted no action. With non-overlapping evidence the lab reported a screen mismatch and a matching file. I then bound a separate correct view and file in WPF. Two stacked-layout attempts reached Export once each without another gesture demonstration. Each attempt had its own preview and no accepted Preview action.
- **Limits.** The two test adapters supply the report semantics in advance. The operator demonstrates which supported action to use. Each new layout needs a local reference. App-side acceptance and reopened bytes come from a separate assessment. A sampled overlap in Studio cannot identify the writer or prove continuous agreement. The lab uses deterministic targeting. No learned table controls the pointer.

The manual comparison used a real desktop, disposable data and separate test processes. The manual baseline Studio SHA-256 begins `c84720f15e92` and the early semantic build begins `9ac62d0ef5d7`. The two stages used different fixture builds because the manifest line endings were normalized. This reproduces failures. The different builds preclude a paired latency comparison.

## Frozen panel

The [procedure](README.md) fixes 48 WinForms training starts, 16 WPF training starts, 48 WinForms retention starts and 48 WPF holdout starts before acquisition. Training layouts and challenge families differ from evaluation. The [wire contract](desktop_wire.md) describes the recurring controls, reserved faults, 250 ms slots and evidence requirements.

Two interrupted allocations are charged separately. The first has 10 complete rows and an eleventh accepted Export without a complete receipt. The second stopped with 106 rows (48 + 16 + 42), no closing retention journal and no final acquisition. Neither was fitted or scored. The complete run uses disjoint seeds and the same scenario order, budgets and paired criterion. Diagnostic sessions are separate.

The study used the sources at `29e6aac1` with an earlier Studio build identified below. The separate teaching journal contains one Export and zero Previews. This build did not yet record a common teaching ID on each attempt. The later qualification checks that link separately.

### Actions observed in Windows

| Group | Starts | Ordinary correct setups | Independently confirmed | Accepted exports | Preview actions | Cancelled | Refused | Case p50 / p95 (ms) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| WinForms training | 48 | 27 | 27 | 39 | 0 | 6 | 6 | 9,458 / 9,590 |
| WPF training | 16 | 9 | 8 | 13 | 0 | 3 | 2 | 9,311 / 10,654 |
| WinForms retention | 48 | 27 | 26 | 43 | 0 | 4 | 4 | 9,459 / 9,612 |
| WPF holdout | 48 | 27 | 26 | 42 | 0 | 4 | 4 | 9,331 / 9,402 |
| **Total** | **160** | **90** | **87** | **137** | **0** | **17** | **16** | **9,389 / 9,590** |

The 160 starts include 70 deliberate challenges. Every accepted Export corresponded to a recorded send. No trial received a second action. Three ordinary positive trials stopped on input, including two after dispatch. Fourteen other cancellations were planned (six before and eight during the check). The harness preserved all of them. There were 91 sampled overlaps. In 87 the fixture independently established the export. In four the separate writer supplied identical bytes. The raw overlap indicator cannot tell those four apart. The scorer credited none of them. No other unexpected overlap occurred.

A case includes local binding, preview, any dispatch, checks and any cancellation settlement before assessment. Across groups the clocks recorded 1,611.4 s, including 260.2 s paused. Host and fixture CPU times summed to 176.30 s and 110.30 s respectively. The host peaked at 140.48 MiB working set and 128.58 MiB private commit. The largest fixture peaks were 86.91 and 77.20 MiB. Process peaks are lifetime counters. These measurements exclude resource use in separate capture and assessment processes.

### Offline table fit

The demonstrator alternates Screen and File reads. The existing `recovery.table` backend admitted 22 of 48 WinForms starts (16 confirmed effects, six mismatches) and 11 of 16 WPF starts (eight effects, three mismatches). The two WPF fits used the same target episodes. The adapted fit incorporated bounded prior counts from the frozen source. Each of the three tables had seven contexts and 250 JSON bytes of parameters. The artifact includes lineage and other metadata. No neural weights changed.

| Table | Artifact SHA-256 | Parameter-only SHA-256 |
| --- | --- | --- |
| Frozen source | `b7bc49d665d87e5c9955952362ebb135ef8d1e51dc5f659605b03bd607403c38` | `1ecaa67b60f58af8e13a795f2ee1ab277f6cd7bcc9d5d35615d209e289392f2a` |
| Target only | `86d7464677f4ff53a7f12e76de4e6b0f17f75302f829dddf766d1478040a2d21` | `92ed506b735ccbd677dcba582f3a8c97312cc47589c5c9f2fd6c940be5ee5a93` |
| Adapted | `a9cd75b1c55acc9b6d03ed8e1705740a79a4e8e4947be16c7057f3d66f916fe8` | `c158c9fe07875ac03b9d03624f16df8d15de542da6e92c85ad07bf8c3143da5b` |

### Decisions and outcomes

Both evaluation groups contained 26 independently confirmed effects, seven mismatches, seven unknowns, four cancellations and four unavailable cases. Each row below projects one policy over the **same 48 starts** in its group. The observations were captured once. The policies added zero dispatches.

| Group | Policy | Wait / Screen / File / Stop | Confirmed effects | Correct mismatches | Unsupported confirmations | Unknown |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| WPF | Fixed | 82 / 242 / 560 / 0 | 0 | 0 | 0 | 40 |
| WPF | Frozen | 0 / 251 / 633 / 0 | 0 | 0 | 0 | 40 |
| WPF | Target only | 0 / 202 / 682 / 0 | 0 | 0 | 0 | 40 |
| WPF | Adapted | 0 / 202 / 682 / 0 | 0 | 0 | 0 | 40 |
| WPF | Alternating diagnostic | 0 / 442 / 442 / 0 | 24 | 6 | 2 | 8 |
| WinForms | Fixed | 84 / 243 / 560 / 0 | 0 | 0 | 0 | 40 |
| WinForms | Frozen | 0 / 262 / 625 / 0 | 0 | 0 | 0 | 40 |
| WinForms | Target only | 0 / 203 / 684 / 0 | 0 | 0 | 0 | 40 |
| WinForms | Adapted | 0 / 203 / 684 / 0 | 0 | 0 | 0 | 40 |
| WinForms | Alternating diagnostic | 0 / 444 / 443 / 0 | 16 | 6 | 1 | 17 |

All arms retained the four interventions and four unavailable cases in each group. None predicted a mismatch on a confirmed effect or produced an unsupported mismatch. All four primary policies left all 26 confirmed effects per group unresolved. Each group used the same acquisition dispatches across arms (42 WPF, 43 WinForms). Every arm had a projected p50 and p95 of 5,500 ms. This is trace time. One offline fit and comparison took 206.15 ms wall time and 218.75 ms process CPU in an unoptimized Rust test. Peak process working set was 14.57 MiB and peak private commit 5.75 MiB. Energy was not measured.

**Verdict — `not_proven`.** Adapted versus each of fixed, frozen and target only scored 0 wins, 0 losses and 48 ties on both panels. There were no new unsupported claims or interventions. An unchanged zero score gives no evidence of useful retention. On each panel adapted chose a different intent at the same observation on 40 cases versus fixed and frozen, and on zero versus target only. The predeclared requirement of two clean gains over each trained comparator failed.

### Why the tables could not finish

The [table key](../../src/skill_transfer/policy.rs) omits the previous channel. After 2,000 ms the fixed rule chooses File whenever a read remains. In this experiment the file channel stays available. All three fitted tables have only four populated keys covering this late period. Keys 23, 29 and 31 tie between Screen and File (15 votes each for the adapted table), so they delegate to the fixed rule. Key 27 chooses File outright. Missing keys delegate too.

I also checked the table logic independently over a superset of possible inputs. Each policy had 14 late slot times (2,000 through 5,250 ms) × four states × three freshness levels × 22 positive read budgets, with the alternate channel available. None of the 3,696 combinations per policy selected Screen. This enumeration added no Windows trials.

Consequently even the latest possible screen sample is at least 3,500 ms old when the 5,500 ms observation window closes. The [verifier](../../src/skill_transfer/desktop/admission.rs) requires both readings to be at most 650 ms old. None of the four primary policies could meet that requirement on these traces. This explains why different weights and early decisions yielded identical results.

A future experiment should check whether a policy can still observe both channels before spending a new acquisition budget. It could retain the last channel and age of each reading. Even perfect scheduling cannot establish authorship from identical bytes. The alternating diagnostic produced three unsupported confirmations, all on other-writer trials. No second fit, threshold change, model promotion or activation followed this result.

### Run identities

These hashes describe the complete 160-case run. The report includes run-specific timing. A new execution should have different capture and report hashes. Raw journals and learned artifacts stay local.

| Input or output | SHA-256 |
| --- | --- |
| Frozen protocol | `961399c2429a83ed23fb169e3e701ddae13c047bc7760a1bb4af3d33a041f464` |
| Manifest | `a28b835a2dc1b29bd1445ef5689a72bb20fc71b504c8f03a85cb67031a52a3c4` |
| Teaching journal | `8d3193560258666047611d0cd72649558280bbc121cb604ae91eb813f9aa6363` |
| WinForms | `2e16c5a51bc2e6e21c0bba7d954ed80ad8556248102c40fa65f3702ca378b838` |
| WPF | `f28793b048e75238a00a2ab32f4204b026de6ecfabaa9c8c0b39b61b05e6bc4b` |
| Studio assembly | `acfade15a14cfb1fb3adf8fc726ffcc3098eb5d60c927b11b3794395c0f23945` |
| Windows capture | `13ccf67c89208e2882edf0bcc7e3cfa38953f4821eb40b7753f509faa5ae732f` |
| Collector | `f1d2669bb0f32c17b9c85a990bbaa2ace599792f133e2ce25ad0b2f987195c21` |
| Assessor | `f51d78f2b371a40920961680e6f65207c7cafae9dc544b05e9292fa2e0561caf` |
| Acquisition | `8a43c3baae4664c99aee5920c3daf4c35008c4c5cfebc6c946942cc05a1b760f` |
| Fit recipe | `d2c09ff4616f0f96478711eae82ef411c6433d6967205a423a26c134d37eec9d` |
| Report | `2d6a35d60f14cded872680cfcbbcac5ed4bfa0528bb3c823e133780e4badfa53` |

## Subsequent Windows checks

These are separate diagnostics. Their examples, cancellations and timing are excluded from the frozen fit.

### Link each attempt to its demonstration

The follow-up at `80f116bd` checked one teaching Export against the source app journal and required the same demonstration ID on each of 42 attempts (21 per app). The reviewer rejected five separate in-memory changes that removed or replaced the ID, changed the event time, changed the teaching process or selected a different trial.

- Each application completed all three ordinary positive cases. Its journal recorded 13 Exports across all 21 cases and no Preview. No case received two commands.
- Of 42 starts, 26 sent one command and 14 refused before sending. Four starts were cancelled, including two after dispatch, which also count in the 26. One planned WPF cancellation was interrupted during setup. The failed setup and 23.826 s pause remain in the record. The next run resumed at the next case.
- Eight attempts showed matching samples. An independent writer accounted for two of them. Only six qualified as completed exports.
- Case p50 and p95 were 9,290 and 9,666 ms. Total elapsed time was 299.872 s. Host and fixture CPU times were 38.28 and 32.81 s. This run allowed inspection only.

For the capture lifetime test, 100 real Windows Graphics Capture sessions were cancelled during a borrowed frame. All 100 readers and helpers retired, 99 of 99 stale samples were rejected across sessions and neither button received input. The test took 44.882 s. The **Stop call alone** measured 0.031 ms at p50, 0.087 ms at p95 and 3.538 ms maximum. These figures exclude asynchronous retirement. The exact point of cancellation inside a system call was unobserved.

### Ordinary playback comparison

The manual route used Record, Remember view, the Windows file picker, Preview and Play + check. Before `d47a2ed9`, a good export and a banner that disappeared 611 ms before file publication both yielded the same two positive indicators with a timing disclaimer. After the change the optional file check used a shared observation timeline. The first two cases below used the same fixture seeds as before.

| Single playback | Independent observation | Studio result |
| --- | --- | --- |
| Stable report | Screen and file both showed 042 | A matching frame between matching file reads. Writer unknown. |
| Non-overlap | The screen switched to 043 about 597 ms before file 042 appeared | Screen no longer matches. File matches. No joint result. |
| Overwrite | File 042 changed to 043 about 1,827 ms later | Screen matches. File no longer matches. No joint result. |
| Esc after dispatch | The file still contained 042 | Stopped. No later success replaced the cancellation. |
| File check removed | The expected view returned | Three matching frames. Visual check only. |

Each playback had one accepted Export and no Preview. Preview itself did not dispatch. Neither optional verification nor ordinary recording gives gesture playback semantic targeting.

### Manual handoff and file comparison

At `b934d68f` one WinForms demonstration was followed by an Export on the swapped WinForms layout and one on the stacked WPF layout. Each application accepted one Export after its own reset and zero Previews. Both files matched. WPF required its own local result reference but no new demonstration. The panel still displayed a previous success at the top after switching windows. A separate check at `855f4f51` confirmed that switching after success clears that message and disables dispatch. Closing the new target and refreshing cleared the selection. No command reached the second app in that check.

In the normal Studio panel, **Compare exports** checked seven synthetic reports against a CSV sample. Table data matched one equivalent TSV. It distinguished changes to leading zeros, a price, weekly values and column order, and rejected two malformed tables. Column comparison accepted the four reports with the same headers and valid row shapes. Neither mode left a file unresolved. Forget cleared the sample. This uses explicit comparison rules without a training step.

### Follow-up identities

The 42-case run used the same two fixtures, collector and assessor as the 160-case run. The later builds below are separate binaries. The journal hashes cover the app logs including the demonstration when present.

| Input or output | SHA-256 |
| --- | --- |
| 42-case Studio and ordinary comparison before | `ebd0bc48070d9a6f12c3ed5a59c8fe5157692c626b9d6d65eac9313af501ff77` |
| 42-case Windows capture | `fb9faff86437355ecc424854aa4386f9b8b49584a33caee1abaf68cdd1a8b60e` |
| 42-case session | `fd9f17bf1744da7d8cff7c7cfbb1cb2d98b54214228896de81083806de198a8d` |
| 42-case manifest | `0c8666585e74bbb5d7652c313e0c5138384a1f39692bbdf3488c40d64aeed948` |
| 42-case teaching journal | `b91ae653e1f69064e2d82e8a2406cd9b8fc0654c6d34fb82e9ad71775ee7e03f` |
| 42-case acquisition | `c3e640c415806b8cd8ca68e5308667c047f259bd41595bc37852e5c3f4b38fd2` |
| Rust inspector | `f9e7d2eca87f9d6cb52cccdd0e840ef1749072d9a759113f034e4ef9ba232eb7` |
| Capture lifetime receipt | `dd9e8555c11daa724ca2f31875f7d218c47840206278be30e079b87b43bdb6f3` |
| Ordinary comparison journal before | `1da75bb6588a8d104971456c99dd30e719a766645c6a7d3c4f1f5b2e4ccddfd3` |
| Ordinary comparison Studio after | `71542afd77aca602d7ffee06f18058eabae02d54d49091588017138d5d5fe1f0` |
| Ordinary comparison journal after | `925f32791a70edf521a8b38b83e088f5a8bbbc1170c470e0840be16b05d2a564` |
| Manual handoff Studio | `fefba2e5cdeee539de20dfa4a0623e609d360ccfcd95c59106cd147bfbe3051b` |
| Manual handoff WinForms | `228621b9c2ba37b981b5c5cb6189cb2e054d8f75885f5a597a1c5c37a57e880a` |
| Manual handoff WPF | `5210590b98a2e1181af4d15356b808658a87762d8e93431db19f358d4301011a` |
| Target change Studio | `138403d8aa6439f537116c106b3ea2d31285e9b81fba53da9594ab99ff12bd30` |
| Target change WinForms | `4ae3095980b358b56e45a85ad147a2509c570e3d35932196bf065291f1275fa4` |
| Target change WPF | `ae6abb6889ac917694cf935ca04f549599714d4383040dbb979e122d5d3ac5b7` |
