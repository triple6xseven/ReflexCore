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

## Building the packages

Current packaging requires a clean tracked tree and records the source commit in `ReflexCore/SOURCE-REVISION.txt` inside the ZIP and setup payload.

From the [release source revision](https://github.com/triple6xseven/ReflexCore/tree/c972406), run `packaging/Build-WindowsRelease.ps1` with Windows PowerShell 5.1 and the project's normal Rust and .NET build prerequisites. Supply the official Godot 4.7.2 executable, the approved distribution copies of the Original and ZXC VRM pairs, a signed .NET 4.8 offline installer and an empty output directory. See [avatar attribution](COMPANION-ASSET-LICENSE.md).

[Godot licensing](https://docs.godotengine.org/en/4.7/about/complying_with_licenses.html) · [Microsoft Framework installation guidance](https://learn.microsoft.com/en-us/dotnet/framework/install/on-windows-10)
