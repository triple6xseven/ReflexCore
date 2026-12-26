# Install ReflexCore on an owner-managed CS 1.6 server

This source candidate prepares one owner-controlled Windows x86 Valve HLDS server with the pinned Metamod-P and AMX Mod X already configured. Run it on the computer that stores the server files. You need the qualified owner-bot AMXX and four prepared Dust II routes. Build the owner plugin from the exact source in the lock with AMX Mod X 1.10.0.5488 and `-d0`. Verify its SHA-256 against the owner package lock. Debug builds can encode their source path and fail the package check. The separate Studio practice integration uses its own package and controls. [Windows server dependencies](CS16-INTEGRATION-DEPENDENCIES.md)

The server address, LAN setting and VAC setting are independent of file authority. Use the owner's authorized access to the server computer. This workflow reads game and plugin files and preserves the engine's existing authentication. Account purchase, credentials and a graphical Steam client are outside its scope.

## Use Studio

Open **CS 1.6 & Control**, then **Servers**.

1. Select **Add server** and choose the existing server's `hlds.exe`. You can also enter the server folder and select **Check compatibility**.
2. Review the file plan. Confirm that you administer the server and it is stopped. Select **Install Reflex** and choose the verified AMXX package. The package folder also needs the four pinned routes.
3. Select **Verify files**. Start the server normally on Dust II and confirm **ReflexCore Owner Bots** with `amxx plugins` in the server console.

A previous installation has a recovery receipt. Studio offers **Repair** or **Rollback** for that receipt and asks for fresh authorization for each change.

## Use the command line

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

The newer owner package supports up to four bots. Its source revision and SHA-256 are pinned separately. Existing single-bot server receipts still select their original package for verification, repair and rollback. Installing a different package over an existing receipt is refused. On a prepared, owned test server, use `rc_reflex_owner_bots status` to read admitted slots and userids. Use `rc_reflex_owner_bots remove <userid>` to remove one owned bot, or `remove` and `disable` to clean up the entire roster. Admission leaves capacity for human players. The ordinary practice lobby retains its single teammate and its separate F9 controls. Owner-roster observations do not enter the learning writer. An owned Windows Valve HLDS 10210 test witnessed independent pair movement after respawn, targeted removal and a natural 1v1 CT win. The four-seat package separately demonstrated movement by all four actors in a 2v2 roster and survival of the other three after one was removed. The short 2v2 observation ended before a combat result.

The exact reproducible owner package completed sidecar installation, actual AMX Mod X loading, one CT bot round with a YaPB opponent, same-userid removal, Repair, Uninstall and Rollback on isolated Windows Valve HLDS 10210. The bot travelled 916 units during the sampled interval. The test preserved seven configuration files, four shared routes and stock game rules. A separate Studio fixture verified the file plan, explicit authorization, installation, verification and rollback. Browser visibility, Internet-hosted operation, authenticated remote administration, Linux, ReHLDS, custom loader locations and other maps or extension builds require separate qualification. Valve files and the qualified owner package remain separate from this source checkout.

### Owner console presets in source

With owner bots enabled and the Reflex roster empty, run
`rc_reflex_owner_bots preset duel` for one bot per team or
`rc_reflex_owner_bots preset 2v2` for two. Use `rc_reflex_owner_bots status` to
check the team and userid of each admission.

Both single and grouped admissions leave one slot free for a person. The
module checks routes, capacity, identity and team again after engine callbacks
and before assigning objectives. An incomplete admission triggers cleanup of
that request's reservations. If cleanup is uncertain, check `status` and retry
`remove` before another preset.

The regular owner and managed match builds keep their four-bot cap. The
[ten-seat lab build](../games/cs16-practice/fixtures/large_owner.sma) uses
the same admission code. Its [offline test](../games/cs16-practice/fixtures/test_large_owner.sma)
checks capacity and removal of one actor while the others remain. These
source checks do not upgrade pinned packages or establish live engine results
for this revision.

## Managed private match backend

The Studio lobby worker prepares a temporary server for a private Reflex match from the installed integration and pinned owner package. Ordinary practice runs directly from the installed server. Starting a match never installs another copy of the game client.

On **Stop** or a normal Studio shutdown the worker waits for the owned server process, UDP endpoint and any isolated session to close. It moves the match logs and command files to the session record, checks the complete temporary inventory against the receipt pinned at startup and removes only those files. Studio reports success after verifying that the temporary server directory, seal and session lease are gone. The next match prepares fresh files, which takes extra startup time.

A foreign lease, changed file, unexpected file, link or unconfirmed shutdown blocks removal. Check the reported error before retrying. A forced worker exit or power loss can leave a profile for inspection. This cleanup leaves the installed **CS16 Practice** integration, its rollback, the original game and learning data in place.

An existing profile from an earlier build can be used once if every asset, recipe, package and map passes verification and no other session owns it. A changed Studio manifest alone is acceptable for version 2 seals when the remaining inventory matches. Version 1 seals also require their original installation receipt.

The Studio Play candidate offers a teammate lobby and private Reflex-only 1v1 and 2v2 matches. A private match uses the configured local endpoint, normally `127.0.0.1:27164`, and keeps a slot for a human spectator. Before admitting the roster, the worker verifies that only the owned HLDS process listens on that port and that every listener uses `127.0.0.1`. After Studio confirms the roster, use **Join Reflex match** or **Watch match**, then paste the copied command into the console of an open CS client and select a team or **Spectate**. **Copy join command** stays available during startup. **Stop local server** confirms that the owned server process and port have stopped. Live client admission and viewing need independent qualification.

The worker waits for the private server endpoint, the expected map, the loaded owner module and engine readiness before submitting fixed roster commands to its exclusive Windows console. It requests a fresh round and a new roster sample after that round starts. Studio shows the accepted counts from that sample and the requested counts. The existing pinned owner package remains the authority for actor admission, removal and human capacity. Fixture tests cover stale and incomplete roster rejection, Windows console delivery and refusal when another process shares the console. Live Studio admission with a compatible client requires qualification before distribution.

The existing owner module supports `de_dust2`. The private Studio candidate can use `de_reflex_dust2` with its separately pinned package when the configured client has the exact verified BSP under that name. The alias module is limited to the owned private profile and requires `sv_lan 1`. The matching BSP and route hashes remain mandatory. No client map is overwritten.
