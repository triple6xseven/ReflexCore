# Getting started on Windows

**[Download ReflexCore for Windows](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-beta.1-windows.35/ReflexCore-Setup-win-x64.exe)** · [SHA-256](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-beta.1-windows.35/SHA256SUMS.txt) · [Add-ons](#add-ons) · [Installation](#download-and-open)

Windows 11 x64 · Beta 1 · Build 35 · Unsigned prerelease. Compare the checksum before running Setup. Basic tasks work offline without Chrome or a model.

## What ships and what you need

For a normal Windows 11 x64 installation, the single Setup EXE is enough to open Studio, run supported local file tasks, use ReflexReplay, inspect the bundled Strategy Games sample and open the built-in Companion. You do not need a developer toolchain, game, model or Codex account for those tasks. Setup includes the native binaries, .NET Framework 4.8 redistributable, Godot renderer, four approved VRM files, Chrome extension, MCP launcher and Bridge 0.7.0 skills. The Framework is already present on supported Windows 11 systems.

| Optional workflow | Separately needed | What is already included |
|---|---|---|
| Media Hunter | Google Chrome and explicit extension/host pairing | Unpacked extension and native worker; no manual ZIP |
| Codex/MCP | A configured Codex installation and its normal account/service access; Git and internet access to fetch the source for the optional development checkout | MCP tools and 12 Bridge skills; the separate ZIP is for manual skill installation, not an additional requirement |
| Local model tasks | Ollama plus a compatible model, sufficient available memory | Studio model controls; no model weights or Ollama installer |
| Companion | No separate Godot or VRoid installation for the bundled models | Renderer and four approved avatars; source/custom-avatar registration is separate |
| CS 1.6 practice | Matching Build 35 add-on, a compatible user-owned client, internet for initial server/dependency retrieval or a compatible pinned HLDS folder | Reflex-specific lobby, movement module, routes and installation scripts in the add-on; no Valve client, engine or map binaries in the distributable |
| Game X | No game/model for the sample; an authorized visible window for observation; separate matching signed profile for private simulation input | Public read-only field reader and sample; no private profiles or third-party game clients |

Use the exact links on this page or the Build 35 prerelease page. GitHub's generic **Latest release** link may omit prereleases. The [Preview 4 portable ZIP](#download-and-open) is historical, not a portable Build 35.

## Add-ons

| Add-on | Download | First step |
|---|---|---|
| Media Hunter for Chrome · automatic image collection | [Included in Beta 1 Setup](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-beta.1-windows.35/ReflexCore-Setup-win-x64.exe) | [Connect Chrome](CHROME-LOCAL-PAGE.md#check-a-chrome-window-from-studio) · [Set filters and start a watch](CHROME-LOCAL-PAGE.md#start-auto-collection). Already have Beta 1 or Preview 6? Skip the download. |
| Intelligence Bridge for Codex | [Manual skills ZIP 0.7.0](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-beta.1-windows.35/Reflex-Intelligence-Bridge-0.7.0.zip) · [Checksums](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-beta.1-windows.35/SHA256SUMS.txt) | [Connect from Studio](CODEX-INTEGRATION.md#connect-from-studio) for the plugin, MCP server and optional source checkout. Skip the ZIP when using Studio. |
| CS 1.6 practice | [Windows add-on](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-beta.1-windows.35/ReflexCore-CS16-Integration-Setup-win-x64.exe) · [Checksums](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-beta.1-windows.35/SHA256SUMS.txt) | [Follow the Build 35 guide](CS16-QUICK-START.md). Requires the game. |

## Check a newer build

Check `VERSION.txt` for `0.7.1-beta.1-windows.35` and `SOURCE-REVISION.txt` for [434148d](https://github.com/triple6xseven/ReflexCore/tree/434148d0a2570ddee9ce2c4dcf37060c89a9291d). Build 35 includes these entry points.

| Goal | Start in Studio | What you need |
|---|---|---|
| Check an export after playback | **Overview → ReflexReplay** | Record a preset and use [Remember view and Check file](REFLEXREPLAY.md#check-a-result-after-playback). Start with a disposable example. |
| Inspect a Game X field | **Strategy Games → Try sample** or **Watch window…** | The sample runs locally. Window observation needs a visible 16:9 window you own. Sending input requires a [matching private profile](PROJECT-ORACLE.md#what-is-a-controller-profile). [Measurements](BENCHMARKS.md#field-lab-on-windows) |
| Restore a CS 1.6 practice server | **CS 1.6 & Control → Integration & Setup → Download matching add-on** | Your own game and an add-on for this exact Studio build. [Setup](CS16-QUICK-START.md) |
| Continue development on a new PC | **MCP settings → Connect Codex… → Set up a development workspace** | Codex, Git and an internet connection to fetch the source at the installed revision. [Codex setup](CODEX-INTEGRATION.md) |

## Download and open

Use a writable folder and an interactive desktop. Studio requires .NET Framework 4.8 or a newer compatible Framework, included with Windows 11.

1. Download [Windows Beta 1 Setup](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-beta.1-windows.35/ReflexCore-Setup-win-x64.exe) and [SHA256SUMS.txt](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-beta.1-windows.35/SHA256SUMS.txt) from the [release page](https://github.com/triple6xseven/ReflexCore/releases/tag/v0.7.1-beta.1-windows.35). Compare the hash of the EXE with that file. GitHub's automatic source archives contain build inputs.
2. Run **ReflexCore-Setup-win-x64.exe**. For a first installation, accept `%LOCALAPPDATA%\Programs\ReflexCore` or choose a writable location with **Browse**. To update a managed installation, close Studio, the tray, widgets and any jobs, then select its existing directory. Desktop and Start menu shortcuts are selected by default. **Start with Windows** is off.
3. Open Studio. Check the title bar for **0.7.1 Beta 1**. The installation folder contains `VERSION.txt` with package version `0.7.1-beta.1-windows.35`. Try a [folder check](#first-tasks-in-beta-1) or choose **Overview → Quick tasks → Run Agent Demo**. For the demo, read the outcome in **Queue & History**.
4. Use **Cancel Selected** for a pending task. Use **Stop task** or **Ctrl+Alt+P** to request a stop. Check the queue afterward for the recorded outcome.

To verify the download, open PowerShell in its folder and compare the output with the published SHA-256.

```powershell
Get-FileHash -Algorithm SHA256 .\ReflexCore-Setup-win-x64.exe
```

**Build 35 Setup SHA-256** `40b56b62bb6604983e03765053f0c1810262fd6957540edc5cdccd21507bf433`

If the digest differs, stop and download a fresh copy from the release page. This is an unsigned prerelease. Windows may show a reputation warning. Keep Windows security protections enabled.

The [Preview 4 portable ZIP](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-alpha.2-windows.4/ReflexCore-Portable-win-x64.zip) has [its own checksums](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-alpha.2-windows.4/SHA256SUMS.txt) and older controls. For portable use, extract that full archive and open `ReflexCore\ReflexCore.exe`.

## First tasks in Beta 1

These instructions apply to the Windows Beta 1 installer. You can use the first three workflows offline without a model.

| I want to… | Where to start | What to check |
|---|---|---|
| Find the biggest files in a small folder | **Agent → Try: Find largest files → Browse… → Check folder** | Every file tied for largest appears with its byte count. The [direct checks](HANDOFF-FOLDER.md#check-one-folder-without-a-model) take 1–16 direct files. No index or model is needed. |
| Find today's largest log | **File Intelligence → Choose folder… → Start indexing**, then **Agent → Find largest log today → Search and verify** | Choose the current scope. With one verified winner, **Show in Explorer** selects that file. A tie or an old snapshot can prevent selection. |
| See what changed | **File Intelligence → What changed? → Save checkpoint**. Later use **Refresh scope → Compare changes**. | [Delta](FILE-INTELLIGENCE.md#what-changed) compares two observations of that folder. It saves metadata, so it cannot restore a file. |
| Collect images while I browse | [Connect Chrome](CHROME-LOCAL-PAGE.md#check-a-chrome-window-from-studio), review a sample, then choose [**Set up auto collection…**](CHROME-LOCAL-PAGE.md#start-auto-collection). Approve your filters and folder. | Click **Watch this page** in the extension. Keep the page visible. Media Hunter discovers, queues and verifies matches automatically. Use **Show widget** for progress. |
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
- Development builds carry their own `SOURCE-REVISION.txt`. The current Setup and CS 1.6 add-on share the exact Build 35 revision. Preview 4 remains available for its historical portable package.

## Troubleshooting and removal

If Studio fails on first launch, check that the application directory is writable. Close any running instance. For a managed installation, retry the same verified installer in the same folder to replace a missing program file. For a portable copy, check that you extracted the full ZIP. Check **Diagnostics** after launch. Back up reports and settings you want to keep. Queue data, results and packaged Companion settings use the app's `data` folder. Separate local model and browser settings have their own storage.

To remove a managed installation, exit Studio and the tray and open **Settings → Apps → Installed apps → ReflexCore → Uninstall**. Keeping personal data is selected by default. Setup removes its own program files, shortcuts, and startup entry. For a portable copy, exit Studio and the tray, then remove the extracted folder after saving any data you want to keep.

## Release qualification

See the [external input checks and attribution notes](COMPANION-ASSET-LICENSE.md#windows-package-inputs) for source builds.

### Windows Beta 1

#### Build 35

[Build 35](https://github.com/triple6xseven/ReflexCore/releases/tag/v0.7.1-beta.1-windows.35) packages [434148d](https://github.com/triple6xseven/ReflexCore/tree/434148d0a2570ddee9ce2c4dcf37060c89a9291d). [Windows runtime checks](https://github.com/triple6xseven/ReflexCore/actions/runs/52454906364) and [Setup checks](https://github.com/triple6xseven/ReflexCore/actions/runs/52458342969) passed for this revision. Setup checks covered a fresh installation, upgrade from Build 1, rollback, repair and removal.

The unsigned installer is **287,828,992 bytes**. A separate inspection matched 1,143 entries to Git and 237 to pinned inputs or dependency notices. Another 13 entries contain binaries, configuration and package metadata. All five public downloads matched the reviewed SHA-256 digests. Independent read-only inspection also matched the add-on's embedded `payload.json` to the published inventory, its eight managed assets to their listed hashes, and all 12 bundled Bridge skill files to the manual ZIP. On 29 December 2026 the four pinned AMX Mod X, Metamod-P and YaPB archives downloaded from their official URLs and matched the inventory; the SteamCMD bootstrap was reachable without launching it. This does not establish a fresh Valve server acquisition, or a live match on Build 35.

#### Build 34

[Build 34](https://github.com/triple6xseven/ReflexCore/releases/tag/v0.7.1-beta.1-windows.34) packages [1e3bdd3](https://github.com/triple6xseven/ReflexCore/tree/1e3bdd3836ebaabcb057ea71d6efedc1a03aba7f) as **0.7.1-beta.1-windows.34**. The Setup executable is **287,613,440 bytes** and extracts **1,368 files**. The [Windows runtime](https://github.com/triple6xseven/ReflexCore/actions/runs/51934745061) and [Setup qualification](https://github.com/triple6xseven/ReflexCore/actions/runs/51936964236) cover the release commit, including fresh install, upgrade from Build 1, rollback and removal.

On Windows, a separate extraction verified the tracked files, dependencies and generated binary inventory. A fresh Codex profile connected to the packaged server and checked out the release source. The offline Strategy Games sample ran in both planning modes. [Reproduce the field measurement](BENCHMARKS.md#field-lab-on-windows). The matching [CS 1.6 add-on](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-beta.1-windows.34/ReflexCore-CS16-Integration-Setup-win-x64.exe) is **209,408 bytes**. [Check its component inventory](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-beta.1-windows.34/CS16-INTEGRATION-INVENTORY.json).

On one Windows PC, we restored an empty practice directory from the matching add-on. Studio started the isolated loopback server and released its port on stop. A separate local client test confirmed admission, team assignment, teammate commands and a rifle purchase. [CS 1.6 test scope](CS16-QUICK-START.md#what-the-build-34-check-covered)

Setup includes numeric field references, native analyzers and a read-only window viewer. Private simulator enrollment, personal settings, third-party game clients and local model weights stay separate. The bundled README points to the preceding downloads. Use the links above for this release.

#### Build 1

[Setup](https://github.com/triple6xseven/ReflexCore/releases/tag/v0.7.1-beta.1-windows.1) packages [c58e56b](https://github.com/triple6xseven/ReflexCore/tree/c58e56b178b1a07188a918e66ddeb31df4278c7a) as **0.7.1-beta.1-windows.1**. The [Windows runtime](https://github.com/triple6xseven/ReflexCore/actions/runs/50214216235) and [Setup workflow](https://github.com/triple6xseven/ReflexCore/actions/runs/50216391951) passed on this revision. The hosted runner checked fresh installation, upgrade from Preview 6, cancellation, rollback, repair by reinstall and removal. Independent inspection checked the embedded revision, package version, eight external inputs and public download hashes.

Setup includes Studio, Project Oracle, the Chrome extension and the Strategy Games interface. Private lab enrollment and optional model weights are excluded. The bundled README reflects the previous download at build time. Use this page for the current package.

### Windows Preview 6

[Setup](https://github.com/triple6xseven/ReflexCore/releases/tag/v0.7.1-alpha.2-windows.6) contains **986 files** in the extracted application. The executable is **281,594,880 bytes**. It was built from [protected main 8af05c8](https://github.com/triple6xseven/ReflexCore/tree/8af05c8d6ebaf815d3a35ff1a6571cb22d38c5fa) after [Windows runtime CI](https://github.com/triple6xseven/ReflexCore/actions/runs/49072074920) passed. The [Windows Setup job](https://github.com/triple6xseven/ReflexCore/actions/runs/49072981139) checked the installer before publication.

| Environment | Evidence |
|---|---|
| Hosted Windows Server 2022 | Executed the embedded install and uninstall transactions. Checked a first install, a folder task, cancellation, rollback to Preview 5 after a forced publication failure, upgrade, missing-file repair by reinstall, retained data and complete removal. Shortcuts and startup were off. |
| Windows 11 x64 | Independently extracted the same Setup. Checked the payload inventory, source and binary identities, Studio navigation, the bundled Chrome folder, direct Agent checks, queue and widget controls, Shelf, Batch, and search, keyword and Delta fixtures. Subject matching used a separate local model. |
| Public download | Fetched the installer and checksum without credentials and compared their exact bytes with the verified candidate. |

The initial [packaging check](https://github.com/triple6xseven/ReflexCore/actions/runs/49068514628) stopped before installation when Windows PowerShell passed a wrapped folder path to reflection. [PR #193](https://github.com/triple6xseven/ReflexCore/pull/193) bound the test to the exact method signatures. It kept the installer and the rollback checks intact.

These checks cover the underlying installation operations and the tested Windows components. The interactive wizard pages, the Chrome consent prompt on a fresh user profile and every clean PC configuration require separate acceptance. The earlier portable and game add-on downloads have their own version limits.

The README bundled with Setup reflects the source tree just before publication. Its download banner refers to Preview 5 and it includes a Preview 6 quick guide. Use the title bar and VERSION.txt to identify your installed version.

**Optional ReflexVision preview.** In Preview 6 a blocked detector can require a manual restart. A damaged capture stream can leave a stale frame marked live (RC-AUD-009). Stop and reopen the preview if it stops updating. File and image workflows do not require live window capture.

### Windows Preview 5

[Preview 5 Setup](https://github.com/triple6xseven/ReflexCore/releases/tag/v0.7.1-alpha.2-windows.5) includes File Intelligence with explicit folder enrollment, scoped automatic updates and scan status. Its [source revision](https://github.com/triple6xseven/ReflexCore/tree/08a0ef4688084552ce7f3afb05f01958d2e78d31) passed [Windows CI](https://github.com/triple6xseven/ReflexCore/actions/runs/48711110131). Qualification verified the installer extraction, native search and isolated Studio controls on Windows. The installer remains unsigned. The native FIDX prototype remains an engineering experiment.

### Windows Preview 4

The Windows app, portable ZIP and CS 1.6 Add-on share [`bdfbc18`](https://github.com/triple6xseven/ReflexCore/tree/bdfbc188b185ca1ab50e5ea7aa9f20bf57ed3b53) as their source revision. See the [protected Windows CI run](https://github.com/triple6xseven/ReflexCore/actions/runs/47496484080). The [CS 1.6 dependency inventory](CS16-INTEGRATION-DEPENDENCIES.md) identifies the supported runtime and Valve acquisition. Windows Application Control blocked an earlier unsigned test package in Windows Sandbox. The local gameplay evidence covers the tested owned client and private server, with broader compatibility tracked in the audit register.

### Windows Preview 3

Windows Preview 3 was built from [10af12f](https://github.com/triple6xseven/ReflexCore/tree/10af12f54b92e3c16b8d03e474ff8bc2c2933f36) after its [Windows CI](https://github.com/triple6xseven/ReflexCore/actions/runs/46996354450) passed. The packages carry matching source and version stamps. Both extracted payloads opened Studio. The portable copy completed the native Agent demo with an independently verified goal receipt. A disposable managed upgrade from Preview 2 preserved the fixture data and opened Preview 3 Studio. The payload retains the deterministic teammate and the existing learning gate. Subsequent documentation changes do not change the stamped source revision.

### Windows Preview 2

Windows Preview 2 was built from [1412104](https://github.com/triple6xseven/ReflexCore/tree/14121041cfcb00734d149a76b61ee044aa5a83df). Both packages carry matching SOURCE-REVISION.txt and VERSION.txt files. [Windows CI](https://github.com/triple6xseven/ReflexCore/actions/runs/46181476169) passed at that revision.

The actual packages passed SHA-256 and inventory checks, Setup extraction, a custom-path installation and launch, shortcut and autostart registration, and uninstall with data retention. An upgrade preserved settings, local model data, and queue history. Cancelling during staging kept the previous installation. The review package also recovered after termination with an active publication journal. The default destination and its existing installation record were verified without replacing that installation.

The portable launcher opened Studio. Studio and tray checks, the native Agent demo, folder verification, supervised extension renaming, and background WinForms composition passed. Windows denied foreground Notepad activation on the release test desktop. The workflow stopped without publishing output. The bundled ZXC Companion renderer loaded its model and stopped cleanly.

## Managed upgrades and recovery

Close Studio, the tray, workers and any MCP launcher using this installation before upgrading, including a launcher in another checkout with an explicit `-RuntimeRoot`. Select the same managed installation folder. Setup retains that installation's data directory. After a cancelled or interrupted installation, verify that the current data directory is unambiguous before retrying the same verified Setup. If both the installation and the adjacent `<installation>.reflexcore-setup/previous` folder contain `data`, or an unfinished journal cannot establish which copy is current, stop. Keep the installation, Setup work folder and journal intact for review rather than merging, copying or deleting either directory. Current development sources add explicit refusal checks for these layouts; this does not change the already published Beta 1 EXE. Legacy windows.1 installs, portable copies and source-staged version-pointer deployments use a different layout. Do not run managed Setup over a populated unrecorded installation.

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

Current packaging requires a clean tracked tree and records the source commit in `ReflexCore/SOURCE-REVISION.txt` inside the ZIP and setup payload. The [Windows payload copy contract](../tools/ReflexCore-WindowsPayload.ps1) defines how Git-tracked product files, dependency notices and compiled binaries map to installed paths, including fonts and relocated Studio host files. The builder checks their staged bytes. Setup qualification derives the same inventory independently and checks both the installed bytes and their presence in the managed removal record. Local settings and other retained user `data` are outside this immutable copy contract; pinned external inputs, source/version metadata, transaction behavior and removal retain separate checks. The [offline inventory fixture](../tasks/Test-WindowsPayload.ps1) tests this contract before any public package build.

**Setup build procedure.** After Windows runtime passes for the exact commit on protected main, a maintainer can run [Prepare Windows Setup](../.github/workflows/windows-preview.yml) with that commit and a distinct Windows package version (for example `0.7.1-beta.1-windows.2`). It uses a fresh GitHub-hosted Windows runner and the [pinned published Beta 1 package](../packaging/Prepare-WindowsPreview.ps1) for the existing redistributables. It builds the Rust and Studio binaries from source, includes the unpacked Chrome extension and local developer plugin sources and produces Setup plus a checksum. Alternatively, an operator-authorized merge commit can include a single line such as `ReflexCore-Setup-Request: 0.7.1-beta.1-windows.2` in its commit message. A successful push-run of Windows runtime on that exact protected-main head triggers the same Setup workflow. Other commits and PR runs do not request packaging. If main moves, use a fresh qualified head and request. The job cannot publish a release.

The [upgrade check](../tasks/Test-SetupUpgrade.ps1) invokes the embedded transactions on generated folders with shortcuts and autostart off. It checks a new install, an Agent folder inspection, cancellation, rollback, upgrade from the published Beta 1 Setup, missing-file repair by reinstall, retained data and complete removal. The wizard, Chrome permission prompt and a normal Windows 11 desktop require separate checks.

For a local build with approved inputs, run [Build-WindowsRelease.ps1](../packaging/Build-WindowsRelease.ps1) in Windows PowerShell 5.1 on Windows x64 with the Rust MSVC and .NET build tools. Pass `-SetupOnly` with `-Godot`, `-AvatarDirectory`, `-Net48` and an empty `-OutputDirectory`. The optional `-GodotNoticeDirectory` accepts the two pinned Godot 4.7.2 notice files for offline builds, named `LICENSE-GODOT.txt` and `THIRD-PARTY.txt`. The builder verifies the exact hashes before producing a package.

Current source takes its version from Studio and defaults to Windows package 1. For example, Beta 1 produces `0.7.1-beta.1-windows.1`. To increment the package number, pass a matching version such as `-Version 0.7.1-beta.1-windows.2`. To rebuild Preview 6, use its [original source](https://github.com/triple6xseven/ReflexCore/tree/8af05c8d6ebaf815d3a35ff1a6571cb22d38c5fa). Only the published checksum identifies the downloadable installer.

To reproduce the Preview 4 application packages, check out [the published source revision](https://github.com/triple6xseven/ReflexCore/tree/bdfbc188b185ca1ab50e5ea7aa9f20bf57ed3b53) and run `packaging/Build-WindowsRelease.ps1` with Windows PowerShell 5.1 and the project's normal Rust and .NET build prerequisites. Pass `-Version 0.7.1-alpha.2-windows.4`. Supply the official Godot 4.7.2 executable, the approved distribution copies of the Original and ZXC VRM pairs, a signed .NET 4.8 offline installer and an empty output directory. See [avatar attribution](COMPANION-ASSET-LICENSE.md).

The [CS 1.6 Add-on](CS16-QUICK-START.md) uses the matching Windows package and a Valve-supplied practice server source. Its build inputs are listed in the [dependency inventory](CS16-INTEGRATION-DEPENDENCIES.md).

[Godot licensing](https://docs.godotengine.org/en/4.7/about/complying_with_licenses.html) · [Microsoft Framework installation guidance](https://learn.microsoft.com/en-us/dotnet/framework/install/on-windows-10)
