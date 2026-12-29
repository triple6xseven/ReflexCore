# Play Counter-Strike 1.6 with ReflexCore

**[Download CS 1.6 Add-on][addon]** · [Matching Build 35 Setup][studio] · [SHA-256](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-beta.1-windows.35/SHA256SUMS.txt) · [All add-ons](WINDOWS-DOWNLOADS.md#add-ons)

**Already have Studio?** Open **CS 1.6 & Control → Integration & Setup → Download matching add-on**. Use the add-on built for the exact Studio package in `VERSION.txt`. If a practice folder was emptied, run the matching installer again and check the integration status before starting the server. Keep your own game files.

Use the **Build 35** installer and add-on together. You need your own compatible game client. The add-on prepares a separate local server for practice with a Reflex teammate. Initial automatic setup requires internet access and at least 1,350 MiB of free staging space (1,050 MiB when reusing the pinned server folder). SteamCMD retrieves the dedicated server; Setup obtains and checks AMX Mod X, Metamod-P and YaPB from their pinned official releases. You do not need to fetch those four archives manually for the ordinary setup. The game client itself is not included. [Inspect the add-on inventory](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-beta.1-windows.35/CS16-INTEGRATION-INVENTORY.json).

1. Check both downloads against the checksums above, then install **ReflexCore for Windows**.
2. Run **CS 1.6 Add-on Setup**, choose your Counter-Strike 1.6 folder, and click **Install add-on**. Setup prepares the practice server automatically.
3. Open Studio → **CS 1.6 & Control** → **Start local teammate**. Click **Join Studio server**, then choose a team in the game to meet Reflex.

## Join directly when Favorites does not list the match

Wait for **Server running**. Open the console in your own CS client and enter the command shown by Studio. For the default private profile, enter this command.

```text
connect 127.0.0.1:27164
```

Choose T or CT to meet Reflex. A browser listing depends on server-query replies and the client browser. The direct connection uses the engine's ordinary client handshake.

## Verify or repair the add-on

If you removed the practice folder to free up space, Studio can still remember its location. Open **CS 1.6 & Control → Integration & Setup → Check integration**. A missing `integration.json` means the managed server files need to be restored. Keep your game folder separate. Use **Download matching add-on** for a release with a published add-on, then **Open Integration Setup…** to select the installer. Both packages must carry the same full Windows version and source revision.

The **Private on this PC (isolated)** profile requires a supported Sandboxie Plus installation. **Private on this PC** uses the same local game server without Sandboxie. A successful file check confirms the installation. Wait for **Server running** to confirm that the lobby actually started.

If a Sandboxie dialog appears, respond in that window. Studio waits up to two minutes for the prompt and keeps **Cancel startup** available. Cancelling dismisses the owned launch dialog and checks that the box and port are empty before releasing the session. If cleanup cannot be confirmed, Studio keeps the lease. Leave unrelated boxes and game processes alone.

1. Close the local match using **Stop local server**, then exit Studio and the game when you are ready.
2. Run the same **CS 1.6 Add-on Setup**. Use **Check existing installation** to verify the managed files. Use **Install or repair** with the existing destination if Setup reports missing or changed components.
3. Reopen Studio and start a private match. Wait for **Server running** and join before treating the repair as successful.

If Setup rejects the client or server folder, check the selected folder and the supported Windows x86 game files. Advanced setup accepts the pinned Valve server build described in the dependency inventory. ReflexCore leaves your installed game and personal Steam account under your control. [Dependency inventory](CS16-INTEGRATION-DEPENDENCIES.md)
<details>
<summary>Advanced setup with an existing server folder</summary>

Open **Advanced options** and choose **Use an existing HLDS folder** if you already have a compatible dedicated server. To prepare one yourself, download and extract [Valve SteamCMD for Windows][steamcmd-zip]. Open PowerShell in the extracted folder and paste this command.

```powershell
.\steamcmd.exe +force_install_dir "$env:LOCALAPPDATA\ReflexCore Valve Server" +login anonymous +app_set_config 90 mod cstrike +app_update 90 validate +quit
```

In the add-on wizard, select **ReflexCore Valve Server** under your Windows Local AppData folder. It should contain `hlds.exe` and a `cstrike` folder. If SteamCMD reports an incomplete installation, run the command again. [Valve's SteamCMD guide][steamcmd].

</details>

## Build 35 package

The embedded inventory and eight managed assets match the [published inventory](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-beta.1-windows.35/CS16-INTEGRATION-INVENTORY.json). On 29 December 2026 all four dependency archives were independently downloaded and matched their pinned hashes; the SteamCMD bootstrap was reachable. These are package and dependency checks, not a fresh server acquisition or gameplay test. The gameplay check below applies to the earlier build.

## What the Build 34 check covered

We restored one empty managed directory from the matching add-on with a verified local copy of the server dependencies. Studio reached server readiness on loopback under Sandboxie and released the port on stop. A separate test with an independently installed local client confirmed admission and team assignment, hold, follow, free movement and a rifle purchase through the server log. This check covers one Windows 11 PC. It does not certify external LAN discovery, every game client or fresh dependency downloads.

[studio]: https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-beta.1-windows.35/ReflexCore-Setup-win-x64.exe
[addon]: https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-beta.1-windows.35/ReflexCore-CS16-Integration-Setup-win-x64.exe
[steamcmd]: https://developer.valvesoftware.com/wiki/SteamCMD
[steamcmd-zip]: https://steamcdn-a.akamaihd.net/client/installer/steamcmd.zip
