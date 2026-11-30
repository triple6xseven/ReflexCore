# ReflexCore — Local Intelligence Engine

ReflexCore is an open-source, local-first automation app for **Windows x64**. Run supported desktop tasks from Studio, approve or cancel work in the queue, and inspect the result. The Rust core runs locally. Built-in deterministic tasks work without an AI model.

**[Download Windows Setup][setup]** · **[Download Portable ZIP][portable]** · [Release notes][release] · [SHA-256 checksums][hashes]

## Try the Windows preview

1. Run **Windows Setup** to choose a folder, shortcuts, and startup options. For a portable copy, extract the entire ZIP to a writable folder.
2. Open **ReflexCore** from Start, or run `ReflexCore\ReflexCore.exe` inside the extracted folder.
3. Open **Agent** and select **Run Agent Demo**. Select its pending row, then choose **Approve Selected**.
4. Watch the task queue for the result. Use **Cancel Selected** for pending work or **Stop task** for active work.

Windows Preview 2 is an early alpha with a managed installation wizard. See [Getting Started](docs/WINDOWS-DOWNLOADS.md) for prerequisites, unsigned downloads, and troubleshooting.

## What you can do

### Published Windows preview

- **Native Agent and Studio.** Run the built-in UI Automation demo, supervise its queue, or try the Notepad file-creation task when Windows grants it foreground focus.
- **Companion and widgets.** Show an optional animated desktop character or a classic status widget. The package includes the companion renderer and bundled characters.
- **Optional local models.** Configure Ollama for the model-assisted demos and visual observation. The basic demo works without it.

- **File workflows.** Check required files and optional SHA-256 values, or preview and approve extension changes. Review the verified report from Studio.
- **Universal Skill Runtime.** Compose approved editor and file operations with independent readback. The WinForms fixture can run in the background. The Notepad adapter requires foreground ownership.
- **Local MCP.** Check a configured project folder and inspect verified outcomes. Worktree-specific recovery and the Codex plugin are available separately from development source.

### Experiments

- **Shared Control.** Opt in to a supervised foreground session with human-input priority and a stop control.

- **ReflexVision** can preview visual cues during supported local game sessions. It is an observation tool.
- **Offline Gaming Lab** runs scoped CS 1.6 drills and teammate sessions on an owned local server. Specialized policies and detector benchmarks apply to their test fixtures.
- **Local learning** evaluates bounded route and motion experiments. Automatic skill acquisition and generalized desktop automation remain roadmap items.

## Studio preview

![ReflexCore Studio — Overview](docs/screenshots/studio-current-overview.png)

![ReflexCore Studio — Skill Flow, with the Companion overlay](docs/screenshots/studio-ribbon-02-skill-flow.png)

![ReflexCore Studio — Appearance and theme gallery](docs/screenshots/studio-current-appearance.png)

![ReflexCore Studio — Agent, with the Companion overlay](docs/screenshots/studio-ribbon-03-agent.png)

![ReflexCore Studio — Queue & History, with the Companion overlay](docs/screenshots/studio-ribbon-04-queue-history.png)

![ReflexCore Studio — Models, with the Companion overlay](docs/screenshots/studio-ribbon-05-models.png)

![ReflexCore Studio — CS 1.6 & Control, with the Companion overlay](docs/screenshots/studio-ribbon-06-cs16-control.png)

![ReflexCore Studio — Diagnostics and performance history](docs/screenshots/studio-current-diagnostics.png)

![ReflexCore Studio — Citadel Lab, with the Companion overlay](docs/screenshots/studio-ribbon-07-citadel-lab.png)

![ReflexCore Studio — Companion & Widgets, with the Companion overlay](docs/screenshots/studio-ribbon-09-companion-widgets.png)

[Screenshot archive](docs/SCREENSHOTS.md)

*Studio captures from multiple development revisions. The published Windows preview can differ.*

## Explore the project

- **Use ReflexCore** — [Getting Started](docs/WINDOWS-DOWNLOADS.md), [Studio](docs/STUDIO.md), [Companion](docs/REFLEXCOMPANION.md), [MCP](docs/MCP.md)
- **Explore experiments** — [ReflexVision](docs/REFLEXVISION.md), [Local Teammate](docs/CS16-LOCAL-TEAM.md), [Local Learning](docs/LOCAL-SKILL-LEARNING.md)
- **Build or contribute** — [engineering entry point](docs/INTEGRATION.md), [roadmap](docs/ROADMAP.md), [contributor notes](AGENTS.md), [changelog](CHANGELOG.md)
- **Get help** — [Issues](https://github.com/triple6xseven/ReflexCore/issues), [security reporting](SECURITY.md), [GitHub Sponsors](https://github.com/sponsors/triple6xseven)

ReflexCore source is [MIT-licensed](LICENSE). Bundled assets have [separate attribution](docs/COMPANION-ASSET-LICENSE.md).

[setup]: https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-alpha.2-windows.2/ReflexCore-Setup-win-x64.exe
[portable]: https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-alpha.2-windows.2/ReflexCore-Portable-win-x64.zip
[release]: https://github.com/triple6xseven/ReflexCore/releases/tag/v0.7.1-alpha.2-windows.2
[hashes]: https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-alpha.2-windows.2/SHA256SUMS.txt
