# GoldSrc player movement handoff

The owned server loads this optional 32-bit Metamod plugin alongside AMX Mod X. The listen host and dedicated server use the same code. The plugin operates on a server callback. A listen server runs inside the operator's game process.

The Pawn controller checks the player, consent, team, life, owner and manual input. On an accepted `CmdStart`, it sets the intended forward speed and view direction on the user command. It publishes one changing stamp with the slot in its low five bits. Releasing control clears the stamp. The adapter samples the command in the post callback and consumes it once in the matching server `PM_Move`. It checks the stamp, entity generation, engine userid, player slot, command duration, live state and owned LAN configuration. It changes only forward movement, yaw and pitch. The original game movement routine still processes collision, acceleration and weapons. A new command, CmdEnd or map shutdown discards unconsumed input.

The adapter announces protocol 1 to the server. F9 reports a missing adapter explicitly. During a live consent interval the status starts at `pending`. The adapter echoes the current stamp after accepting the movement command, and Pawn counts that acknowledgement in the matching `CmdEnd`. This produces `active` and a positive `pilot_applied`. Position and post-command speed are independent engine observations. Applying a command while facing a physical obstruction can still yield zero displacement.

This callback is necessary for some builds because the engine can take a copy of the input before calling the game DLL's `CmdStart`. The open ReHLDS source shows both command paths. The actual engine's response must be verified by movement of the consenting player and by a second physical F9 returning manual control. [Valve game-DLL interface](https://github.com/ValveSoftware/halflife/blob/b1b5cf5892918535619b2937bb927e46cb097ba1/engine/eiface.h) · [ReHLDS command processing](https://github.com/rehlds/ReHLDS/blob/master/rehlds/engine/sv_user.cpp)

## Local Windows build

Use the Visual Studio C++ x86 build tools and Windows SDK. Check out the two pinned dependency revisions in separate directories. The build script checks their source identities. The output directory holds the DLL and a native regression executable.

```powershell
git clone https://github.com/alliedmodders/hlsdk.git hlsdk
git -C hlsdk checkout --detach a0edb7792a96998d349325bebab8ea41ec5cb239
git clone https://github.com/alliedmodders/metamod-hl1.git metamod-hl1
git -C metamod-hl1 checkout --detach 18a10db686702e8ae9e0fcb5b5febf8881dc9c2d
.\tasks\Build-CS16PilotMove.ps1 -HLSDK .\hlsdk -MetamodSDK .\metamod-hl1 -OutputDirectory .\target\pilot-move
```

The regression invokes the compiled callbacks with controlled command frames. It covers consumption, cancellation, entity and userid replacement, a different player, death, disabled lobby and non-LAN operation. A gameplay receipt records the exact module and DLL hashes, player userid, life, requested and measured speed, pose and final control mode.

## Dependencies and distribution

The adapter source is maintained in ReflexCore. Its build uses external headers from the AlliedModders Half-Life SDK mirror and Metamod-HL1. Valve's SDK license restricts distribution to free game modifications and directs commercial users to Valve. Metamod uses GPL-2.0-or-later with the project's HL engine linking exception. The developer build is for the local practice installation. External SDK trees, game files and this candidate DLL are outside the public Windows preview payload. Check the upstream terms before distributing a compiled game modification. [Valve SDK license at the build revision](https://github.com/alliedmodders/hlsdk/blob/a0edb7792a96998d349325bebab8ea41ec5cb239/LICENSE) · [Metamod SDK terms](https://github.com/alliedmodders/metamod-hl1/blob/18a10db686702e8ae9e0fcb5b5febf8881dc9c2d/metamod/meta_api.h)
