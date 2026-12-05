# Play Counter-Strike 1.6 with ReflexCore

The add-on runs a private practice match with a Reflex teammate. You need your own copy of Counter-Strike 1.6.

## What you can download today

**[Download ReflexCore for Windows][studio]** to install Studio. The separate **CS 1.6 Integration Setup** is still in testing. A fresh copy of Windows Preview 3 needs a prepared ReflexCore practice server before it can start a match.

If you already have a prepared server, open **CS 1.6 & Control**, click **Start local teammate**, and wait for **Running**. Click **Launch and join local game**, then choose a team in CS. See [local lobby controls](CS16-LOCAL-TEAM.md) for more options.

## When the add-on installer is available

1. Install Counter-Strike 1.6 through Steam and open it once.
2. From the same [Windows release][releases], download and run **ReflexCore Setup**, then **CS 1.6 Integration Setup**. Confirm the detected game or browse to `hl.exe`, and leave **Recommended · Download the official server** selected.
3. Keep Steam open and signed in. In Studio, open **CS 1.6 & Control**, click **Start local teammate**, then **Join Studio server**. Choose a team in CS to meet Reflex.

<details>
<summary>Advanced setup with an existing server folder</summary>

Choose **Advanced · Use an existing HLDS folder** if you already have a compatible dedicated server. To prepare one yourself, download and extract [Valve SteamCMD for Windows][steamcmd-zip]. Open PowerShell in the extracted folder and paste this command.

```powershell
.\steamcmd.exe +force_install_dir "$env:LOCALAPPDATA\ReflexCore Valve Server" +login anonymous +app_set_config 90 mod cstrike +app_update 90 validate +quit
```

In the add-on wizard, select **ReflexCore Valve Server** under your Windows Local AppData folder. It should contain `hlds.exe` and a `cstrike` folder. If SteamCMD reports an incomplete installation, run the command again. [Valve's SteamCMD guide][steamcmd].

</details>

[Follow the add-on installer’s progress][installer-pr].

[studio]: https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-alpha.2-windows.3/ReflexCore-Setup-win-x64.exe
[releases]: https://github.com/triple6xseven/ReflexCore/releases
[steamcmd]: https://developer.valvesoftware.com/wiki/SteamCMD
[steamcmd-zip]: https://steamcdn-a.akamaihd.net/client/installer/steamcmd.zip
[installer-pr]: https://github.com/triple6xseven/ReflexCore/pull/84
