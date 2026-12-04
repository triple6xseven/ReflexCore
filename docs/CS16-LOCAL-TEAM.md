# Local team play on Dust II

In **CS 1.6 & Control**, choose **Private on this PC** or opt into **Show in LAN browser** on a trusted local network. Choose **Start local teammate**. Wait for **Server running**, check the displayed address, then choose **Join Studio server**. During startup, **Start local teammate** stays disabled. Use **Cancel startup** to abandon the request or **Stop local server** once it is running. If LAN admission fails, **Start privately on this PC** starts a loopback lobby. A loopback server can be joined directly on this PC. LAN browser discovery requires an eligible private network and a client that receives its discovery replies. **Launch Sandboxie spectator** starts a separate client using the installed Sandboxie Plus DefaultBox.

Join T or CT. The first local player to choose a team gets a ReflexCore teammate and, when the other team is empty and a slot is free, a YaPB opponent. Press **H** for **Follow me**, **Regroup**, **Hold / Cover**, **Play Objective**, team selection and spectator controls. The menu shows occupied and free slots. The active aim profile appears in the title and beside the selected item. The owner can change Normal or Precision while spectating. **J** opens bot settings with separate **Add T bot** and **Add CT bot** actions. Difficulty sets the default for new opponents and preserves the players already connected.

Reflex runs as a server-side fake client. Its native game adapter uses the local Dust II routes and observable in-game evidence. See [playable teammate](CS16-PLAYABLE-TEAMMATE.md) for the independently exercised scenarios. YaPB supplies the separate comparison opponent. The prepared server binds the local map, module, routes and [YaPB release](https://github.com/yapb/yapb/releases/tag/4.4.957) to their deployment identities. Stop the session from Studio.

## Manual aim practice

In the private Studio lobby, the teammate owner selects **H → More → Start aim practice**. At a T or CT spawn the drill places up to seven stationary opponents around the live Reflex actor. Away from spawn the menu displays a pending request that can be cancelled. Actual capacity and current player-hull clearance can reduce the count. The in-game message reports how many targets were placed. Normal weapon, health, damage and kill events apply to these targets.

An alive operator receives the game's HE, flash and smoke grenades with replenishment during this preset. Select **Stop aim practice** to release the practice slots and end the refill. The active drill also ends at round end or when its operator or actor disconnects. Approach collection resumes in the next ordinary round. Use free-moving opponents separately to assess decisions during normal play.

To check the installed build, start the preset once with Reflex on each side. Compare the menu count against the connected players. Throw each grenade and check the actual inventory. Switch aim profiles from Spectator, observe one target death, stop the drill, then confirm ordinary players and pre-existing bots are still present. Record the module identity and the result of each action. Compilation covers the Pawn interfaces; this manual check requires the owned game.

## Play as your own character

Choose **Connect Reflex to CS 1.6** when you are already playing on the Studio server.
Studio checks the selected game's Windows process and UDP endpoint against the current
match and shows the confirmed player number. If the selected client needs updated F9 keys,
Studio saves a backup and asks you to restart CS and rejoin when ready.
**Disconnect Reflex** requests manual control
for that same player. If you have a separate local match open while a Studio server is
running, select **Use my New Game** when prompted.

For your own **New Game**, use **Connect Reflex to CS 1.6**. Studio identifies the primary client separately from the Sandboxie spectator. An already prepared client can stay open. A client started without the server module needs one restart. Check the map name Studio displays. Where the original Dust II differs from the reference map, the prepared map is named `de_reflex_dust2`. **Disconnect Reflex** releases the profile and leaves CS open.

In the Studio lobby, join T or CT and press **F9** while alive. Wait for **Autopilot active**, then press **F9** again for **Manual**. **Disconnect Reflex from my player** disables F9 for that Studio server until you reconnect it. Teammate orders use **H**. To collect eligible approaches, choose **Observe** or **Learn** and check the mode acknowledged under **Learning**. Fitting has a separate admission.

The server-side AMXX plugin associates player control with the local player's userid and life. A small Metamod movement adapter applies the selected commands during the server's movement step. The separate teammate is a different game entity. ReflexVision captures the selected window for preview and image detection. A vision box alone provides no team identification.

## Keys

The Windows desktop preview at `e8f9462` opened a private Dust II match from Studio. A game-window F9 applied 54 movement commands to the CT host and the engine reported 64.4 units of displacement. The second F9 released the player. A manual W press moved the same life 58.0 units. Studio displayed the player ID and release reason. This checks the listen host on the separately labeled shortcut.

The dedicated lobby has a separate adapter check. An earlier run printed the movement plugin as running in Metamod while the 64-bit PowerShell service rejected its 32-bit module inventory. The service now uses the same cross-bitness reader as Studio for both the server adapter and spectator detection. It still verifies the exact module path and disk digest before declaring the server ready.

On the Windows candidate at `8fe9e92`, Studio attached to an already-running prepared Dust II listen match. The CT host selected through Studio (player 1) moved 88.1 engine units under F9, with 68 applied movement commands. A second F9 returned control and a manual W press moved the same player 44.7 units. Studio showed both transitions. This run started the prepared map on the command line. The New Game menu, separate dedicated teammate, LAN browser and Sandboxie require their own checks. The shipping desktop Learning build uses the earlier F9 binding.

In a private Windows dedicated match on candidate `648b409`, the service observed the current configuration receipt, both server plugins and the bound endpoint. In round 1 the foreground game received F9 for Terrorist player 1. The engine recorded 94 applied movement commands, 96.4 units of player displacement and 36.7 units of independent movement by teammate 2. The next F9 returned control and a manual W press moved the same life 120.3 units. Learning stayed Off with the same request identity. Disconnect also returned an engine acknowledgement and a subsequent F9 left the player in Manual. This fixture exercised game input and the service. Desktop launch, connection to an existing listen game and LAN browser discovery have separate acceptance records.

The actor attempts a team rifle purchase in a buy zone and checks the inventory before reporting success. The lobby refills wallets to $16,000 once a second. The independent practice adapter does the same during authorized test runs.

**Choose client and install keys…** accepts the primary client's `hl.exe`. The launcher installs `reflexcore-lobby.cfg` and adds one line to `userconfig.cfg`. Close CS before restoring controls. The original copies are beside the affected files as `<name>.reflex-<SHA256>.bak`. Restore the copies from the installation you want to undo, including `config.cfg`. For a newly created `userconfig.cfg`, remove the `exec reflexcore-lobby.cfg` line.

**Connect Reflex to CS 1.6** identifies an ordinary client that was already open. When its UDP port matches the current server's fresh player record, Studio reports the connected userid. An open Steam client in another match receives an explicit **Join this Studio server** choice. Other clients use **F8** to join the displayed endpoint. Restart the client once if Studio has just installed its bindings.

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
