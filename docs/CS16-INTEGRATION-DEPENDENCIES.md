# CS 1.6 Integration dependencies

The Windows Integration Setup targets a free, owned local GoldSrc practice match. It requires the matching ReflexCore Windows package and a compatible client from the user's Counter-Strike 1.6 installation. Setup can obtain the dedicated server automatically, or reuse a compatible HLDS folder in Advanced mode. It downloads third-party server extensions from their official release URLs and verifies each archive against `packaging/cs16/upstream.json`.

## Runtime inventory

| Component | Origin and verification |
| --- | --- |
| Valve SteamCMD | [Official Windows bootstrap](https://steamcdn-a.akamaihd.net/client/installer/steamcmd.zip). Setup checks Valve's Authenticode signature and uses an anonymous session in temporary installation staging. Valve maintains its own updater. |
| Valve HLDS and CS GameDLL | SteamCMD app 90 with the `cstrike` mod, build 15961496. The lock lists the verified engine, GameDLL, DLLs and `liblist.gam`. Automatic and Advanced setup accept the same file identities. |
| Counter-Strike 1.6 client | User-supplied compatible local installation. Setup checks the x86 executables and the exact supported BSP as `de_dust2` or an existing `de_reflex_dust2`. For the latter, the managed server uses the same alias and a copy of the pinned YaPB graph. Setup leaves client files intact. ReflexCore does not verify game purchases or access Steam account data. |
| Dust II | Locally supplied Valve BSP SHA-256 `15945389528d113562ede0a2c80647ebfa799079ed1c05a25379bcf84e4e9286`. |
| ReflexCore Lobby and movement adapter | Built from the release source. The installer records the Pawn module digest, x86 movement adapter digest and protocol version. Managed servers use sealed default Metamod and AMX Mod X plugin lists so the engine can load the modules during initial startup. |
| Four ReflexCore routes | Generated at build time with `examples/plan_cs16_bsp_route.py` from the exact Valve BSP. The setup embeds only the numeric route files and their SHA-256 digests. |
| AMX Mod X 1.10.0.5488 | Official base and Counter-Strike ZIPs. Runtime files include AMX Mod X, CStrike, CSX, FakeMeta, Fun, Ham Sandwich, gamedata, language data and config. The compiler stays in the build environment. |
| Metamod-P 1.21p38 | Official release and exact Windows i686 DLL. |
| YaPB 4.4.957 | Official Windows ZIP, bot DLL, configuration, localization and navigation graph. |
| Studio and setup | Windows x64, .NET Framework 4.8, Windows PowerShell, curl and tar. Engine plugins remain Windows x86. |

The integration setup, the main ReflexCore installer, and the portable archive contain no Valve executables, maps, credentials or copyrighted game assets. A live server fixture still needs the original files supplied by the user or obtained from Valve.

## Inspect an owner-managed Windows server folder

From a ReflexCore checkout, run this read-only inspection on the computer with the existing server files.

```powershell
powershell.exe -NoProfile -File .\tools\Get-CS16ServerPlan.ps1 -ServerFolder "C:\Games\My CS Server"
```

The JSON report checks the supported Valve HLDS executable, engine libraries, CS GameDLL, Dust II BSP, Metamod-P and six AMX Mod X runtime DLLs against the reviewed SHA-256 lock. The extension digests come directly from the pinned AMX Mod X and Metamod-P archives. The inspection also confirms the expected Windows x86 executable or DLL format for the server, GameDLL and extensions. `pinned-files-verified` means these files match. The plan lists the existing configuration and Reflex-owned paths reviewed by the owner installer.

Existing loader registration, plugin activation, normal server settings, administrator permissions and live modules require separate verification. Linux, ReHLDS, alternative maps and different extension builds remain outside this lock. The current Pawn lobby, its practice commands and the native player movement adapter retain their local practice authorization. The owner-managed transaction is a separate source candidate and the server-folder report grants no command authority. [Owner-managed installation and recovery](CS16-OWNER-SERVER.md)

## Account and server authority

Routine development uses isolated, explicitly authorized local fixtures without a personal Steam account. The server-side bot can be qualified with supported dedicated server files and no graphical client. A graphical test requires a compatible client that can complete the ordinary engine handshake in the fixture. Record an unavailable handshake as a limitation of that test and continue independent work.

ReflexCore does not check game purchases or inspect Steam credentials, tokens, cookies, sessions or private account data. Studio offers manual joining for a Steam-library client the operator opens independently. Technical file checks, process ownership and server authorization remain mandatory. A SteamID is an identity field.

Keep Valve authentication, DRM, VAC and anti-cheat unchanged. Automated clients are confined to authorized isolated fixtures and do not join VAC-protected or unrelated public servers. Server administrators retain their own authority and policies. Compatibility evidence applies to the tested environment only.

The community target is a visibly identified server-side bot installed through compatible AMX Mod X and Metamod on a server the administrator controls. Internet visibility, local network placement, VAC state and administrator authority are separate properties. A compatible owner-managed or community server may be Internet-accessible. Its server-side bot does not require player autoplay, special practice rules or a continuously running Studio. Manual remote installation must use the administrator's existing authenticated access. F9 remains a separate capability for explicitly authorized practice with informed participants.

## Notices and source

- [ReflexCore source and MIT license](https://github.com/triple6xseven/ReflexCore) cover first-party source. The build inventory identifies the exact commit for the shipped binaries.
- [AMX Mod X release 1.10.0.5488](https://github.com/alliedmodders/amxmodx/releases/tag/1.10.0.5488) provides the original archives and corresponding GPL source and exceptions.
- [Metamod-P 1.21p38](https://github.com/Bots-United/metamod-p/releases/tag/v1.21p38) provides the original archive and GPL source.
- [YaPB 4.4.957](https://github.com/yapb/yapb/releases/tag/4.4.957) provides the original archives and source. Those files retain upstream terms and notices.
- The x86 adapter uses [Valve's HLSDK at the pinned revision](https://github.com/alliedmodders/hlsdk/tree/a0edb7792a96998d349325bebab8ea41ec5cb239) and [the pinned Metamod HL1 API](https://github.com/alliedmodders/metamod-hl1/tree/18a10db686702e8ae9e0fcb5b5febf8881dc9c2d). The SDK allows free game modifications and directs commercial SDK use to Valve. Its terms and the Metamod GPL linking exception apply to the adapter's external interfaces. Public packaging requires review of all applicable notices and corresponding source.

The local profile seals the selected engine, GameDLL, routes and critical extension files. Studio reports file verification separately from confirming a live listener, loaded modules and a connected client.

The managed HLDS build retains Valve's `hlds_steamgames.vdf` and verifies the x86 Steam runtime libraries from the same source. Setup uses SteamCMD to acquire server files. Studio confirms the engine reaches a live round. For the installed local practice workflow, use **Start local teammate → Join Studio server**. [Direct join](CS16-QUICK-START.md#join-directly-when-favorites-does-not-list-the-match) works independently of the server browser.

AMX Mod X 1.10.0.5488 emits CRC mismatch warnings for several gamedata entries on the pinned engine and GameDLL. Their observed CRCs are `E739418A` and `57C8CF95`. The same warning class occurred in working starts and did not block the earlier client join, bot spawn or movement. Those outcomes do not cover every CRC-gated hook. Keep the compatibility checks enabled.

## Owner-console bot candidate

`games/cs16-practice/reflexcore_owner_bots.sma` is a separate AMXX build target for a Windows dedicated-server qualification. It shares the existing actor and expects the prepared `de_dust2` routes. The local-practice package continues to build `reflexcore_lobby.sma`. Qualify the owner module by itself in an owned fixture before considering installation alongside an existing server configuration.

The candidate starts with bot control disabled. The owner uses the server console's existing authority, including its authenticated remote console where the administrator has enabled it. The AMX Mod X callback is registered through [register_srvcmd](https://amxmodx.org/api/amxmodx/register_srvcmd). The single server command has these forms.

- `rc_reflex_owner_bots status` reports current permission, actor presence and pending cleanup.
- `rc_reflex_owner_bots enable` checks the dedicated route environment.
- `rc_reflex_owner_bots add_t` or `rc_reflex_owner_bots add_ct` requests one visibly named Reflex bot using ordinary game team admission. At least one slot stays free for a human.
- `rc_reflex_owner_bots remove` retries removal only for the matching fake client and positive engine user ID. `disable` also revokes permission.

If admission fails after allocating a fake client, the module verifies cleanup before it permits another bot. If GoldSrc did not expose a positive user ID for that allocation, the module reports pending cleanup and refuses to guess the occupant. Check the server console and recover using the dedicated server's own controls before trying again. For a connected bot, the module verifies the AMX Mod X bot classification. GoldSrc can clear the raw fake-client entity flag during team and class admission even though the same identified bot remains connected. Current slot, original positive userid and entity serial must still match.

The owner build leaves player command registration, F9, the player movement adapter, practice settings, Learning and Studio control with the local-practice build. The candidate uses normal game rules for the bot's purchases and team admission. The offline Pawn fixture `games/cs16-practice/fixtures/test_owner_bots.sma` covers default off, reserve capacity, duplicate admission, removal retry and reused identity. A live owned dedicated-server acceptance test must confirm console-only routing, exact module and routes, capacity, ordinary game settings and cleanup before an installer can expose this mode.
