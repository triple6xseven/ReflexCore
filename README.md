# ReflexCore

**[Download ReflexCore for Windows][setup]** · **[Download CS 1.6 Add-on][addon]**

[Portable ZIP][portable] · [Release notes][release] · [SHA-256 checksums][hashes]

**Windows Preview 4** · **Windows 11 x64** · **Early alpha** · `0.7.1-alpha.2-windows.4`

ReflexCore is a local-first Windows app for supervised desktop tasks. Use Studio to run a built-in demo, check files, or prepare a file change and review the result. The basic workflows run on your computer without a model.

## Set up Counter-Strike 1.6

1. Install ReflexCore for Windows.
2. Run CS 1.6 Add-on Setup, choose your Counter-Strike 1.6 folder, and click **Install add-on**.
3. Open Studio → **CS 1.6 & Control** → **Start local teammate**. Click **Join Studio server** to play.

You need a compatible installed copy of CS 1.6. The private match uses your own PC. The setup guide covers direct connection, compatibility checks and add-on repair. [CS 1.6 setup guide][cs16]

[Watch Reflex play Counter-Strike 1.6 on YouTube](https://youtu.be/zH8WdD5n7SI?si=1jx8FdLFH5RYOW5t). The demo shows the local teammate in a match, with a brief look at the desktop Companion and Studio near the end.

Choose **Setup** for the installation wizard and shortcuts. The Portable ZIP is a secondary option. GitHub's **Code → Download ZIP** and **Source code** links contain source files. The Windows downloads above include the runtime. The basic demo requires no Git, Rust, Cargo, Python, Codex, Ollama or game installation.

## Your first task

1. Download and run **ReflexCore-Setup-win-x64.exe**, then open **ReflexCore Studio**.
2. On **Overview**, select **Run Agent Demo** under **Quick tasks**.
3. Open **Queue & History** and select the demo to inspect its result. For a task awaiting approval, select the row and choose **Approve selected**.
4. Use **Cancel selected** for pending work or **Stop task** for active work.

See [Windows setup](docs/WINDOWS-DOWNLOADS.md) for portable use, system requirements, unsigned downloads, updates, and troubleshooting.

![ReflexCore Studio overview](docs/screenshots/studio-current-overview.png)

[More Studio screenshots](docs/SCREENSHOTS.md)

## Explore features

[Browse the capability catalogue](docs/FEATURES.md) for entry points, requirements, and differences between the downloadable preview and development source.

- **Available now** — Use [Studio](docs/STUDIO.md) for the Agent demo, file checks, extension changes, approved workflows, Queue & History, and Skill Flow. Configure the bundled character and widget in [Companion & Widgets](docs/REFLEXCOMPANION.md).
- **Requires additional setup** — Connect [Ollama](docs/MODEL-CONSOLE-062.md) for local-model features, or use the [CS 1.6 Add-on][addon] to prepare a practice server for your game.
- **Experimental** — [ReflexVision](docs/REFLEXVISION.md) previews observations from a selected window. Detector setup is separate. [Local learning](docs/LOCAL-SKILL-LEARNING.md) exposes scoped experiment and validation evidence. New adaptive policies remain under development.

## For developers — Intelligence Bridge & Tip-Top

Intelligence Bridge is an optional Codex development companion maintained within ReflexCore. Its scoped checkpoints and engineering evidence support interruption and context-compaction recovery. Type `tip-top` in an enrolled development worktree to continue one authorized pass and prepare a verified next prompt. See the [Tip-Top developer guide](docs/TIP-TOP.md) or get the separate [Intelligence Bridge developer package][developer]. Plugin and MCP setup are separate from the Windows app.

[Intelligence Bridge benchmarks](docs/INTELLIGENCE-BRIDGE-BENCHMARKS.md) · Functional qualification available. Controlled productivity measurements in progress.

[Changelog](CHANGELOG.md) · [Contributing](AGENTS.md) · [Issues](https://github.com/triple6xseven/ReflexCore/issues) · [Security](SECURITY.md)

ReflexCore source is [MIT-licensed](LICENSE). Bundled resources have [separate attribution](docs/COMPANION-ASSET-LICENSE.md).

[setup]: https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-alpha.2-windows.4/ReflexCore-Setup-win-x64.exe
[addon]: https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-alpha.2-windows.4/ReflexCore-CS16-Integration-Setup-win-x64.exe
[cs16]: docs/CS16-QUICK-START.md
[portable]: https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-alpha.2-windows.4/ReflexCore-Portable-win-x64.zip
[release]: https://github.com/triple6xseven/ReflexCore/releases/tag/v0.7.1-alpha.2-windows.4
[hashes]: https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-alpha.2-windows.4/SHA256SUMS.txt
[developer]: https://github.com/triple6xseven/ReflexCore/releases/download/reflexcore-plugin-v0.4.2/Reflex-Intelligence-Bridge-0.4.2.zip
