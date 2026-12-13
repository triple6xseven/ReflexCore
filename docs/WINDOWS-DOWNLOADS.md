# Getting started on Windows

The [Windows x64 preview](https://github.com/triple6xseven/ReflexCore/releases/tag/v0.7.1-alpha.2-windows.5) runs on Windows 11 x64 with .NET Framework 4.8 or a compatible newer Framework. Use a writable folder and an interactive desktop. Windows 11 includes a compatible Framework. The basic Agent demo needs no GPU model, developer tools, Ollama, or game installation.

## Download and open

1. Download [Preview 5 Windows Setup](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-alpha.2-windows.5/ReflexCore-Setup-win-x64.exe). Verify the file against the [Preview 5 SHA-256 checksum](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-alpha.2-windows.5/SHA256SUMS.txt). The separate [Preview 4 Portable ZIP](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-alpha.2-windows.4/ReflexCore-Portable-win-x64.zip) has its own [Preview 4 checksums](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-alpha.2-windows.4/SHA256SUMS.txt). Choose the named binary asset for normal use. GitHub's generated source archives contain build inputs.
2. **Setup** opens the installation wizard. The default is %LOCALAPPDATA%\Programs\ReflexCore. Edit the path or choose **Browse**. Desktop and Start menu shortcuts are selected by default. **Start with Windows** is off. The completion page offers to open Studio. For **Portable**, extract the whole ZIP and open ReflexCore\ReflexCore.exe. If Framework 4.8 is missing, use the signed Prerequisites\net48.exe included with the ZIP.
3. Open **Overview → Quick tasks → Run Agent Demo**. Read the result in **Queue & History**. The built-in demo can run directly. For a task awaiting approval, select the row and choose **Approve selected**. To try a file result, use **Notepad · Create File** and keep the owned editor in the foreground. The task verifies the saved file by reopening it.
4. Use **Cancel Selected** for a pending task. Use **Stop task** or **Ctrl+Alt+P** to request a stop. Check the queue afterward for the recorded outcome.

Check a download from PowerShell in the folder containing it:

```powershell
Get-FileHash -Algorithm SHA256 .\ReflexCore-Portable-win-x64.zip
```

For Setup, use `ReflexCore-Setup-win-x64.exe` as the filename. Setup and the portable launcher are unsigned. SmartScreen can warn about reputation. A matching checksum identifies the published artifact. Keep Windows security protections enabled.

## First tasks in Preview 6

These steps apply to version `0.7.1-alpha.2-windows.6`. Check the Studio title bar first. Earlier packages expose a different set of controls.

| I want to… | Where to start | What to check |
|---|---|---|
| Find the biggest files in a small folder | **Agent → Try: Find largest files → Browse… → Check folder** | Every file tied for largest appears. The [direct checks](HANDOFF-FOLDER.md#check-one-folder-without-a-model) take 1–16 direct files. No index or model is needed. |
| Find today's largest log | **File Intelligence → Choose folder… → Start indexing**, then **Agent → Find largest log today → Search and verify** | Choose the current scope. With one verified winner, **Show in Explorer** selects that file. A tie or an old snapshot can prevent selection. |
| See what changed | **File Intelligence → What changed? → Save checkpoint**. Later use **Refresh scope → Compare changes**. | [Delta](FILE-INTELLIGENCE.md#what-changed) compares two observations of that folder. It saves metadata, so it cannot restore a file. |
| Collect an image I can use | [Connect Chrome](CHROME-LOCAL-PAGE.md#check-a-chrome-window-from-studio) once. Choose **Review Chrome image** in Studio, then **Scan page** in the extension. | Review the item in Studio and choose **Queue image…**. Open **Agent → Media Hunter queue** for progress. Auto collection stays off unless separately approved. |
| Convert a saved WebP | On a verified queue item choose **Add to Shelf → Add here**. In [Shelf](STUDIO.md#collect-files-on-reflex-shelf) choose **Add to Batch**, then a destination and **Preview conversion**. | Review the names and choose **Convert to PNG**. Only supported static inputs qualify. Existing files are left in place. |

Neither the browser extension nor the developer plugin activates during Setup. Ordinary search, queue controls, Shelf and Batch run without a model. [Image matching by subject](CHROME-LOCAL-PAGE.md#find-saved-images-by-subject) needs separate local assets.

## Desktop and optional components

- **Foreground tasks** need the owned target window to have focus. If it loses focus, leave the task stopped and restart it only after checking the result. **Background** is available for supported workflows in this preview. It avoids taking the keyboard or mouse for those workflows.
- **Companion.** The preview includes the Godot renderer and Original and ZXC characters. Use **Companion & Widgets** or the tray **Widget** menu to switch off the overlay or configure its behavior. Its bundled profile starts ZXC in Free Roam. See [Companion setup](REFLEXCOMPANION.md).
- **Local models.** Install [Ollama](https://ollama.com/download/windows) separately to try model-assisted tasks. Use Studio's **Models** page to inspect the local service and choose a supported model appropriate for the machine. See [local model controls](MODEL-CONSOLE-062.md).
- **Counter-Strike 1.6.** Use the [CS 1.6 Add-on Setup Guide](CS16-QUICK-START.md) to set up a local practice match with the installed game.

## Choose the dependencies you need

- Use the bundled Windows x64 runtime for the Agent demo, queue approvals, file checks and supported deterministic desktop workflows. Setup and the portable archive include the app runtime. Use an interactive desktop for foreground tasks.
- Add a compatible Windows x86 CS 1.6 client and the matching add-on for the practice match. Automatic SteamCMD setup needs network access and at least 1,350 MiB of free staging space. Reusing the pinned server folder needs at least 1,050 MiB. [CS 1.6 setup and repair](CS16-QUICK-START.md)
- Install Ollama separately for optional local model features. In **Models**, refresh the local inventory first. The pinned development experiments use installed Ollama GGUF entries. The small `qwen3-vl:2b-instruct` model has been exercised in developer workloads. Memory availability, context and image dimensions affect whether a model run can start. [Model controls](MODEL-CONSOLE-062.md) [Development measurements](BENCHMARKS.md)
- Development and operator-managed local builds carry their own `SOURCE-REVISION.txt`. Preview 5 is the Setup download. Preview 4 remains available for the historical portable package and CS 1.6 add-on.

## Troubleshooting and removal

If Studio fails on first launch, check that you extracted the full ZIP and can write to the application folder. Close any existing ReflexCore instance before starting an isolated copy. Check **Diagnostics** after launch. Queue data, results, and packaged companion settings are under the app's `data` folder. Back up any reports and settings you want to keep.

To remove a managed installation, exit Studio and the tray and open **Settings → Apps → Installed apps → ReflexCore → Uninstall**. Keeping personal data is selected by default. Setup removes its own program files, shortcuts, and startup entry. For a portable copy, exit Studio and the tray, then remove the extracted folder after saving any data you want to keep.

## Release qualification

### Windows Preview 5

Setup includes File Intelligence with explicit folder enrollment, scoped automatic updates and scan status. Its [source revision](https://github.com/triple6xseven/ReflexCore/tree/08a0ef4688084552ce7f3afb05f01958d2e78d31) passed [Windows CI](https://github.com/triple6xseven/ReflexCore/actions/runs/48711110131). Qualification verified the installer extraction, native search and isolated Studio controls on Windows. The installer remains unsigned. The native FIDX prototype remains an engineering experiment.

### Windows Preview 4

The Windows app, portable ZIP and CS 1.6 Add-on share [`bdfbc18`](https://github.com/triple6xseven/ReflexCore/tree/bdfbc188b185ca1ab50e5ea7aa9f20bf57ed3b53) as their source revision. See the [protected Windows CI run](https://github.com/triple6xseven/ReflexCore/actions/runs/47496484080). The [CS 1.6 dependency inventory](CS16-INTEGRATION-DEPENDENCIES.md) identifies the supported runtime and Valve acquisition. Windows Application Control blocked an earlier unsigned test package in Windows Sandbox. The local gameplay evidence covers the tested owned client and private server, with broader compatibility tracked in the audit register.

### Windows Preview 3

Windows Preview 3 was built from [10af12f](https://github.com/triple6xseven/ReflexCore/tree/10af12f54b92e3c16b8d03e474ff8bc2c2933f36) after its [Windows CI](https://github.com/triple6xseven/ReflexCore/actions/runs/46996354450) passed. The packages carry matching source and version stamps. Both extracted payloads opened Studio. The portable copy completed the native Agent demo with an independently verified goal receipt. A disposable managed upgrade from Preview 2 preserved the fixture data and opened Preview 3 Studio. The payload retains the deterministic teammate and the existing learning gate. Subsequent documentation changes do not change the stamped source revision.

### Windows Preview 2

Windows Preview 2 was built from [1412104](https://github.com/triple6xseven/ReflexCore/tree/14121041cfcb00734d149a76b61ee044aa5a83df). Both packages carry matching SOURCE-REVISION.txt and VERSION.txt files. [Windows CI](https://github.com/triple6xseven/ReflexCore/actions/runs/46181476169) passed at that revision.

The actual packages passed SHA-256 and inventory checks, Setup extraction, a custom-path installation and launch, shortcut and autostart registration, and uninstall with data retention. An upgrade preserved settings, local model data, and queue history. Cancelling during staging kept the previous installation. The review package also recovered after termination with an active publication journal. The default destination and its existing installation record were verified without replacing that installation.

The portable launcher opened Studio. Studio and tray checks, the native Agent demo, folder verification, supervised extension renaming, and background WinForms composition passed. Windows denied foreground Notepad activation on the release test desktop. The workflow stopped without publishing output. The bundled ZXC Companion renderer loaded its model and stopped cleanly.

## Managed upgrades and recovery

Close Studio and exit the tray before upgrading. Select the same managed installation folder. Setup retains that installation's data directory. After a cancelled or interrupted installation, run Setup again for the same folder so it can recover the preceding installation. Legacy windows.1 installs and portable copies use a different layout. Use a separate directory for a new managed installation and retain the old data for migration.

## Earlier package and deferred visual issue

The previous `v0.7.1-alpha.2-windows.1` release page identifies source commit [c972406](https://github.com/triple6xseven/ReflexCore/tree/c972406). Its SHA-256-verified portable archive does not include a source stamp. The current builder writes one.

A candidate built from [c4555f1](https://github.com/triple6xseven/ReflexCore/tree/c4555f1) passed checksum, clean ZIP extraction, Setup extraction, interactive Start shortcut launch, and fixture cleanup. Both extracted distributions passed Studio smoke checks. The Setup payload passed the real queue, background WinForms composition, foreground Notepad, and independent file readback tests. The candidate includes the signed Microsoft offline prerequisite, the official Godot 4.7.2 binary and notices, and the same approved avatar files as the published preview. The initial data inventory contained only the four avatars and their bundled settings.

**Known companion visual limitation.** The bundled Original companion passed `check_rig.gd`. The default ZXC variant failed its happy-pose hand-depth assertion. The fixture requires world Z displacement above 0.06. ZXC produced approximately -0.172 and -0.161. On the rig's calibrated forward axis those samples project to +0.172 and +0.161. Original passes the world Z assertion with the opposite projection. The published windows.1 package also fails the ZXC assertion. Seated leg alignment and the measured drag-hand checks met their bounds. The happy-pose assertion is deferred for the alpha. Renderer startup and shutdown remain part of package qualification. The signed prerequisite was inspected on Windows 11 with Framework already installed. Its installation branch on an older system was not exercised.

To reproduce the failing check from the extracted candidate's `ReflexCore` directory:

```powershell
.\runtime\Godot.exe --headless --path .\companion3d --script res://check_rig.gd -- "$((Get-Location).Path)\data\companion3d\avatar-zxc-stockings.vrm"
```

## Canonical local delivery

### Single active installation on Windows

Use protected main as the source for local delivery. Validate the implementation and commit, push and open a protected PR. Verify CI for the exact head, merge, and verify the resulting main CI. Back up the current qualified installation, deploy the qualified runtime or user-facing change to the managed installation and verify it promptly. Documentation-only changes require no local build or reinstallation of unchanged components.

Preserve settings, model storage, Companion customization, game settings, learning data, Bridge checkpoints and window layouts. Keep a verified rollback to the previous qualified installation in a private managed backup directory. Restore and verify that installation if activation or installed verification fails. Keep isolated builds and qualification paths out of desktop shortcuts, startup entries and MCP registrations. A second user-facing installation requires an explicit operator request.

On an operator installation with both `ReflexCore.lnk` and `ReflexCore.bat`, resolve each through the canonical launcher and independently verify the live Studio and native runtime identities. Check the tray owner, live MCP connection and installed game module provenance. Detect obsolete startup entries and retire them after successful migration.

## Building public packages

Build public installers, portable archives and release assets or create a GitHub Release only when the operator explicitly requests it. Public downloads can remain on a preceding qualified release after local delivery. Retain the historical assets and links until an authorized publication supplies verified replacements.

Current packaging requires a clean tracked tree and records the source commit in `ReflexCore/SOURCE-REVISION.txt` inside the ZIP and setup payload.

**Preview 6 build procedure.** After Windows runtime passes for the exact commit on protected main, a maintainer can run [Prepare Windows Setup](../.github/workflows/windows-preview.yml) with that commit. It uses a fresh GitHub-hosted Windows runner and the [pinned Preview 5 package](../packaging/Prepare-WindowsPreview.ps1) for the existing redistributables. It builds the Rust and Studio binaries from source, includes the unpacked Chrome extension and local developer plugin sources and produces Setup plus a checksum. The job cannot publish a release.

The [upgrade check](../tasks/Test-SetupUpgrade.ps1) invokes the embedded transactions on generated folders with shortcuts and autostart off. It checks a new install, an Agent folder inspection, cancellation, rollback, upgrade from Preview 5, missing-file repair by reinstall, retained data and complete removal. The wizard, Chrome permission prompt and a normal Windows 11 desktop require separate checks.

For a local build with approved inputs, run [Build-WindowsRelease.ps1](../packaging/Build-WindowsRelease.ps1) in Windows PowerShell 5.1 on Windows x64 with the Rust MSVC and .NET build tools. Pass `-Version 0.7.1-alpha.2-windows.6 -SetupOnly` along with `-Godot`, `-AvatarDirectory`, `-Net48` and an empty `-OutputDirectory`. The optional `-GodotNoticeDirectory` accepts the two pinned Godot 4.7.2 notice files if building offline. Only the exact checked Setup hash identifies a release.

To reproduce the Preview 4 application packages, check out [the published source revision](https://github.com/triple6xseven/ReflexCore/tree/bdfbc188b185ca1ab50e5ea7aa9f20bf57ed3b53) and run `packaging/Build-WindowsRelease.ps1` with Windows PowerShell 5.1 and the project's normal Rust and .NET build prerequisites. Pass `-Version 0.7.1-alpha.2-windows.4`. Supply the official Godot 4.7.2 executable, the approved distribution copies of the Original and ZXC VRM pairs, a signed .NET 4.8 offline installer and an empty output directory. See [avatar attribution](COMPANION-ASSET-LICENSE.md).

The [CS 1.6 Add-on](CS16-QUICK-START.md) uses the matching Windows package and a Valve-supplied practice server source. Its build inputs are listed in the [dependency inventory](CS16-INTEGRATION-DEPENDENCIES.md).

[Godot licensing](https://docs.godotengine.org/en/4.7/about/complying_with_licenses.html) · [Microsoft Framework installation guidance](https://learn.microsoft.com/en-us/dotnet/framework/install/on-windows-10)
