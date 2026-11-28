# Getting started on Windows

The [Windows x64 preview](https://github.com/triple6xseven/ReflexCore/releases/tag/v0.7.1-alpha.2-windows.1) runs on Windows 11 x64 with .NET Framework 4.8 or a compatible newer Framework. Use a writable folder and an interactive desktop. Windows 11 includes a compatible Framework. The basic Agent demo needs no GPU model, developer tools, Ollama, or game installation.

## Download and open

1. Choose **Setup** or **Portable ZIP** on the release page. Verify the file against the [published SHA-256 checksums](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-alpha.2-windows.1/SHA256SUMS.txt).
2. **Setup** installs under `%LOCALAPPDATA%\Programs\ReflexCore` by default, adds a Start menu shortcut, and offers the signed Microsoft prerequisite if needed. It requires an unused installation folder. **Portable** requires extracting the whole ZIP. Launch the extracted `ReflexCore\ReflexCore.exe`. If Framework 4.8 is missing, use the bundled `Prerequisites\net48.exe`.
3. Open **Agent → Run Agent Demo**. Select the pending row and choose **Approve Selected**. Read the terminal status in **Task queue**. For a file result from the published build, choose **Notepad · Create File**, approve it, and let the owned editor stay in the foreground. The task verifies the saved file by reopening it.
4. Use **Cancel Selected** for a pending task. Use **Stop task** or **Ctrl+Alt+P** to request a stop. Check the queue afterward for the recorded outcome.

Check a download from PowerShell in the folder containing it:

```powershell
Get-FileHash -Algorithm SHA256 .\ReflexCore-Portable-win-x64.zip
```

For Setup, use `ReflexCore-Setup-win-x64.exe` as the filename. Setup and the portable launcher are unsigned. SmartScreen can warn about reputation. A matching checksum identifies the published artifact. Keep Windows security protections enabled.

## Desktop and optional components

- **Foreground tasks** need the owned target window to have focus. If it loses focus, leave the task stopped and restart it only after checking the result. **Background** is available for supported workflows in current development source. It avoids taking the keyboard or mouse for those workflows.
- **Companion.** The preview includes the Godot renderer and Original and ZXC characters. Use **Companion & Widgets** or the tray **Widget** menu to switch off the overlay or configure its behavior. Its bundled profile starts ZXC in Free Roam. See [Companion setup](REFLEXCOMPANION.md).
- **Local models.** Install [Ollama](https://ollama.com/download/windows) separately to try model-assisted tasks. Use Studio's **Models** page to inspect the local service and choose a supported model appropriate for the machine. See [local model controls](MODEL-CONSOLE-062.md).
- **Offline Gaming Lab.** The game, owned GoldSrc server, and game-specific dependencies are separate. See [Local Teammate](CS16-LOCAL-TEAM.md).

## Troubleshooting and removal

If Studio fails on first launch, check that you extracted the full ZIP and can write to the application folder. Close any existing ReflexCore instance before starting an isolated copy. Check **Diagnostics** after launch. Queue data, results, and packaged companion settings are under the app's `data` folder. Back up any reports and settings you want to keep.

To remove the preview, exit Studio and the tray, remove the installation or extracted folder, and remove the ReflexCore Start shortcut if Setup created one. Setup does not register an uninstaller. Leave shared Windows prerequisites in place. If you explicitly enabled any Windows startup entry, turn it off before removing the app.

## Release qualification

The published `v0.7.1-alpha.2-windows.1` release page identifies source commit [c972406](https://github.com/triple6xseven/ReflexCore/tree/c972406). Its SHA-256-verified portable archive does not include a source stamp. The current builder writes one.

A candidate built from [c4555f1](https://github.com/triple6xseven/ReflexCore/tree/c4555f1) passed checksum, clean ZIP extraction, Setup extraction, interactive Start shortcut launch, and fixture cleanup. Both extracted distributions passed Studio smoke checks. The Setup payload passed the real queue, background WinForms composition, foreground Notepad, and independent file readback tests. The candidate includes the signed Microsoft offline prerequisite, the official Godot 4.7.2 binary and notices, and the same approved avatar files as the published preview. The initial data inventory contained only the four avatars and their bundled settings.

**Known companion visual limitation.** The bundled Original companion passed `check_rig.gd`. The default ZXC variant failed its happy-pose hand-depth assertion. The fixture requires world Z displacement above 0.06. ZXC produced approximately -0.172 and -0.161. On the rig's calibrated forward axis those samples project to +0.172 and +0.161. Original passes the world Z assertion with the opposite projection. The published windows.1 package also fails the ZXC assertion. Seated leg alignment and the measured drag-hand checks met their bounds. The happy-pose assertion is deferred for the alpha. Renderer startup and shutdown remain part of package qualification. The signed prerequisite was inspected on Windows 11 with Framework already installed. Its installation branch on an older system was not exercised.

To reproduce the failing check from the extracted candidate's `ReflexCore` directory:

```powershell
.\runtime\Godot.exe --headless --path .\companion3d --script res://check_rig.gd -- "$((Get-Location).Path)\data\companion3d\avatar-zxc-stockings.vrm"
```

## Managed installer in development

The next Setup uses a native wizard with an editable folder and Browse button. The default is `%LOCALAPPDATA%\Programs\ReflexCore`. Desktop and Start menu shortcuts are selected by default. Start with Windows is off by default. The completion page offers to launch Studio.

Close Studio and exit the tray before an upgrade. Select the original managed installation directory to preserve its data folder. The wizard retains the registered shortcut choices for upgrades. A portable copy or the older windows.1 Setup folder has no managed inventory. Choose a separate folder for those installations. The managed installer refuses to replace unrelated files.

Use **Settings → Apps → Installed apps → ReflexCore → Uninstall** for a managed installation. Keeping settings, models, and queue history is selected by default. Portable extraction works without shortcuts or Windows registration.

## Building the packages

Current packaging requires a clean tracked tree and records the source commit in `ReflexCore/SOURCE-REVISION.txt` inside the ZIP and setup payload.

From the [release source revision](https://github.com/triple6xseven/ReflexCore/tree/c972406), run `packaging/Build-WindowsRelease.ps1` with Windows PowerShell 5.1 and the project's normal Rust and .NET build prerequisites. Supply the official Godot 4.7.2 executable, the approved distribution copies of the Original and ZXC VRM pairs, a signed .NET 4.8 offline installer and an empty output directory. See [avatar attribution](COMPANION-ASSET-LICENSE.md).

[Godot licensing](https://docs.godotengine.org/en/4.7/about/complying_with_licenses.html) · [Microsoft Framework installation guidance](https://learn.microsoft.com/en-us/dotnet/framework/install/on-windows-10)
