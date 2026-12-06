# Install ReflexCore on an owner-managed CS 1.6 server

This source candidate prepares one owner-controlled Windows x86 Valve HLDS server with the pinned Metamod-P and AMX Mod X already configured. Run it on the computer that stores the server files. You need the qualified owner-bot AMXX and four prepared Dust II routes. Build the owner plugin from the exact source in the lock with AMX Mod X 1.10.0.5488 and `-d0`. Verify its SHA-256 against the owner package lock. Debug builds can encode their source path and fail the package check. The separate Studio practice integration uses its own package and controls. [Windows server dependencies](CS16-INTEGRATION-DEPENDENCIES.md)

The server address, LAN setting and VAC setting are independent of file authority. Use the owner's authorized access to the server computer. This workflow reads game and plugin files and preserves the engine's existing authentication. Account purchase, credentials and a graphical Steam client are outside its scope.

## Plan and install

1. Stop the selected server and keep it stopped while changing files. Run the compatibility plan and review its proposed paths.

   ```powershell
   powershell.exe -NoProfile -File .\tools\Set-CS16OwnerBots.ps1 -ServerFolder "C:\Games\My CS Server"
   ```

2. With the server owner's permission, install the exact package used by the owner-bot qualification. Supply its compiled AMXX and a folder containing `route0.txt` through `route3.txt`.

   ```powershell
   powershell.exe -NoProfile -File .\tools\Set-CS16OwnerBots.ps1 -Action Install -ServerFolder "C:\Games\My CS Server" -Module "C:\ReflexOwnerPackage\reflexcore_owner_bots.amxx" -RoutesFolder "C:\ReflexOwnerPackage" -ConfirmServerOwner
   ```

3. Use `-Action Verify` to recheck the selected server files. Start the server normally on `de_dust2`. Read `amxx plugins` in the server console and confirm **ReflexCore Owner Bots** is running. Then run `rc_reflex_owner_bots status`. A successful file check still requires this live readback.

The installer stores a private recovery receipt and exact payload backups under `.reflexcore-owner-bots`. It preserves the administrator's existing loaders and plugin registrations. A separate `plugins-reflexcore-owner.ini` registers the module after the payload is in place. Existing identical routes remain shared. Ambiguous or changed files require review before installation or removal. [Pinned AMX Mod X extra-list loader](https://github.com/alliedmodders/amxmodx/blob/1.10.0.5488/amxmodx/meta_api.cpp#L2484-L2526)

On a stopped server, use `-Action Repair` with `-ConfirmServerOwner` to restore missing owned files from the verified receipt. `-Action Uninstall` or `-Action Rollback` removes the candidate's unchanged files, removes registration first and restores the original absence of those files. Shared routes, administrator settings and the recovery receipt stay in place. A failed operation reports whether rollback was confirmed. If Windows interrupts the operation or reports incomplete recovery, retain the receipt and any file at the reported recovery path before reconciling the server.

## Server authority and support

The module starts disabled. The operator uses the engine's server console to run `rc_reflex_owner_bots enable`, then `add_t` or `add_ct`. The console also supports `status`, `remove` and `disable`. It admits one visibly named Reflex bot and keeps a slot available for people. F9 and practice rules remain in the separate local integration.

Use Reflex bots only with the server owner's permission and under the server's rules. Administration of a remote host belongs to the owner through authenticated host access. File installation, authenticated remote console routing and actual bot gameplay have separate acceptance checks.

The previous debug build of the same source admitted and removed the same CT userid on an isolated Windows Valve HLDS 10210, with normal game settings verified. A separate trace established that final class admission can clear the raw fake-client entity flag while the engine still recognizes the same bot. The earlier module passed an end-to-end sidecar install, live load and uninstall. This CLI also has stopped-server transaction tests. Test the updated module through the full installer and sidecar on the target profile before enabling the candidate there. Studio integration, support for remote administration, Linux, ReHLDS, custom loader locations and compatibility with other maps or extension builds require separate qualification. Valve files and the qualified owner package remain separate from this source checkout.
