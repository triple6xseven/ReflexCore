# Local CS 1.6 teammate

The local HLDS plugin owns one independent fake client. The human retains their own game client. The Studio service owns and supervises the local server. Legacy editor and gameplay fixtures are separate diagnostic entry points.

## Acceptance boundaries

Use the pinned YaPB 4.4.957 opponent on the installed Dust II BSP. Preserve configured weapons, armor and engine timers in comparisons. Log real shots, actual hit location, damage, death and bomb events separately. A short control probe must observe movement and contact with independently attributed damage. A full qualification additionally requires both sites, CT defusal, followed and interrupted orders, side changes and two-client capture. Two successive rounds with zero damage do not qualify combat. For the Precision pilot, freeze ten independent eligible stationary rifle exposures and report first-shot head-hit rates over all ten. Do not mix moving or occluded exposures into that denominator. Record those separately as refusal and safety checks.

Follow tests use the current reachable teammate anchor across corners and spawns, including a start over 384 units away. Rejoin must work after ground contact resumes. A noclip or disconnected leader cannot supply an airborne steering target. Movement uses a monotonic simulation interval capped at 50 ms, with decision work on a slower cadence. A dead or replaced actor stops dispensing movement or firing.

The first live baseline was one isolated ProbeRound with the archived main source at 68d96a96f2b6409012070d4a50db0cc522b479c8, the existing HLDS and the same pinned YaPB distribution. The v1.0 plugin produced three verified damage events with no kills and lost the round. The first 1.1 development probe moved more than 160 units but ended with zero attributed damage and no kills. Two following headless iterations also ended without attributed damage. The third began tracking a currently visible damage source and recorded three contact samples with zero rounds executed. A separate windowed game probe confirmed H-menu orders, team reassignment and rifle purchase. These runs used varied opponent weapons and are not a paired improvement claim.

A probe on the first draft revision recorded three rifle clip decrements in a round with zero attributed damage. A follow-up restored the engine's spawn-angle handoff and counted contact, ready and attack ticks separately. Its first measured round had no qualifying contact and no attributed damage. The next combat gate is a repeatable visible exposure through the existing offline fixture. The abbreviated ProbeRound bomb timer cannot qualify normal play.

The two-client fixture uses a private loopback server and reserved client ports 27165 and 27166 configured before connecting. Probe mode 2 assigns its identified test spectator without changing normal lobby behavior. Two real windowed clients connected, including Sandboxie, and the engine confirmed the spectator. The last 6.5-second run retained direct-client foreground focus and captured 93 non-duplicate sequence numbers from the Sandboxie window at 14.31 FPS on a 15 FPS cap. The window had 13 distinct sampled frame checksums. Capture-to-reader age was 43.69 ms p50 and 57.22 ms p95. The game still showed its team menu over the spectator feed. Clean spectator presentation, game load, and the ten-minute acceptance remain open. The isolated plugin SHA-256 was 1fdbf03a5e159a1abee0440cc6143a650de5f5a1da76cceda3332a6252214390.

## Implementation and evidence

The resumed controlled panel ran two paired Normal exposures against the archived main and two Precision exposures in the original lab map. Both actors used the same engine, AK-47, 160-unit spacing and an unarmored, stationary opponent. The fixture waited for engine round start and settled the passive target. Main recorded two damaging attacks and two rounds expended per exposure. The repaired Normal profile recorded three of each. Precision recorded one expended round, one verified first head hit and one damage event in each exposure. This is a narrow positive sample, with no armored, moving or occluded Precision denominator.

The repaired actor separates current enemy visibility from shot eligibility, including head-only aiming in Precision. It reads the same owned active weapon entity before and after the engine tick. The old player-state accessor had undercounted the last shot when the round ended. The independent hit and damage logs remain distinct from contact, aim refusal and requested fire.

In the full-timer Dust II probe against pinned YaPB, the normal profile moved more than 160 units and independently logged two damaging attacks. CT won the round. The server reported its existing settings of a 5-minute round and 45-second bomb timer. No plant or defuse was verified in that round. The earlier 210-second run reached contact but did not wait for a terminal round. The full probe is `-ProbeNormalRound` on a disposable owned server.

A separate objective fixture started after round freeze and placed the candidate near each of the two verified BSP plant goals. The game reported one real candidate plant at each location, 4.37 and 4.48 seconds from placement. A separate CT fixture used an ordinary plant by the owned opponent, then gave the candidate a visible planted bomb. The game log independently attributed one defuse to ReflexCore with an actual kit. These checks cover objective execution at the site. They do not measure navigation from a distant spawn, recovery of dropped C4 or post-plant defense.

The Studio lifecycle fixture started and stopped the exact prebuilt server module twice through the actual Play page. Both startups bound port 27164 on loopback with distinct HLDS processes. The game acknowledged Observe. The two-client fixture separately used the normal game menu to clear the overlay on a real Sandboxie spectator. The selected-window result contained 93 frames in 6.5 seconds at a 15 FPS ceiling, with 14.29 actual FPS and reader age of 32.56 ms p50 and 45.30 ms p95. The other client held foreground for the full sample. Detection was off. The output showed ongoing first-person spectator play. Combined GPU load and a detector-on comparison were outside this sample.

The prepared local build binds the existing server executable, Dust II BSP, AMXX binary and four precomputed route files to the deployment manifest. A mismatch fails startup. When started with the prepared manifest, the inline launcher needs no Python, compiler or download. Open **CS 1.6 & Control**, start the private lobby under **Studio local server**, then choose **Join Studio server**. Join a team and use **H** for commands.

The current navigation graph is a bounded union of four BSP-validated corridors from T and CT spawns. Active paths are found from the live actor position to a current reachable goal. Hull and floor checks guard attachments and waypoint progress. Temporarily blocked edges are penalized, with conservative failure when no path can be attached. A model or experience score cannot legalize an edge.

Target observations use engine hit traces, distance, finite view angles, expiry and player generation. Target evidence is separate from movement intents. Precision accepts only traces through a verified animated head hitgroup. No origin offset alone establishes a head target. Objective state uses the engine's plant, defuse, drop, pickup and terminal events. Planted location is learned from local observation, not route ordinal. Opponent position and damage logs are evaluator evidence.

The archived Offline Practice window remains a diagnostic fixture entry point. The regular teammate path uses the inline Studio workspace. Shared Control is an explicit advanced action with separate input ownership. The previous screenshot showed its independent floating HUD above the shell. The separate Offline Practice image mentioned in the brief was unavailable in this task's attachment set.

The WPF candidate compiled and passed the existing live Studio smoke. The Play page was rendered in a separate actual WPF window at 1230Ãƒâ€”790 and 96 DPI. That presentation check used an isolated project and did not update the installed Studio or qualify every layout, input or service transition.

## Reviewed mechanisms

- AMX Mod X CSX forwards and FakeMeta engine traces supply evidence and control hooks. The project uses shipped headers and the existing server installation. No upstream implementation was copied. [Pinned CSX API](https://github.com/alliedmodders/amxmodx/blob/edfa842d75d261bce362d40642a8c9731f75529e/plugins/include/csx.inc)
- YaPB 4.4.957 remains the comparison opponent. The teammate independently integrates acceleration-limited angles, contact hysteresis and weapon release. YaPB source is not incorporated. [YaPB](https://github.com/yapb/yapb)
- ReGameDLL_CS supplies a mechanics reference for objective lifecycle. The game DLL was not replaced. [Pinned mechanics source](https://github.com/rehlds/ReGameDLL_CS/tree/1f16a7f25c14225931f8df1abc51f68d18ded839)
- The existing graph is retained. Corridor reattachment and local recovery use independent code. No Recast/Detour source was incorporated. [Recast/Detour](https://github.com/recastnavigation/recastnavigation/tree/9f4ce64458dfae86e1239c525ddc219c4e9e06f1)

## First-play regression candidate

On the owned Windows fixture, Studio started an owned loopback listener on port 27164 and launched a direct GoldSrc client and a separate Sandboxie client. The test used the existing tagged initial team assignment to enter the fixture match. The game acknowledged Learn before the fit threshold, then Precision, Normal and Off. Stop and restart yielded distinct owned server processes. An A2S_INFO query to the installed loopback address returned the actual lobby name. A loopback-only server does not receive LAN broadcast discovery requests. Studio provides direct launch plus a copyable command for an already open client and keeps the original private bind.

The installed controller used a rolling idle yaw target created from its current yaw plus 10 degrees. A matched CT test at Dust II site A with no immediate contact reproduced 467.7 degrees of accumulated yaw travel in five seconds at the same position. The candidate selected cover and measured zero degrees over the same interval. The test used one run per arm. Sampled server private memory was 115.09 MiB and 113.41 MiB. Server CPU was 1.359 s and 1.266 s for the two complete fixture runs. The comparison does not characterize play in a live attack at the site.

Normal engagement separates a 45 ms native sight pass from movement and tactical decisions. Contact uses a finite field of view and real hit traces. Own damage can request a bounded investigation without giving the actor a hidden position. Current contact, a fixed objective look, a bounded investigation, movement heading and idle stabilization have explicit precedence. The older teammate's bounded leader trail now supplies a hull-checked rejoin fallback. Idle leaders no longer block a regular round from selecting the current objective. The Precision and Normal choices in the H menu explicitly acknowledge the applied profile. Precision requires a verified visible head trace and can try a legal reposition if no head trace is available.

A limited 160-unit moving-target diagnostic compared the archived controller, installed controller and candidate. The archived runs damaged the target in 53 and 69 ms in the initial setup, before the target displaced 8 units. One installed trial recorded damage at 517 ms. Two candidate trials recorded damage at 518 and 546 ms. The latter three recorded three attributed damage events each and about 28 units of target displacement. The anchored setup joins weapon readiness, target exposure and scheduler latency. These figures do not qualify a combat speed improvement. A remaining test harness arm was misnamed and did not execute. The product smoke recorded two retained v2 approaches but no damage, kills or plants. A separate balanced six-trial panel waited for the rifle to be equipped before exposure and omitted the extra equip command. The archived runs first damaged the target at 52 and 70 ms. The installed runs took 232 and 266 ms, and the candidate took 67 and 99 ms. Every trial produced real damage and a terminal target death. The small panel distinguishes already-equipped engagement from the initial equip path. It does not characterize sustained tracking because the fastest kills occurred before eight units of target displacement.

The subsequent normal Dust II run used the installed five-minute round and 45-second C4 settings against pinned YaPB. The candidate exceeded 160 units of displacement, logged five attributed damage events and one kill. Terrorists won 44 seconds after Round_Start. No plant occurred. The owned run took 58.31 seconds including setup and teardown. The exact module SHA-256 was 6319ee18f9bf2524c0aba3a6dec213a25af894ce41db531cca1a8a6fc435f7cf. A single terminal round does not qualify every scenario.

The final staged first-play check used module 85307a0d9c487eb3541bdcdc4ddd8f1164a4c3864d9b7ac26f82327a33f15ae. It confirmed three actual title-bar drags of the Sandboxie window, a resize request, minimize and restore at one desktop geometry. It did not reproduce a pointer trap. There is no demonstrated cause for the intermittent trap yet. A separate WGC consumer read 20 distinct frames of the detached window with Studio minimized and the primary game window in the foreground. OBS itself was not run. The server acknowledged both aim profiles from Studio. The physical H-menu Precision selection did not produce an acknowledgement within the fixture deadline. A teardown call raced with a closing test client and reported access denied. A subsequent process read confirmed that the owned test session had exited.

The qualified ReflexVision split was published and installed separately. A desktop-started Studio subsequently loaded and stopped the unchanged production loopback server and its previous module. Full scenario combat, rear-contact recovery, native H-menu switching and the learning campaign still gate a gameplay module rollout.

## Desktop demo checklist

Use the player-control candidate with a compatible Studio, server module and
client bindings. Record the Studio revision, module hash and displayed
address. The game must acknowledge each step in the same round. Repeat
the first steps with the game already open.

1. Launch **ReflexCore** from the desktop and open **CS 1.6 & Control**.
   Choose **Private on this PC**, **Start local teammate**, then **Join Studio
   server**. For an open Steam game, confirm **Leave current match and join**
   when ready. Join T or CT in the primary window. Record the player
   number shown beside **Manual**. Open **H** and put the independent
   teammate on your side or the opposite side.
2. With the primary game window in the foreground, press **F9** and release
   the keyboard. Check **Autopilot active**, its player number, movement in
   the primary view, and the separate teammate in the spectator view. Press
   **F9** a second time and check **Manual** before taking a step yourself.
   Death, a team change and a new life require fresh consent.
3. Use **Follow me** and go around a corner. Watch whether the teammate
   rejoins at a reachable point. Record what actually happens. Choose
   **Observe** under **Learning**. Look for its checkmark, the game's
   acknowledgement and a subsequent change in the current match counters.
   Select **Off** to end collection. See [Learning](CS16-LEARNING.md#operating-modes).
4. Choose **Connect Reflex to CS 1.6** under **My player · F9 control**.
   When the selected game is already on the Studio server, Studio checks
   its process, UDP port and current player number before enabling F9 there.
   If Studio cannot verify that connection and you are hosting your own match,
   choose **Use my New Game**. An open client stays in its current match.
   If its server module is missing, choose **Restart CS with profile…** when
   ready to end the match. Studio asks for confirmation before requesting
   a normal game exit. With CS closed, Connect opens the prepared private
   Dust II match. Join T or CT and check the host's player number and both
   F9 transitions. **Disconnect Reflex** releases the listen connection.
   In the dedicated lobby, **Disconnect Reflex from my player** releases F9,
   and **Stop local server** ends the server session. Set Learning separately.

With the game closed, Studio uses the configured primary client, then the
client explicitly selected in Play, then the client previously selected for
local replay. If the selected installation is missing, choose its current
`hl.exe`. A test replay copy is selected automatically only by an owned probe.

The native game adapter runs inside the operator's GoldSrc server through
Metamod and AMX Mod X. A listen server shares the game process with its
host. With the local player's consent the module changes that player's
movement and button commands as the server processes them. It checks the
player, team and life on each command. The teammate occupies another game
slot and has its own controller. Its inputs include map routes, visibility
traces, bounded sound cues and observed game events. ReflexVision captures
the selected window independently for preview and optional visual
detections. A local language model is unnecessary for this demo.

For engines that copy the original input before the game-DLL callback,
the staged build includes a small server-side [movement adapter](../games/cs16-practice/pilot-move/README.md).
The game still applies movement physics and collision to the selected player.

Qualification requires a real keypress, an observed change of position for
the consenting player, movement from the separate teammate and a return to
manual movement. The previous qualification below applies to the older bind.

### Round observation memory

The teammate stores up to 300 seconds of observations in seven channels.
Each channel keeps its most recent bearing per second in eight directions.
A damage or plant notification can have an unknown direction. Storage is
indexed by engine slot. An observation or read must match the current userid,
life generation, round and team. The round-local archive persists through a
respawn of the same actor. A new userid, round or team starts an empty archive.
Disconnect retires the actor's slot binding. A different actor's archive is
independent. The lobby still schedules one Reflex teammate.

An idle teammate can look toward a recently seen contact, heard step or
heard shot from its current life. This requires an observation at most
four one-second buckets old and an eye position within 64 game units of
the original observer position. Movement, objective watching, immediate
contact and damage investigation take priority. A recalled sector can
only set view yaw. Shooting still requires current visibility.

The [offline Pawn fixture](../games/cs16-practice/fixtures/test_cue_history.sma)
uses the production archive and checks retention at 240 and 300 seconds,
expiry, ring reuse, two interleaved slots with distinct eye positions, scope
changes, stale life rejection, owner retirement and the shorter idle-view window.
The immediate sound bearing, first camera-use delay and visible contact use
the same actor scope. Each visible contact identifies the target slot, userid and
life generation. A missed scan advances the sample clock while retaining the
last seen point for observation. Firing still requires a current identity and
live visibility. The fixture checks independent actors, target replacement,
out-of-order scans, and life, team, round and owner changes. Compile with the local
AMXX compiler and the practice include directory. Execute its `main` in a
32-bit Pawn VM with the standard float and `arrayset` natives.
It returns zero on success or the source line of the failed check. The
fixture uses controlled timestamps. A four-minute game observation and
a matched audible/silent pair remain separate live checks.

## Actor route ownership

The actor's route cursor, blocked edge, progress, site stall watch and
bombsite selection are bound to its engine slot, userid and life generation.
Each actor owns its failed-site history and retry timer. Replanning retains
that history. A new behavior order or actor life resets it, and disconnect
retires the binding. The teammate and F9 share the navigation graph.

The actor's motor clock and perception and tactics deadlines use the same
route binding. A sound requests a perception refresh. Damage and behavior
orders request both phases. Replanning retains the clocks, while respawn and
round reset bind fresh clocks. The two-slot offline Pawn fixture exercised
independent route progression, site recovery, interleaved timing, backward
clock samples and refusal of stale updates. The lobby schedules a single
Reflex teammate. Live multi-actor scheduling and isolation of the remaining
feedback, combat, movement and learning state require further qualification.

## Shared view-angle projection

The teammate and the opted-in F9 player derive pitch and yaw from their own
already selected target and eye position. Their shared calculation clamps pitch
to ±67 degrees. The teammate keeps its previous view within eight horizontal
units of the target and applies its existing recoil and turn update after the
projection. F9 projects nearby targets and sends the selected intent through
its existing authorized player-command path.

The [offline Pawn fixture](../games/cs16-practice/fixtures/test_lobby_view.sma)
compares both call-site behaviors to their earlier formulas at eight input
positions. It exercises angle quadrants, overlapping coordinates, the
teammate's eight-unit boundary and pitch saturation. Run its main entry in
the 32-bit Pawn VM with the usual floating-point natives. Live aim, target
selection and movement parity require separate engine observations.

## Shared visible contact selection

The teammate and the opted-in F9 player choose a current visible opponent
through the same selector, using their own eye, view direction, team and
engine trace. Losing line of sight removes the target from consideration.
Only the teammate can prefer a previously observed opponent, and that
preference requires the same userid and life in the same slot. A failed
selection does not update the teammate's last-seen position. F9 chooses the
nearest eligible visible opponent on each refresh. Between refreshes, F9
clears a cached combat attack if the target has expired, changed identity or
lost line of sight. An eligible cached attack projects its view from the
current player eye to the point just traced. The attack is revoked if the
selected weapon changed or its combat clip is empty. A cached C4 plant
keeps its existing behavior while C4 stays selected. Reload requests keep
their existing behavior. Revoked attacks can resume at the next normal
refresh after a new observation. Permission, movement recovery and last-seen
behavior remain with their current callers.

The [offline Pawn fixture](../games/cs16-practice/fixtures/test_lobby_contact.sma)
exercises the production selector with independent observer traces. It covers
occlusion, contact loss, stale userid and life, retention, targets behind the
fresh acquisition cone and the existing range boundaries. It also checks the
expiry boundary, future timestamps and a slot replacement during a trace.
An isolated Pawn check exercised the production cached-command function
with changed eye and target positions, weapon changes, empty clips and a C4
switch. Actual view delivery, weapon discharge and manual override still
require separate engine qualification with an opted-in practice client.

## Historical teammate hotkey check

In a Windows loopback check with the normal launcher and an ordinary game
client, the actor acknowledged Hold, then a physical-keyboard-equivalent F9
event resumed the actor and changed the server mode from Off to Learn.
Studio also applied Learn and Off before the fitting threshold. H and the
first-page keys switched both aim profiles, Follow found a reachable anchor,
and Regroup recovered the follow goal after a separate Hold order. This check
did not fit or activate a learned policy.

## Route completion and first-page aim profiles

The previous controller mixed spherical waypoint arrival with a planar stop radius. A bot could stop within the horizontal radius while its current or next segment remained invalid. A single unsuccessful movement result could clear the graph cursor and choose a different site. In a matched engine fixture beginning at the Dust II B turn, the archived candidate stopped about four units from its graph target, discarded its route, switched sites and did not plant during the 17-second observation.

The retained graph action now distinguishes motion, arrival, a retry delay and a failed search. It follows reachable graph segments until it can hand off to the requested point. Arrival checks include horizontal tolerance and floor-level separation. The motor can still make short corrections near a node. Native hull sweeps check the original clear segment first, then sample supported step or ramp positions. The route assets remain identical. Failed local links are excluded for four seconds. The site changes only after repeated failed searches or a completed visit. Immediate combat and observed bomb events can still interrupt the action.

The repaired bot moved through that same turn, climbed the ramp and planted. Two more engine fixtures began at an ordinary Terrorist spawn, with no placement or successful effect injected. The first instance selected its own route and planted after about 26 seconds. The second started with the other site selected and planted after about 29 seconds. Both traversed more than 3,400 engine units before reaching the plant zone. Each event was independently confirmed by the GoldSrc log. The second team was present but passive in these route trials.

The H menu now places Normal and Precision on keys 1 and 2, respectively. Its title and active item reflect the game actor's acknowledged mode. Studio shows the same acknowledged profile. The v2 collection remains available separately from any policy activation. No historical observations were relabeled or used to train the repaired controller.
