# Local team play on Dust II

**[Download the CS 1.6 add-on](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-alpha.2-windows.4/ReflexCore-CS16-Integration-Setup-win-x64.exe)** · [Matching Preview 4 setup guide](CS16-QUICK-START.md) · [All add-ons](WINDOWS-DOWNLOADS.md#add-ons)

This is the development guide for an optional local sandbox. The operator confirmed that the installed server starts and accepts a direct connection. Private Reflex matches and the trusted LAN isolation change followed the public Preview 4 add-on. [Check feature availability](FEATURES.md).

In **CS 1.6 & Control**, choose **Private on this PC** or opt into **Show in LAN browser** on a trusted local network. Choose **Start local teammate**. Wait for **Server running**, check the displayed address, then choose **Join Studio server**. During startup, **Start local teammate** stays disabled. Use **Cancel startup** to abandon the request or **Stop local server** once it is running. If LAN admission fails, **Start privately on this PC** starts a loopback lobby. A loopback server can be joined directly on this PC. LAN browser discovery requires an eligible private network and a client that receives its discovery replies. **Launch Sandboxie spectator** starts a separate client using the installed Sandboxie Plus DefaultBox.

During an isolated match, **Server status delayed** can mean Windows temporarily cannot confirm UDP ownership. Studio pauses commands, keeps the game process and checks again. **Stop local server** stays available. A conflicting listener or three consecutive observations of a missing endpoint end the owned session.

**Private on this PC (isolated)** keeps the server in its own Sandboxie Plus box. The game client joins from outside. This profile needs the managed integration. Studio remembers it for private play and **Start Dev test**. Studio verifies the owned process, server libraries and exclusive loopback endpoint before offering Join.

Choose the private server profile, then select **Reflex vs Reflex · 1v1**, **Reflex vs Reflex · 2v2**, or **Custom Reflex teams**. Custom teams remember your last T and CT counts. Both sides currently support one or two Reflex bots. Choose **Start private Reflex match**. Studio verifies the round and both team counts before enabling **Watch match**. Paste the copied command into an open CS client and choose **Spectate**, or join a team to play. The private match keeps a slot for a human player. Local Windows engine tests verified 1v2 and 2v1 through the Studio controls. Live graphical spectator admission still requires independent verification.

To save the configured server address in the CS browser, use **Copy server address**. In CS, open **Find Servers > Favorites > Add a server**, paste the address and save it. A private address works on this PC.

The default private address is `127.0.0.1:27164`. If Favorites already contains it and the running lobby is absent, use **Join Studio server**. An owned HLDS can reach a live round while its server-browser information queries time out.

When playing through Steam, open CS yourself, select **Copy join command**, and paste the command into the CS console. Studio checks the chosen game's technical compatibility and the local server session. For an automatic Sandboxie spectator, select **Choose spectator client…** and choose `hl.exe` from a compatible local Windows x86 installation with the same practice map. Studio saves this choice separately from the ordinary client and leaves game bindings unchanged. An existing compatible custom primary client can still serve both roles without another selection. See the [account and server authority policy](CS16-INTEGRATION-DEPENDENCIES.md#account-and-server-authority).

Use **Integration & Setup → Check integration** at the bottom of the CS page for a full file audit. The saved result shows the time of the last completed check. **Automatically check integration** is off by default. When on, it can run once per Studio session on that page if the selection or Studio build has changed since the saved result, or if a previous result is unavailable. Full checks can be cancelled. The server validates its required files and ownership at startup regardless of the preference.

## Product qualification matrix

| Requirement | Highest qualified stage | Remaining acceptance |
| --- | --- | --- |
| Private server, direct join and Stop | The operator confirmed local play. [Installed checks](EVIDENCE-OVERVIEW.md#private-cs-16-server-lifecycle) recorded eight ready launches, two deliberate cancellations and ten clean shutdowns. | New client or package combinations require their own checks. |
| Optional discovery and Dev test | Direct join works independently. The selected LAN profile reached a round but the browser omitted it. Dev admission has fixture evidence. | Check Favorites and LAN visibility separately. Verify automatic Sandboxie admission, the detached view and physical F9 with a compatible client. |
| Manual server administration | The canonical Servers workflow verifies installation and recovery for pinned Windows dedicated packages. | Qualify remote administration, Internet-hosted operation and an ordinary client independently. |
| Shared actor and F9 behavior | The shared projection, contact check and [cached command guard](../games/cs16-practice/reflexcore_lobby_pilot_guard.inc) passed offline Pawn fixtures. Cached commands can drop invalid actions after an item or state change. They cannot add an action. | Prove shared goal, navigation and recovery behavior on matching actor inputs. Verify real F9 independently. |
| Multi-Reflex | 2v2 is the largest delivered owner package. An independent 5v5 test recorded ten active actors and a natural round result. | Qualify the larger package transaction and the Studio play flow. |
| Experience and self-play | Single-actor terminal and life attribution is delivered. Multi-actor native outcomes have separate observe-only evidence. | Qualify behavioral selection and its independent effects before admitting multi-actor experience. Fit and promotion remain gated. |
| Studio workflows | Installed Play, Vision and default-off Integration & Setup. | Server management, team composition and self-play controls depend on independently qualified actions. |
| Reusable cognitive runtime | Existing universal runtime and asynchronous optional reasoning remain available. | Reuse actor identity, verification and evidence only where the environment provides matching semantics. |

Join T or CT. The first local player to choose a team gets a ReflexCore teammate and, when the other team is empty and a slot is free, a YaPB opponent. Press **H** for **Follow me**, **Regroup**, **Hold / Cover**, **Play Objective**, team selection and spectator controls. The menu shows occupied and free slots. The active aim profile appears in the title and beside the selected item. The owner can change Normal or Precision while spectating. **J** opens bot settings with separate **Add T bot** and **Add CT bot** actions. Difficulty sets the default for new opponents and preserves the players already connected.

Reflex runs as a server-side fake client. Its native game adapter uses the local Dust II routes and observable in-game evidence. See [playable teammate](CS16-PLAYABLE-TEAMMATE.md) for the independently exercised scenarios. YaPB supplies the separate comparison opponent. The prepared server binds the local map, module, routes and [YaPB release](https://github.com/yapb/yapb/releases/tag/4.4.957) to their deployment identities. Stop the session from Studio.

## Studio practice supplies

The Studio practice lobby stocks the living teammate owner and Reflex with one HE grenade, one smoke grenade, and two flashbangs. The server checks their inventory once a second and restores missing items up to the normal limits. Spectators and other players do not receive this supply. Matches outside the Studio practice configuration keep their usual inventory rules.

The stock Windows GameDLL sends a 540-second round clock. Studio requests a 99-minute buy window in ordinary buy zones and disables the stock idle kick. The plant countdown and the usual ways to finish a round remain active. The long buy window and extended spectator session require separate gameplay qualification.

## Manual aim practice

In the private Studio lobby, the teammate owner selects **H → More → Start aim practice**. At a T or CT spawn the drill places up to seven stationary opponents around the live Reflex actor. Away from spawn the menu displays a pending request that can be cancelled. Actual capacity and current player-hull clearance can reduce the count. The in-game message reports how many targets were placed. Normal weapon, health, damage and kill events apply to these targets.

An alive operator receives the game's HE, flash and smoke grenades with replenishment during this preset. Select **Stop aim practice** to release the practice slots and end the refill. The active drill also ends at round end or when its operator or actor disconnects. Approach collection resumes in the next ordinary round. Use free-moving opponents separately to assess decisions during normal play.

To check the installed build, start the preset once with Reflex on each side. Compare the menu count against the connected players. Throw each grenade and check the actual inventory. Switch aim profiles from Spectator, observe one target death, stop the drill, then confirm ordinary players and pre-existing bots are still present. Record the module identity and the result of each action. Compilation covers the Pawn interfaces; this manual check requires the owned game.

## Play as your own character

1. Open **CS 1.6 & Control** and find the **Connect CS 1.6 · Player control** card at the top.
2. Select **Studio local server** to play on the Studio server. Start it below, join it in CS, and return to the card. For a match you create in CS, select **My match (New Game)**.
3. Click **Connect Reflex to CS 1.6** and wait for **Connected**. If the card asks you to restart CS, finish or leave your current match when ready before restarting. **Choose CS client…** selects the local Windows GoldSrc hl.exe without starting it. Then click **Connect Reflex to CS 1.6**. The Sandboxie spectator stays separate.
4. Join T or CT, spawn, then press **F9** in the game. The card shows **Connected · Autopilot active** after movement is acknowledged. Press **F9** again to return to manual control for the same player.
5. Click **Disconnect Reflex** to release your player and keep CS open. Stop the Studio server separately with **Stop local server**. Use **H** for teammate orders and the **Learning** card to control collection.

The listen profile requires a compatible Windows GoldSrc client with cstrike/liblist.gam and cstrike/dlls/mp.dll, plus a verified ReflexCore server bundle. Custom installers and executables require their own in-engine qualification. If the original Dust II differs from the reference map, the prepared listen profile uses **de_reflex_dust2**.

The server-side AMXX plugin associates player control with the local player's userid and life. A small Metamod movement adapter applies the selected commands during the server's movement step. The separate teammate is a different game entity. ReflexVision captures the selected window for preview and image detection. A vision box alone provides no team identification.

## Keys

Studio requests a 99-minute buy window in ordinary buy zones, a nine-minute round and no stock idle kick. Objective events and team wins can end a round earlier.

The Windows desktop preview at `e8f9462` opened a private Dust II match from Studio. A game-window F9 applied 54 movement commands to the CT host and the engine reported 64.4 units of displacement. The second F9 released the player. A manual W press moved the same life 58.0 units. Studio displayed the player ID and release reason. This checks the listen host on the separately labeled shortcut.

The dedicated lobby has a separate adapter check. An earlier run printed the movement plugin as running in Metamod while the 64-bit PowerShell service rejected its 32-bit module inventory. The service now uses the same cross-bitness reader as Studio for both the server adapter and spectator detection. It still verifies the exact module path and disk digest before declaring the server ready.

On the Windows candidate at `8fe9e92`, Studio attached to an already-running prepared Dust II listen match. The CT host selected through Studio (player 1) moved 88.1 engine units under F9, with 68 applied movement commands. A second F9 returned control and a manual W press moved the same player 44.7 units. Studio showed both transitions. This run started the prepared map on the command line. The New Game menu, separate dedicated teammate, LAN browser and Sandboxie require their own checks. The shipping desktop Learning build uses the earlier F9 binding.

In a private Windows dedicated match on candidate `648b409`, the service observed the current configuration receipt, both server plugins and the bound endpoint. In round 1 the foreground game received F9 for Terrorist player 1. The engine recorded 94 applied movement commands, 96.4 units of player displacement and 36.7 units of independent movement by teammate 2. The next F9 returned control and a manual W press moved the same life 120.3 units. Learning stayed Off with the same request identity. Disconnect also returned an engine acknowledgement and a subsequent F9 left the player in Manual. This fixture exercised game input and the service. Desktop launch, connection to an existing listen game and LAN browser discovery have separate acceptance records.

The actor attempts a team rifle purchase in a buy zone and checks the inventory before reporting success. The lobby refills wallets to $16,000 once a second. The independent practice adapter does the same during authorized test runs.

**Choose client and install keys…** accepts the primary client's `hl.exe`. The launcher installs `reflexcore-lobby.cfg` and adds one line to `userconfig.cfg`. Close CS before restoring controls. The original copies are beside the affected files as `<name>.reflex-<SHA256>.bak`. Restore the copies from the installation you want to undo, including `config.cfg`. For a newly created `userconfig.cfg`, remove the `exec reflexcore-lobby.cfg` line. Restore a previous `reflexcore-join.cfg` from its backup if needed.

**Join Studio server** launches the configured client or offers a choice for the ordinary game already open. The join controls show the request and its result separately from the server and teammate status. For Steam, open the game yourself and use **Copy join command**. For a compatible custom local client, choose **Restart CS and join** to relaunch that same client with the verified address, including when its keys were just installed. Confirm Quit in CS if prompted. Studio checks the client's UDP port against the fresh server player record before reporting a verified join. **Connect Reflex to CS 1.6** then enables F9 for that player.

**F8** runs a native client config for the selected Studio lobby. Studio updates it for a configured custom local client when the server becomes ready and refreshes it when you choose **Join Studio server**. Use **Copy join command** for Steam. Restart a running client once after the first key install. If your GoldSrc main menu does not dispatch the F8 binding, use **Join Studio server** or **Find Servers > Favorites** with **Copy server address**. Stock client versions can differ in menu key handling. When Studio stops the lobby normally, the F8 config reports that the server is unavailable. An abrupt Studio shutdown may leave the old address on disk until the next start. Use Studio's current status before reconnecting.

**Copy join command** immediately copies plain console text such as `connect 127.0.0.1:27164`. **Copy server address** copies just the address. Both buttons are available before startup and after a failure. The private profile has a configured loopback address. Studio can copy the LAN address once the worker has selected it. If no LAN endpoint has been assigned, Studio says so. Copying an address reports clipboard success. The separate server status reports readiness. If Windows classifies the connection as Public, Studio shows the reason under **Studio local server**. Use **Windows network settings** to review the profile of a network you trust, or choose **Start privately on this PC**. The private server uses loopback. When you select **Show in LAN browser**, Studio keeps the isolation preference from the last private profile you selected. Select **Private on this PC (isolated)** and then **Show in LAN browser** to use the signed server provider on a trusted LAN. LAN uses one trusted private IPv4 address and the first free UDP port from 27015 through 27019. If all five ports are busy or Windows cannot report their state, Studio gives the corresponding reason and offers the private start. The LAN server card keeps the browser instructions visible while you send teammate commands. Check browser visibility with **Find Servers → LAN → Refresh**. Use **Join Studio server** or **Copy join command** for a direct connection if the browser does not list the lobby.

For a match created with **New Game**, expand **My match · New Game**, select **Use current CS client**, then **Launch or reconnect**. Studio selects the open primary client or its configured executable. **Prepare my client…** lets you choose another installation. The first launch of the profile loads its local server dependencies. If CS is already running without them, close it when ready and launch the profile. With CS closed, Launch or reconnect starts the private Dust II match directly. A running client stays in its current match. Where the installed Dust II differs, the profile uses a separate map named `de_reflex_dust2`. Join T or CT, press **F9** and check the player ID and applied mode in Studio. **Disconnect profile** releases the Studio lease. The next ordinary CS launch uses its original game module. The profile keeps original binding files under `%LOCALAPPDATA%\ReflexCore\backups\cs16-listen-bindings\<SHA256>` for manual restoration with CS closed.

- H opens the local team menu.
- F9 switches your own living local player between Manual and Autopilot. J opens bot settings. The Sandboxie spectator is separate.
- The New Game profile runs the host autopilot. The Studio dedicated lobby provides the independent teammate, practice bots and Learning controls.
- Insert toggles assisted jumping while Space is held. Gun binds also buy reserve ammunition.
- Z buys a Desert Eagle, X buys an HE grenade, C buys armor and helmet, F buys an AWP, N buys a Scout, and V buys the team's AK-47 or M4A1.
- Keypad 1 enables local server cheats, 2 toggles reserve ammunition refill, 3 toggles personal noclip, 4 disables team balancing and 5 removes the team limit.
- Keypad 6 removes bots, 7 adds a CT bot, 8 sets a nine-minute round, and 9 restarts the round. Buy commands follow the game's normal purchase rules.

## Reproduce

The optional x86 server movement adapter requires a prepared lobby build with `pilot_movement_protocol = 1` and an exact `pilot_movement_sha256`. Both values absent selects the original AMXX-only path. A partial manifest, wrong file, digest mismatch or incompatible machine type blocks the new adapter before launch. The listen profile gets a separate directory for each AMXX and movement DLL combination. Keep the previous runtime, server DLLs and manifest together when rolling back. The preparation step uses the operator's installed game and local reference server.

ReflexVision keeps image detections separate from engine evidence. The installed YOLOX model returns person boxes without a Counter-Strike team label. The preview renders image detections locally. The architecture follows the separation between orchestration and application-specific execution in Microsoft UFO. Neither vision nor a language model participates in lobby movement or firing decisions. [YOLOX](https://github.com/Megvii-BaseDetection/YOLOX) Â· [Microsoft UFO](https://github.com/microsoft/UFO)

Run these individually with the lab free. ProbeClient and ProbeVision require a direct launch of the configured client, with no other game client open. The probe keeps the launch handle and closes only that process. Studio and the normal lobby UI still offer their existing Sandboxie launch path. During the client probe, the lobby asks this client to join CT. The server log must show the human and Reflex on CT and YaPB on T. The probe opens the actual H menu through the registered command, then calls its selection handler for the opposite-team item. Physical key presses are outside this probe. Run `tasks/Test-CS16ProbeOwnership.ps1` for the process-ownership check without starting a game.

~~~powershell
.\tools\ReflexCore-CS16Lobby.ps1 -ProbeClient
.\tools\ReflexCore-CS16Lobby.ps1 -ProbeVision
.\tools\ReflexCore-CS16Lobby.ps1 -ProbeRound
.\tools\ReflexCore-CS16Lobby.ps1 -UiSmoke
~~~

ProbeRound starts Reflex as T against YaPB on CT with a one-minute round clock. It requires an actual server result after round start. The stationary lab and its scripted route are separate tools.


## Current evidence and next milestone

The second client reached the loopback server while the existing client stayed open. The dedicated server logged a human on CT, Reflex on CT, and YaPB on T. Studio and the lobby passed their Windows UI smoke tests.

Two one-minute autonomous rounds ended with `Target_Saved` for CT. In the round with visit history, Reflex traveled more than 160 units and registered 97 patrol cell transitions. A cell can be counted more than once. The server recorded zero visible-enemy ticks, clip decrements, damage events and kills for Reflex. This establishes that the round ran and the actor moved, with first contact as the current blocker.

Keep this lobby and YaPB opponent as the acceptance entry point. Next, connect a local Dust II navigation graph to the Reflex actor, route from the actual spawn, and replan on stalled movement. Compare contact rate and time to first contact against this patrol on the same recorded starts. Log the first location with verified line of sight, then measure discharges, damage and survival in later trials. Keep the visual replay benchmark separate and add manually labeled active-play frames before estimating detector recall.

## Maintained lobby boundary

This workflow uses the owned local lobby. Shared Control input and ReflexVision observations remain independently supervised. Follow uses recorded leader positions and skips collision probes farther than 384 game units. Its short step fallback remains limited to 96 units. The AMX Mod X compiler validates the adapter source. Live follow and movement improvements require separate controlled matches. See [retained lobby experiments](BRANCH-AUDIT.md#reconciliation-against-cb8081e).

## Actor lifecycle qualification

The current lobby clears life-scoped navigation, trail and purchase state at join and owned live spawn. It keeps map-scoped patrol memory. The isolated loopback round probe confirmed team assignments and actor displacement after this port. See [branch reconciliation](BRANCH-AUDIT.md#lobby-closeout-qualification) for the trial limits and retained experiments.
## Local player acceptance on the staged listen server

On the Windows Dust II fixture, the original command hook received 406 forward requests for the opted-in Terrorist player. The engine reported zero speed and the player stayed at spawn. With the server movement adapter installed, a real F9 in the foreground game window activated userid 1. Its sampled position moved 64 units and its speed reached 180 units/s. The next F9 released the player. A physical-key input test then held W and observed 169 units of movement in manual mode.

The test used AMXX image `423f0393d9fe2fa7824600c90408c245b660bffa884c4d929c55b1a4889d37ac` and Metamod adapter `d3b40292694b160bd30e46090244494f769ff7338830b7093b8d7e4f7613d113`. A fixture supplied the Studio lease and started the prepared map. This result covers the game input and movement path. Desktop attachment, the separate teammate, team changes and installation require their own checks.


### Desktop and ordinary-round readback

The separate local-practice desktop preview at `e8f9462` opened the CS page directly. Its prepared client used `de_reflex_dust2`. Two foreground F9 presses switched CT player 1 from Manual to Autopilot active and back. The engine reported 54 applied commands, 64.4 units of movement under control and 58.0 units under a subsequent manual W. An already-running prepared client was checked separately. The default installation retains the independently released Learning controls from PR #75. A dedicated-server test reached T player 1 and teammate 2 before an initial round restart. It did not establish simultaneous movement and manual release in that configuration.

A separate normal-round probe used one local T actor against standard YaPB on the same Dust II map, with Vision off. The historical controller planted once and YaPB defused. The first candidate moved 24 units 349 ms after freeze, then accumulated 80.1 seconds stationary before the time limit. A diagnostic with the same candidate retained 34 identical actor poses over 18.0 seconds at (176, -96, 52), while the goal still reported `approach_site`. Each successful call to the route planner had reset the failure count independently of the actor's movement.

The draft controller also checks consecutive site movement requests against the player's horizontal displacement. Four seconds without 24 units of progress sends the failed site through the existing alternate-site recovery. A goal change, interruption or sufficient displacement restarts the sampling interval. One further normal round from the same spawn traversed the earlier obstruction, planted, and entered `watch_visible_lane`; YaPB defused. No sampled status recorded a site switch in that round. Crossing the location does not establish that the new fallback caused it. No arm recorded attributed damage or kills. The round probe's damage criterion remains open. These observations cover neither an ordinary win rate nor a trained policy.

In that last round, 40 of the 41 `watch_visible_lane` samples had the same pose and yaw, from 40.483 to 61.549 seconds into the probe. The game acknowledged the plant and subsequent defuse. The trace did not record the defuser's visibility from the teammate's position.

| Candidate behavior | Implemented check | Remaining in-game demonstration |
|---|---|---|
| Watch an approach after losing sight of an opponent | For the existing 1.2-second last-seen interval, favor a clear mapped lane within 45 degrees of the observed bearing. When the evidence expires, use the ordinary lane selection. Check sight from the actual eye before holding a lane. | Show the selected lane and yaw after visible contact disappears, as the observation expires, and in a matched round without contact. Record positions and the actual round outcome. |
| Pick up dropped C4 on a ledge | Test the weaponbox center or origin in the actor's current field of view. Derive a separate standing-hull target. A jump requires clear space above and across, a walkable landing 18–43 units above the start, and a landing height within 8 units of the intended target. | Record a visible box pickup credited to the actor by the engine. With an obstructed or incorrectly elevated landing, record the refused jump and subsequent action. |

Both changes passed the AMX Mod X 1.10.0.5488 compiler. Their effect on ordinary matches and the crate pickup remain unverified.

## Windows CS 1.6 Add-on

The separate add-on installer creates a managed practice copy of Valve HLDS for Windows Preview 4. See the [download and quick setup](CS16-QUICK-START.md).

1. Install the matching ReflexCore Windows package and have Counter-Strike 1.6 installed on this PC.
2. Open **CS 1.6 Add-on Setup**, choose the Counter-Strike 1.6 folder, and click **Install add-on**. Setup finds ReflexCore and prepares the practice server automatically.
3. Use **Advanced options** to select a portable Studio folder, change the practice destination, or reuse an existing compatible HLDS server.
4. Open Studio → **CS 1.6 & Control** → **Start local teammate** → **Join Studio server**. Use that Join button if your game's main menu ignores F8. Your current match stays open until you confirm any required restart.
5. To observe, select **Start Dev test** beside **Start local teammate**. Studio starts or reuses the private server. If you play through Steam, open CS yourself, select **Copy join command**, paste the command into the CS console, and choose T or CT. Studio continues once it verifies your player and the ReflexCore teammate. With an independently qualified spectator client, Studio launches Sandboxie, verifies the ReflexCore camera, opens detached ReflexVision, and restores the verified windows. If the spectator is unavailable, you can keep playing in the ordinary client. Player control connects for the ordinary client. Use your existing F9 binding to toggle autopilot.

Waiting for team selection does not use the camera timeout. Studio matches the reported spectator port and teammate userid against current match evidence before opening the preview. If the spectator is connected but its camera request expires, choose **Retry spectator camera**. Studio verifies the same spectator and current teammate before renewing the request. If the detached preview closes or fails, click **Reopen Dev preview** to retry capture for the verified spectator while keeping the match and player connection. Close an existing manual Vision preview before retrying. If the owned spectator is still open after Stop, confirm Quit in the game or restart Dev test on the same lobby. Full live acceptance of the revised sequence requires a compatible ordinary client and Sandboxie.

<details>
<summary>Prepare an HLDS folder manually for Advanced setup</summary>

Download [Valve SteamCMD](https://developer.valvesoftware.com/wiki/SteamCMD) and extract it to a new folder. Run this command from that folder. App 90 can require a second pass to fetch the shared depots. The resulting server folder should contain `hlds.exe`, `cstrike/dlls/mp.dll` and `cstrike/maps/de_dust2.bsp`.

```powershell
.\steamcmd.exe +force_install_dir "C:\Games\Reflex Valve HLDS" +login anonymous +app_set_config 90 mod cstrike +app_update 90 validate +quit
```

</details>

Keep the setup EXE for inspection, repair, rollback and uninstall. Use the same managed destination for repair. Setup keeps original files in the Valve source and client folders. It removes its unchanged files on uninstall and preserves generated or changed files. **Choose client and install keys** is a separate action with its existing backup flow. [Dependency inventory](CS16-INTEGRATION-DEPENDENCIES.md).

**Save layout**, **Restore layout** and **Reset layout** apply to the verified Dev test windows. **Stop Dev test** stops its preview and requests a normal close for the game windows it launched and can still identify. The spectator must still match its previously observed process, local port and active session. If any of those checks fail, close the spectator yourself. Studio releases the player connection established by that test when it is still current. Use **Disconnect Reflex** for a player connection you opened separately. Confirm Quit if the client prompts. A private Studio server started by Dev test stops with that test. A previously started Studio server stays open.

In **Autoplay · F9 player control**, the Studio lobby connection identifies the verified player, team when available, and lobby. **Connected · Manual** means F9 can be requested in the client. The pending state waits for the game's first movement acknowledgement, and **Autopilot active** requires that acknowledgement for the current player and life. Active control comes from the local game controller. The teammate's orders are shown with the teammate controls. Press F9 or move to return to manual control.

Sandboxie Plus is optional. **Start local teammate** and **Join Studio server** use the ordinary client. In **Start Dev test**, Sandboxie is required only when opening the spectator after the ordinary player has joined a team. If Sandboxie is unavailable, the ordinary match and player-control connection can continue.

If the initial ordinary-client launch fails, Studio keeps the same Dev test open and shows the reason and the private server address. Join that address in the ordinary client and choose T or CT. Once the service verifies the player and teammate, the spectator step continues automatically.
