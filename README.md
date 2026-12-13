# ReflexCore

ReflexCore is a local-first Windows app for finding files, understanding storage and running supervised desktop tasks. File Intelligence gives Studio a reusable view of selected folders. The Rust runtime executes typed skills and records what it verified, with optional local models for supported workflows.

**[Download ReflexCore for Windows][setup]** · [Preview 4 Portable][portable] · [Preview 4 CS 1.6 Add-on][addon]

**Windows Preview 5** · **Windows 11 x64** · **Early alpha** · `0.7.1-alpha.2-windows.5`

[Release notes][release] · [SHA-256 checksums][hashes] · [Getting started](docs/WINDOWS-DOWNLOADS.md) · [FAQ](docs/FAQ.md) · [Wiki][wiki]

If your Studio title bar already shows `windows.6`, start with the [Preview 6 quick guide](docs/WINDOWS-DOWNLOADS.md#first-tasks-in-preview-6). It covers folder checks, Chrome pairing, Media Hunter, Shelf, Batch and Delta.

## Your first task

1. Run Windows Setup and open **ReflexCore Studio**. The portable ZIP includes the app runtime too. Choose the named Setup executable for a standard installation. GitHub's generated **Source code** archives contain build inputs.
2. Open **Overview → Quick tasks → Run Agent Demo**. This demo runs on your PC without a model, game, or developer tools.
3. Open **Queue & History** and select the task to inspect its outcome. Use **Approve selected** for a request awaiting review, **Cancel selected** for pending work, or **Stop task** for active work.

![ReflexCore Studio Overview showing the navigation and quick-task area](docs/screenshots/studio-current-overview.png)

*Studio development screenshot from the gallery added in `eeab92d`. Layout can vary by build.* [Screenshot gallery](docs/SCREENSHOTS.md)

## What you can do with the Windows preview

- **Check a folder** and inspect a report of what the workflow found. Preview an extension rename and review the proposed files before approval. [Studio guide](docs/STUDIO.md)
- **Create a text file in an owned Notepad window** and verify the saved content by reading it back. The workflow requires an interactive foreground editor. [Windows setup and workflow requirements](docs/WINDOWS-DOWNLOADS.md)
- **Search indexed folders** in File Intelligence in Windows Preview 5. Browse cached file metadata and review storage without a model. [File Intelligence guide](docs/FILE-INTELLIGENCE.md)
- **Try local models** with a separate Ollama installation, or configure the desktop Companion and widget from Studio. [Local model controls](docs/MODEL-CONSOLE-062.md) · [Companion](docs/REFLEXCOMPANION.md)
- **Prepare an owned Counter-Strike 1.6 practice server** with the separate add-on and a compatible copy of the game. [CS 1.6 quick start](docs/CS16-QUICK-START.md)

The [capability catalogue](docs/FEATURES.md) distinguishes published features, development source, experimental work and the scope of each verification. Preview 5 Setup was built from [`08a0ef4`][windows-source].

## File Intelligence

Choose a folder once, search its indexed metadata, and see which files and directories use space. Refresh on demand or enable live monitoring for that scope. Search and storage views work locally without a model, and indexing leaves source files read-only. Windows Preview 5 includes the File Intelligence workspace. [File Intelligence guide](docs/FILE-INTELLIGENCE.md)

On a one-million-entry generated Windows index, common-substring search returned its first page in **8.35 ms p95** through a warm native worker. A separate selective-filter test measured an exact count in **27.91 ms p95** with the optimized plan. Both exclude Studio input and rendering. Exact counts and no-match queries can take substantially longer for other workloads. [Benchmarks and controls](docs/BENCHMARKS.md#file-intelligence-persistent-search-transport) · [Selective exact counts](docs/BENCHMARKS.md#file-intelligence-selective-exact-counts)

Reproducible FIDX scan benchmarks also use 670 tracked ReflexCore files and a 9,032-file project-plus-dependencies tree on a Ryzen 5 4600H Windows laptop. Separate measurements cover scan time, CPU, peak process memory, and NTFS allocation with optional hard-link evidence. [Real-file benchmark and raw samples](docs/BENCHMARKS.md#file-intelligence-real-ntfs-link-witness-cost).

## How ReflexCore verifies work

Studio presents a task for review. The native runtime executes a supported skill through an owned adapter and checks the result before recording it in the queue. A file workflow can reopen the saved file and check its contents. A folder check can verify its report while still identifying missing files. Supported deterministic paths execute without model calls, which keeps simple operations independent of model availability.

The broader architecture follows **observation → World State → decision → typed skill → execution → independent verification → experience**. World State represents scoped observations with identity and freshness. A typed skill declares what it needs and how to verify its result. The experimental Cognitive Router explores where local model proposals help. Work on reusable skills and experience makes it possible to test compatible bindings across environments. [One-minute architecture and research overview](docs/TECHNICAL-OVERVIEW.md)

## Selected engineering evidence

- **Desktop execution.** On an owned four-action Windows Forms fixture at `f013ada`, median latency was 1,090.35 ms with disposable workers and 877.42 ms with a session worker, 30 measured runs per mode on one laptop. This CPU-only test used zero model calls. [Measured results](docs/BENCHMARKS.md#reference-laptop-results) · [Native session method and runner](docs/BENCHMARKS.md#native-uia-execution-sessions)
- **Development recovery.** Bridge 0.4.2 resumed a verified task in two fresh Codex sessions. After more than two weeks of use, one operator reports quicker responses, less repeated context and consistent task focus across Codex accounts on the same PC. [Field report and separate recovery measurements](docs/INTELLIGENCE-BRIDGE-BENCHMARKS.md#field-report)

See the [evidence overview](docs/EVIDENCE-OVERVIEW.md) for reproduction steps, negative results, and measurement boundaries.

## Automated QA for game and desktop developers

Automated quality assurance is ReflexCore's first commercialization priority. The planned tool would exercise authorized game builds and Windows apps from the outside, check rendered UI and level progression, and collect reproducible evidence for suspected regressions or softlocks. Initial pilots will focus on a few repeatable smoke tests with explicit pass criteria and independent verification. [Developer QA roadmap](docs/ROADMAP.md#developer-qa)

## Counter-Strike as an experimental environment

Counter-Strike is actively maintained as a test environment for ReflexCore's wider research into observation, bounded actions, outcome verification, and multi-agent coordination. The published add-on provisions official Valve server files for an owned practice lobby. You supply the compatible game. Use **Join Studio server** or the displayed connection command. LAN and Favorites discovery are still open issues. The teammate runs a deterministic controller. Multi-agent and self-play research have their own acceptance boundaries. [Add-on setup][cs16] · [Game integration and limitations](docs/CS16-LOCAL-TEAM.md)

[Watch an existing local teammate demonstration](https://youtu.be/zH8WdD5n7SI). The video also shows the Companion and Studio.

## Developer integration

The [MCP guide](docs/MCP.md) documents scoped requests and receipt lookup. [Intelligence Bridge 0.4.2][developer] is a separate developer package for Codex. [Download the Bridge ZIP][developer-zip]. Its Tip-Top workflow recovers an enrolled development task, evidence and a verified next prompt. [Tip-Top guide](docs/TIP-TOP.md)

## Project Genesis

Project Genesis is the planned research and development program for ReflexCore after the desktop agent can reliably operate and configure a PC. It connects training ReflexCore's own models, hardware-aware acceleration, deeper optimization for low-spec PCs, and a community hub for models, settings and plugins. Anthropomorphic robotics is a long-term research direction. [Project Genesis roadmap](docs/ROADMAP.md#project-genesis)

## Project maturity and contribution

The alpha is intended for supervised use with supported workflows. General unattended desktop operation, cross-game learned skill transfer, and production continual learning remain research goals. Follow measurable milestones and unresolved defects in the [roadmap](docs/ROADMAP.md) and [audit register](docs/audit/FINDINGS.json).

[Research and collaboration overview](docs/TECHNICAL-OVERVIEW.md) · [Contributing](AGENTS.md) · [Issues](https://github.com/triple6xseven/ReflexCore/issues) · [Security](SECURITY.md) · [Sponsor on GitHub][sponsor] · [Changelog](CHANGELOG.md)

ReflexCore source is [MIT-licensed](LICENSE). See separate [asset attribution](docs/COMPANION-ASSET-LICENSE.md) and [game dependency notices](docs/CS16-INTEGRATION-DEPENDENCIES.md) for third-party components.

[setup]: https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-alpha.2-windows.5/ReflexCore-Setup-win-x64.exe
[addon]: https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-alpha.2-windows.4/ReflexCore-CS16-Integration-Setup-win-x64.exe
[cs16]: docs/CS16-QUICK-START.md
[portable]: https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-alpha.2-windows.4/ReflexCore-Portable-win-x64.zip
[release]: https://github.com/triple6xseven/ReflexCore/releases/tag/v0.7.1-alpha.2-windows.5
[hashes]: https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-alpha.2-windows.5/SHA256SUMS.txt
[windows-source]: https://github.com/triple6xseven/ReflexCore/tree/08a0ef4688084552ce7f3afb05f01958d2e78d31
[developer]: https://github.com/triple6xseven/ReflexCore/releases/tag/reflexcore-plugin-v0.4.2
[developer-zip]: https://github.com/triple6xseven/ReflexCore/releases/download/reflexcore-plugin-v0.4.2/Reflex-Intelligence-Bridge-0.4.2.zip
[wiki]: https://github.com/triple6xseven/ReflexCore/wiki
[sponsor]: https://github.com/sponsors/triple6xseven
