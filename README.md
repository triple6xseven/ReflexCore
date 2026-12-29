# ReflexCore

**[Download ReflexCore for Windows][setup]** · [Add-ons](#add-ons) · [Quick start](#your-first-task) · [Release notes][release] · [SHA-256][hashes]

**Windows 11 x64 · 0.7.1 Beta 1 · Build 35**  |  Unsigned prerelease  |  [Verify the installer](docs/WINDOWS-DOWNLOADS.md#download-and-open)

Find files, automatically collect images from Chrome and run supervised desktop tasks on your PC. Studio shows what will happen and checks the result.

For basic local workflows, download only the Windows Setup. It includes Studio, the native runtime, the Companion renderer and the optional Chrome/Bridge files. [See exactly what is included and which features need separate software](docs/WINDOWS-DOWNLOADS.md#what-ships-and-what-you-need).

[Verify Build 35](docs/WINDOWS-DOWNLOADS.md#build-35) · [See a wrong export caught on disk](docs/BENCHMARKS.md#checking-a-desktop-export) · [What's new in Build 35](CHANGELOG.md#071-beta-1-build-35)

## Add-ons

| I want to… | Download | Get started |
|---|---|---|
| Auto-collect images with **Media Hunter** | [Included in Windows Setup][setup] | [Connect Chrome](docs/CHROME-LOCAL-PAGE.md#check-a-chrome-window-from-studio) · [Start auto collection](docs/CHROME-LOCAL-PAGE.md#start-auto-collection) |
| Resume work in **Codex** | [Connect from Studio](docs/CODEX-INTEGRATION.md#connect-from-studio) · [Manual skills ZIP][developer-zip] | [Set up Tip-Top](docs/TIP-TOP.md) |
| Try the **CS 1.6** sandbox | [Build 35 add-on EXE][addon] | [Start a private server][cs16] |
| Inspect a **Game X** field | [Included in Windows Setup][setup] | [Try the sample, then watch a window](docs/PROJECT-ORACLE.md#strategy-games) |

**Media Hunter is an automatic image collector for Chrome.** Set your filters, approve a folder and choose **Watch this page**. As you scroll, it finds matching images, queues downloads and verifies the files without asking about each one. Try the **4K UHD wallpaper** preset or set your own dimensions, shape and file size. [Set up the included extension](docs/CHROME-LOCAL-PAGE.md#check-a-chrome-window-from-studio).

## Your first task

1. Run **ReflexCore-Setup-win-x64.exe** and open **ReflexCore Studio**. To update a managed installation, close Studio, the tray, widgets and running jobs first. Choose the same installation folder.
2. Go to **Agent → Try: Find largest files**. Choose **Browse…** and select a local folder with 1–16 files directly inside it.
3. Choose **Check folder**. Studio lists every file tied for largest, with its size. This read-only check runs without an index, a model or Chrome. [See the supported requests and limits](docs/HANDOFF-FOLDER.md#check-one-folder-without-a-model).

![ReflexCore Studio Overview showing the navigation and quick-task area](docs/screenshots/studio-current-overview.png)

*Studio development screenshot from the gallery added in `eeab92d`. Layout can vary by build.* [Screenshot gallery](docs/SCREENSHOTS.md)

## What you can do in Build 35

- **Inspect a folder** for empty files or exact duplicates. For an example that runs through the queue, try **Overview → Quick tasks → Run Agent Demo**, then look in **Queue & History**. [Studio guide](docs/STUDIO.md)
- **[Media Hunter](docs/CHROME-LOCAL-PAGE.md#start-auto-collection)** watches one visible Chrome page for PNG, JPEG and static WebP images. Edit live filters, skip identical copies, set queue priorities and track progress in the widget. Each approval covers up to 16 distinct same-origin links for 30 minutes.
- **Group files on [Shelf](docs/STUDIO.md#collect-files-on-reflex-shelf)** without moving the originals. Preview a set of names, then [convert eligible WebP images to PNG](docs/STUDIO.md#convert-webp-images) in Batch.
- **Create a text file in an owned Notepad window** and verify the saved content by reading it back. The workflow requires an interactive foreground editor. [Windows setup and workflow requirements](docs/WINDOWS-DOWNLOADS.md)
- **Search an indexed folder**, check today's largest log, or save a [Delta checkpoint](docs/FILE-INTELLIGENCE.md#what-changed) to compare file metadata after your next refresh.
- **Try local models** with a separate Ollama installation, or configure the desktop Companion and widget from Studio. [Local model controls](docs/MODEL-CONSOLE-062.md) · [Companion](docs/REFLEXCOMPANION.md)
- **Prepare an owned Counter-Strike 1.6 practice server** with the separate add-on and a compatible copy of the game. [CS 1.6 quick start](docs/CS16-QUICK-START.md)

[Beta 1 · Build 35][release] packages [`434148d`][windows-source]. The [capability catalogue](docs/FEATURES.md) lists what ships and how it was checked. The [older portable ZIP][portable] is Preview 4.

### New in Build 35

[ReflexReplay](docs/REFLEXREPLAY.md) records mouse gestures in one window, previews the path and plays it on a shortcut. With **Play + check**, you can [catch an incomplete export](docs/BENCHMARKS.md#checking-a-desktop-export) even when the app says it saved every row. [Windows check timings](docs/BENCHMARKS.md#windows-process-and-server-checks) cover two changes to the game adapters.

### Explore Studio

- **[Project Oracle](docs/PROJECT-ORACLE.md#observe-a-window)** watches a window you select. Follow changing numbers with **Small counters** and inspect repeated readings in **World State**. Basic observation works without a model.
- **[Shelf and Batch](docs/STUDIO.md#convert-webp-images)** let you preview a WebP conversion in Agent before saving a PNG. **Connect Chrome** is now on Overview.
- **[Strategy Games](docs/PROJECT-ORACLE.md#strategy-games)** can read a field from a sample, screenshot or selected window. Pin the map with **Pop out** to see card slots, proposed entries, options compared and time per scan. Game X control requires a separately enrolled private simulator.
- **[Connect Codex](docs/CODEX-INTEGRATION.md#connect-from-studio)** installs the local skills and registers the matching MCP server. Choose **Set up a development workspace** to get the release source and a native observer.
- **[CS 1.6 & Control][cs16]** links to the matching add-on even if the practice folder was emptied. The server reports when Sandboxie needs your attention.

## File Intelligence

Choose **File Intelligence → Choose folder… → Start indexing** to search names and review storage. Indexing reads metadata and leaves the source files untouched. Refresh on demand or enable automatic updates for that scope while Studio is open. **Content** searches keywords in a limited sample of text and Markdown files on request. [Search limits and coverage](docs/FILE-INTELLIGENCE.md#search-an-indexed-folder)

On a one-million-entry generated Windows index, common-substring search returned its first page in **8.35 ms p95** through a warm native worker. A separate selective-filter test measured an exact count in **27.91 ms p95** with the optimized plan. Both exclude Studio input and rendering. Exact counts and no-match queries can take substantially longer for other workloads. [Benchmarks and controls](docs/BENCHMARKS.md#file-intelligence-persistent-search-transport) · [Selective exact counts](docs/BENCHMARKS.md#file-intelligence-selective-exact-counts)

Reproducible FIDX scan benchmarks also use 670 tracked ReflexCore files and a 9,032-file project-plus-dependencies tree on a Ryzen 5 4600H Windows laptop. Separate measurements cover scan time, CPU, peak process memory, and NTFS allocation with optional hard-link evidence. [Real-file benchmark and raw samples](docs/BENCHMARKS.md#file-intelligence-real-ntfs-link-witness-cost).

## How ReflexCore verifies work

Studio presents a task for review. The native runtime executes a supported skill through an owned adapter and checks the result before recording it in the queue. A file workflow can reopen the saved file and check its contents. A folder check can verify its report while still identifying missing files. Supported deterministic paths execute without model calls, which keeps simple operations independent of model availability.

The broader architecture follows **observation → World State → decision → typed skill → execution → independent verification → experience**. World State represents scoped observations with identity and freshness. A typed skill declares what it needs and how to verify its result. The experimental Cognitive Router explores where local model proposals help. Work on reusable skills and experience makes it possible to test compatible bindings across environments. [One-minute architecture and research overview](docs/TECHNICAL-OVERVIEW.md)

## Selected engineering evidence

| What to check | Result and scope |
|---|---|
| [Install or update Build 35](docs/WINDOWS-DOWNLOADS.md#build-35) | The [Windows Setup job](https://github.com/triple6xseven/ReflexCore/actions/runs/52458342969/job/162280931974) passed fresh install, upgrade, repair, rollback and removal on the [release revision][windows-source]. |
| [Catch an incomplete export](docs/BENCHMARKS.md#checking-a-desktop-export) | In a Windows test app, the screen said “Saved 3/3” while the file held two rows. ReflexReplay matched the screen and rejected the file. With three rows on disk but “Saved 2/3” on screen, the two checks returned the opposite results. |
| [Measure native session overhead](docs/BENCHMARKS.md#reference-laptop-results) | On an owned four-action Windows Forms fixture, median latency moved from 1,090.35 ms to 877.42 ms, with 30 measured runs per mode and zero model calls. This is a fixture measurement on one laptop. |
| [Recover a development task](docs/INTELLIGENCE-BRIDGE-BENCHMARKS.md#field-report) | Bridge 0.4.2 recovered one task in two fresh sessions. One operator also reported less repeated context after more than two weeks of use; that is a field report, not a measured token saving. |

See the [evidence overview](docs/EVIDENCE-OVERVIEW.md) for reproduction steps, negative results, and measurement boundaries.

## Automated QA for game and desktop developers

Build 35 can replay a recorded interaction in one Windows window and check the visible result and an exported file separately. [Make your first recording](docs/REFLEXREPLAY.md#make-your-first-recording) or inspect the [three recorded export cases](docs/BENCHMARKS.md#checking-a-desktop-export). The next step is to test repeatable smoke scenarios with developers on their own apps and game builds; those pilots are planned, not customer deployments. [Developer QA roadmap](docs/ROADMAP.md#developer-qa)

[Project Oracle](docs/PROJECT-ORACLE.md) observes one authorized window. It tracks changes in **World State**, reads [small counters](docs/BENCHMARKS.md#small-counters) and can ask a local model to [match a field to a goal](docs/PROJECT-ORACLE.md#find-a-field). The viewer is read-only.

## Strategy research on a laptop

**[Try the field lab](docs/PROJECT-ORACLE.md#try-the-field-reader)**. Open the sample, then switch from **Wide line** to **Focused push**. On this generated field the [Build 34 reader](docs/BENCHMARKS.md#build-34-installer-measurement) ranked **183 openings in 22.02 ms** and **99 in 22.06 ms** respectively. Times are medians of 30 warm reads per mode. Each opening is a placement option.

![Wide line compares 183 openings and selects seven positions. Focused push compares 99 and selects three positions plus an alternate.](docs/diagrams/field-lab-openings.svg)

[Explore the recorded decisions offline](docs/diagrams/field-lab.html). Choose **Download raw file** on GitHub and open the HTML file locally. Click a starting point or step through the 282 ranked options across both modes. The page uses a generated field and requires no installation.

In a private **Game X** practice study, ReflexCore compared **721 to 1,175 ways to group entry points in under 120 ms per scan** across three selected runs. In one run, Rust compared **981 entry combinations in 16.724 ms** and selected a group. Studio observed **26 deployment changes** and read a **100% three-star final**. The complete attempt took 207.594 seconds.

[See the decision and the three measurements](docs/PROJECT-ORACLE.md#from-one-scan-to-a-verified-result) · [Inspect failures and timing boundaries](docs/BENCHMARKS.md#private-solo-study)

The practice study counted groups of positions on two exercises. The public field lab counts ordered pairs and isolated positions on a single scan. Neither number measures the probability of winning. [What requires a private profile?](docs/PROJECT-ORACLE.md#what-is-a-controller-profile)

## Counter-Strike as an experimental environment

The CS 1.6 sandbox lets us test observation, decisions and verification in a private match. Local startup and direct join work on the operator's installed setup. Choose **Start local teammate → Join Studio server**. You can [connect directly][cs16] even when the game browser omits the match. The teammate uses a deterministic controller. [Compatibility and optional features](docs/CS16-LOCAL-TEAM.md)

[Watch an existing local teammate demonstration](https://youtu.be/zH8WdD5n7SI). The video also shows the Companion and Studio.

## Developer integration

[Share buttons with Codex](docs/MCP.md#control-one-window). Choose a Windows app and the buttons Codex may press, or run one Studio test with the private lab adapter. The local client can wait for an outcome without sending screen frames.

Studio includes [Intelligence Bridge 0.7.0][developer]. Use **MCP settings → Connect Codex…** to enable it. The [separate ZIP][developer-zip] contains the same skills for manual installation. [Tip-Top](docs/TIP-TOP.md) restores a task from verified local evidence. The [MCP guide](docs/MCP.md) explains what Codex can request and how to check the outcome.

## Project Genesis

Project Genesis is the planned research and development program for ReflexCore after the desktop agent can reliably operate and configure a PC. It connects training ReflexCore's own models, hardware-aware acceleration, deeper optimization for low-spec PCs, and a community hub for models, settings and plugins. Anthropomorphic robotics is a long-term research direction. [Project Genesis roadmap](docs/ROADMAP.md#project-genesis)

## Project maturity and contribution

Beta 1 is intended for supervised use with supported workflows. General unattended desktop operation, cross-game learned skill transfer, and production continual learning remain research goals. [Roadmap](docs/ROADMAP.md) · [Current engineering priorities](docs/audit/TECHNICAL-AUDIT.md#current-triage) · [FAQ](docs/FAQ.md) · [Wiki][wiki]

[Research and collaboration overview](docs/TECHNICAL-OVERVIEW.md) · [Contributing](AGENTS.md) · [Issues](https://github.com/triple6xseven/ReflexCore/issues) · [Security](SECURITY.md) · [Sponsor on GitHub][sponsor] · [Changelog](CHANGELOG.md)

ReflexCore source is [MIT-licensed](LICENSE). See separate [asset attribution](docs/COMPANION-ASSET-LICENSE.md) and [game dependency notices](docs/CS16-INTEGRATION-DEPENDENCIES.md) for third-party components.

[setup]: https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-beta.1-windows.35/ReflexCore-Setup-win-x64.exe
[addon]: https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-beta.1-windows.35/ReflexCore-CS16-Integration-Setup-win-x64.exe
[cs16]: docs/CS16-QUICK-START.md
[portable]: https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-alpha.2-windows.4/ReflexCore-Portable-win-x64.zip
[release]: https://github.com/triple6xseven/ReflexCore/releases/tag/v0.7.1-beta.1-windows.35
[hashes]: https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-beta.1-windows.35/SHA256SUMS.txt
[windows-source]: https://github.com/triple6xseven/ReflexCore/tree/434148d0a2570ddee9ce2c4dcf37060c89a9291d
[developer]: docs/CODEX-INTEGRATION.md
[developer-zip]: https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-beta.1-windows.35/Reflex-Intelligence-Bridge-0.7.0.zip
[wiki]: https://github.com/triple6xseven/ReflexCore/wiki
[sponsor]: https://github.com/sponsors/triple6xseven
