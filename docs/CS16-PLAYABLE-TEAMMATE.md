# Local CS 1.6 teammate

The local HLDS plugin owns one independent fake client. The human retains their own game client. The Studio service owns and supervises the local server. Legacy editor and gameplay fixtures are separate diagnostic entry points.

## Acceptance boundaries

Use the pinned YaPB 4.4.957 opponent on the installed Dust II BSP. Preserve configured weapons, armor and engine timers in comparisons. Log real shots, actual hit location, damage, death and bomb events separately. A short control probe must observe movement and contact with independently attributed damage. A full qualification additionally requires both sites, CT defusal, followed and interrupted orders, side changes and two-client capture. Two successive rounds with zero damage do not qualify combat. For the Precision pilot, freeze ten independent eligible stationary rifle exposures and report first-shot head-hit rates over all ten. Do not mix moving or occluded exposures into that denominator. Record those separately as refusal and safety checks.

Follow tests use the current reachable teammate anchor across corners and spawns, including a start over 384 units away. Rejoin must work after ground contact resumes. A noclip or disconnected leader cannot supply an airborne steering target. Movement uses a monotonic simulation interval capped at 50 ms, with decision work on a slower cadence. A dead or replaced actor stops dispensing movement or firing.

The first live baseline was one isolated ProbeRound with the archived main source at 68d96a96f2b6409012070d4a50db0cc522b479c8, the existing HLDS and the same pinned YaPB distribution. The v1.0 plugin produced three verified damage events with no kills and lost the round. The first 1.1 development probe moved more than 160 units but ended with zero attributed damage and no kills. Two following headless iterations also ended without attributed damage. The third began tracking a currently visible damage source and recorded three contact samples with zero rounds executed. A separate windowed game probe confirmed H-menu orders, team reassignment and rifle purchase. These runs used varied opponent weapons and are not a paired improvement claim.

A probe on the first draft revision recorded three rifle clip decrements in a round with zero attributed damage. A follow-up restored the engine's spawn-angle handoff and counted contact, ready and attack ticks separately. Its first measured round had no qualifying contact and no attributed damage. The next combat gate is a repeatable visible exposure through the existing offline fixture. The abbreviated ProbeRound bomb timer cannot qualify normal play.

The two-client fixture uses a private loopback server and reserved client ports 27165 and 27166 configured before connecting. Probe mode 2 assigns its identified test spectator without changing normal lobby behavior. Two real windowed clients connected, including Sandboxie, and the engine confirmed the spectator. The last 6.5-second run retained direct-client foreground focus and captured 93 non-duplicate sequence numbers from the Sandboxie window at 14.31 FPS on a 15 FPS cap. The window had 13 distinct sampled frame checksums. Capture-to-reader age was 43.69 ms p50 and 57.22 ms p95. The game still showed its team menu over the spectator feed. Clean spectator presentation, game load, and the ten-minute acceptance remain open. The isolated plugin SHA-256 was 1fdbf03a5e159a1abee0440cc6143a650de5f5a1da76cceda3332a6252214390.

## Implementation and evidence

The current navigation graph is a bounded union of four BSP-validated corridors from T and CT spawns. Active paths are found from the live actor position to a current reachable goal. Hull and floor checks guard attachments and waypoint progress. Temporarily blocked edges are penalized, with conservative failure when no path can be attached. A model or experience score cannot legalize an edge.

Target observations use engine hit traces, distance, finite view angles, expiry and player generation. Target evidence is separate from movement intents. Precision accepts only traces through a verified animated head hitgroup. No origin offset alone establishes a head target. Objective state uses the engine's plant, defuse, drop, pickup and terminal events. Planted location is learned from local observation, not route ordinal. Opponent position and damage logs are evaluator evidence.

The archived Offline Practice window remains a diagnostic fixture entry point. The regular teammate path uses the inline Studio workspace. Shared Control is an explicit advanced action with separate input ownership. The previous screenshot showed its independent floating HUD above the shell. The separate Offline Practice image mentioned in the brief was unavailable in this task's attachment set.

The WPF candidate compiled and passed the existing live Studio smoke. The Play page was rendered in a separate actual WPF window at 1230×790 and 96 DPI. That presentation check used an isolated project and did not update the installed Studio or qualify every layout, input or service transition.

## Reviewed mechanisms

- AMX Mod X CSX forwards and FakeMeta engine traces supply evidence and control hooks. The project uses shipped headers and the existing server installation. No upstream implementation was copied. [Pinned CSX API](https://github.com/alliedmodders/amxmodx/blob/edfa842d75d261bce362d40642a8c9731f75529e/plugins/include/csx.inc)
- YaPB 4.4.957 remains the comparison opponent. The teammate independently integrates acceleration-limited angles, contact hysteresis and weapon release. YaPB source is not incorporated. [YaPB](https://github.com/yapb/yapb)
- ReGameDLL_CS supplies a mechanics reference for objective lifecycle. The game DLL was not replaced. [Pinned mechanics source](https://github.com/rehlds/ReGameDLL_CS/tree/1f16a7f25c14225931f8df1abc51f68d18ded839)
- The existing graph is retained. Corridor reattachment and local recovery use independent code. No Recast/Detour source was incorporated. [Recast/Detour](https://github.com/recastnavigation/recastnavigation/tree/9f4ce64458dfae86e1239c525ddc219c4e9e06f1)
