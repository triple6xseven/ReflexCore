# Local team play on Dust II

In **CS 1.6 & Control**, choose **Private on this PC** or opt into **Show in LAN browser** on a trusted local network. Choose **Start local teammate**. Wait for **Server running**, check the displayed address, then choose **Join Studio server**. During startup, **Start local teammate** stays disabled. Use **Cancel startup** to abandon the request or **Stop local server** once it is running. If LAN admission fails, **Start privately on this PC** starts a loopback lobby. A loopback server can be joined directly on this PC. LAN browser discovery requires an eligible private network and a client that receives its discovery replies. **Launch Sandboxie spectator** starts a separate client using the installed Sandboxie Plus DefaultBox.

To save a running server in the CS browser without using the console, click **Copy server address**. In CS, open **Find Servers → Favorites → Add a server**, paste the address and choose **Add this address to favorites**. Select the server and connect. The private address works only on this PC. A LAN address or port can change on restart. For the console, use **Copy join command**.

Join T or CT. The first local player to choose a team gets a ReflexCore teammate and, when the other team is empty and a slot is free, a YaPB opponent. Press **H** for **Follow me**, **Regroup**, **Hold / Cover**, **Play Objective**, team selection and spectator controls. The menu shows occupied and free slots. The active aim profile appears in the title and beside the selected item. The owner can change Normal or Precision while spectating. **J** opens bot settings with separate **Add T bot** and **Add CT bot** actions. Difficulty sets the default for new opponents and preserves the players already connected.

Reflex runs as a server-side fake client. Its native game adapter uses the local Dust II routes and observable in-game evidence. After a plant, a CT that has no sighting of the charge searches the site with the shorter estimated reachable route. Once it sees the planted C4, it remembers the observed position for that life. When T has no visible mapped approach after a plant, it checks open local sectors from reachable positions and prefers cover behind the primary view. See [playable teammate](CS16-PLAYABLE-TEAMMATE.md) for the independently exercised scenarios. YaPB supplies the separate comparison opponent. The prepared server binds the local map, module, routes and [YaPB release](https://github.com/yapb/yapb/releases/tag/4.4.957) to their deployment identities. Stop the session from Studio.

## Manual aim practice

Press **J** for practice controls. **1** restarts the round and **2** starts or stops aim practice. With the drill running, **3** switches between **Hold** (the default) and **Automatic**. In Hold, **4** requests one shot within the next two seconds. A current visible practice target must meet the selected profile's normal firing rules. The game consumes the request when it records a magazine decrease, or reports expiry after two seconds. **5** changes the turn rate for visible drill targets only. These overrides end with the drill.

**Normal** turns faster toward a visible target and can fire at an exposed body. It permits up to 4.5 degrees of angular error and requires speed below 84 game units per second. At short range it can fire a two-shot rifle burst. **Precision** waits for a visible head, speed below 32 units per second and less than 1.8 degrees of error. It spaces shots at least 0.30 seconds apart. A partially covered target can therefore remain tracked without a Precision shot.

**J → Teammate bunny hop** opts the separate teammate into ground jumps during travel. It starts off and pauses during combat, holds and objective interactions. The normal player Space/Insert controls are independent. Practice and hop rounds are excluded from approach collection.

**H → 9 → 7** cycles the team menu through Pink, Violet, Gradient, Glitter and the native Classic presentation. The choice keeps the same page open and applies to this client until it disconnects. The RGB styles use a shadowed HUD with the same numbered keys. Gradient changes hue over time. **0** closes the menu. If a custom HUD hides the text, open **J → More → Use classic H menu**.

In the private Studio lobby, the teammate owner selects **H → More → Start aim practice**. At a T or CT spawn the drill places up to seven stationary opponents around the live Reflex actor. Away from spawn the menu displays a pending request that can be cancelled. Actual capacity and current player-hull clearance can reduce the count. The in-game message reports how many targets were placed. Normal weapon, health, damage and kill events apply to these targets.

The Studio server gives its living teammate owner and Reflex one HE grenade, two flashbangs and one smoke grenade, with a refill on the one-second supply tick. Stock spectator auto-kick is disabled on this server. Buying is requested for 99 minutes in normal buy zones. The server requests 99-minute rounds, which the installed GameDLL can clamp. Plants, defusals and team wins can end a round earlier.

Select **Stop aim practice** to release the practice slots. The active drill also ends at round end or when its operator or actor disconnects. Approach collection resumes in the next ordinary round. Use free-moving opponents separately to assess decisions during normal play.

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

The Windows desktop preview at `e8f9462` opened a private Dust II match from Studio. A game-window F9 applied 54 movement commands to the CT host and the engine reported 64.4 units of displacement. The second F9 released the player. A manual W press moved the same life 58.0 units. Studio displayed the player ID and release reason. This checks the listen host on the separately labeled shortcut.

The dedicated lobby has a separate adapter check. An earlier run printed the movement plugin as running in Metamod while the 64-bit PowerShell service rejected its 32-bit module inventory. The service now uses the same cross-bitness reader as Studio for both the server adapter and spectator detection. It still verifies the exact module path and disk digest before declaring the server ready.

On the Windows candidate at `8fe9e92`, Studio attached to an already-running prepared Dust II listen match. The CT host selected through Studio (player 1) moved 88.1 engine units under F9, with 68 applied movement commands. A second F9 returned control and a manual W press moved the same player 44.7 units. Studio showed both transitions. This run started the prepared map on the command line. The New Game menu, separate dedicated teammate, LAN browser and Sandboxie require their own checks. The shipping desktop Learning build uses the earlier F9 binding.

In a private Windows dedicated match on candidate `648b409`, the service observed the current configuration receipt, both server plugins and the bound endpoint. In round 1 the foreground game received F9 for Terrorist player 1. The engine recorded 94 applied movement commands, 96.4 units of player displacement and 36.7 units of independent movement by teammate 2. The next F9 returned control and a manual W press moved the same life 120.3 units. Learning stayed Off with the same request identity. Disconnect also returned an engine acknowledgement and a subsequent F9 left the player in Manual. This fixture exercised game input and the service. Desktop launch, connection to an existing listen game and LAN browser discovery have separate acceptance records.

The actor attempts a team rifle purchase in a buy zone and checks the inventory before reporting success. The lobby refills wallets to $16,000 once a second. The independent practice adapter does the same during authorized test runs.

**Choose client and install keys…** accepts the primary client's `hl.exe`. The launcher installs `reflexcore-lobby.cfg` and adds one line to `userconfig.cfg`. Close CS before restoring controls. The original copies are beside the affected files as `<name>.reflex-<SHA256>.bak`. Restore the copies from the installation you want to undo, including `config.cfg`. For a newly created `userconfig.cfg`, remove the `exec reflexcore-lobby.cfg` line.

**Join Studio server** launches the configured client or offers a choice for the ordinary game already open. The join controls show the request and its result separately from the server and teammate status. For Steam, choose **Leave current match and join** when ready. An open custom client with the keys already installed can join immediately by pressing **F8**. Choose **Restart CS and join** to relaunch that same client with the server address instead, including when its keys were just installed. Confirm Quit in CS if prompted. Studio checks the client's UDP port against the fresh server player record before reporting a verified join. **Connect Reflex to CS 1.6** then enables F9 for that player.

**Copy join command** copies the current session's confirmed address, including the actual LAN port. During startup it waits for that session. When stopped it offers to start a server first. If Windows classifies the connection as Public, Studio shows the reason under **Studio local server**. Use **Windows network settings** to review the profile of a network you trust, or choose **Start privately on this PC**. The private server uses loopback. LAN uses one trusted private IPv4 address and the first free UDP port from 27015 through 27019. If all five ports are busy or Windows cannot report their state, Studio gives the corresponding reason and offers the private start. The LAN server card keeps the browser instructions visible while you send teammate commands. Check browser visibility with **Find Servers → LAN → Refresh**. Use **Join Studio server** or **Copy join command** for a direct connection if the browser does not list the lobby.

For a match created with **New Game**, expand **My match · New Game**, select **Use current CS client**, then **Launch or reconnect**. Studio selects the open primary client or its configured executable. **Prepare my client…** lets you choose another installation. The first launch of the profile loads its local server dependencies. If CS is already running without them, close it when ready and launch the profile. With CS closed, Launch or reconnect starts the private Dust II match directly. A running client stays in its current match. Where the installed Dust II differs, the profile uses a separate map named `de_reflex_dust2`. Join T or CT, press **F9** and check the player ID and applied mode in Studio. **Disconnect profile** releases the Studio lease. The next ordinary CS launch uses its original game module. The profile keeps original binding files under `%LOCALAPPDATA%\ReflexCore\backups\cs16-listen-bindings\<SHA256>` for manual restoration with CS closed.

- H opens the local team menu.
- F9 switches your own living local player between Manual and Autopilot. J opens bot settings. The Sandboxie spectator is separate.
- The New Game profile runs the host autopilot. The Studio dedicated lobby provides the independent teammate, practice bots and Learning controls.
- Insert toggles assisted jumping while Space is held. Gun binds also buy reserve ammunition.
- Z buys a Desert Eagle, X buys an HE grenade, C buys armor and helmet, F buys an AWP, N buys a Scout, and V buys the team's AK-47 or M4A1.
- Keypad 1 enables local server cheats, 2 toggles reserve ammunition refill, 3 toggles personal noclip, 4 disables team balancing and 5 removes the team limit.
- Keypad 6 removes bots, 7 adds a CT bot, 8 requests a 99-minute round within the GameDLL limit, and 9 restarts the round. Buy commands follow the game's normal purchase zones.

## Dust II rotations and bomb interaction

Reflex prices reachable routes when choosing its initial site. An explicit Follow or Regroup order shares a grounded rendezvous point and then updates it from visible teammate observations. The surveyed catwalk connector is available only on the matching Dust II BSP. The teammate jumps onto the short railing, checks landing, and descends onto the crate and toward lower tunnels. The path remains subject to live standing-hull checks and ordinary movement.

A plant event starts a timer and invalidates the opening route. Once Reflex sees C4, it reads the engine deadline, computes the time needed to reach a Use position, and waits for an engine acknowledgement before reporting a defuse. It attempts to leave the blast area when it lacks time. Studio shows the available countdown and the most recent verified event. A defending Terrorist selects visible lanes from reachable positions and can check a secondary lane.

The catwalk geometry can be checked without running a match using `py -3 tests/cs16_short_tunnel.py <path-to-owned-de_dust2.bsp>`. A moving CT, a successful engine defuse and ordinary LAN discovery require live verification on the installed client.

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
