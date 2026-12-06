#requires -Version 5.1
param()
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
. (Join-Path $root 'tools/CS16IntegrationProfile.ps1')
. (Join-Path $root 'tools/ReflexCore-CS16OwnerMatch.ps1')

$id='765ffc77efcb4fdca6444207b797720b'
$other='46b2c4c6cd4e4aaeb653604c546634c1'
$config=@(New-Cs16OwnerMatchConfig $id 2)
if(@($config | Where-Object {$_ -ceq 'rc_reflex_owner_bots add_t'}).Count -ne 2 -or
   @($config | Where-Object {$_ -ceq 'rc_reflex_owner_bots add_ct'}).Count -ne 2 -or
   @($config | Where-Object {$_ -match 'rc_lobby|pilot|learn|rcon|exec|sv_cheats'}).Count){
    throw 'The preset commands do not match the restricted 2v2 server.'
}
foreach($relative in 'cstrike/server.cfg','qconsole.log','cstrike/addons/yapb/bin/yapb.dll',
                    'cstrike/addons/metamod/plugins.ini','cstrike/addons/reflex-lobby/reflexcore_pilot_mm.dll',
                    'cstrike/addons/amxmodx/configs/maps/plugins-de_dust2.ini',
                    'cstrike/addons/amxmodx/plugins/reflexcore_lobby.amxx'){
    if(Test-Cs16OwnerMatchAsset $relative){throw "Practice-specific file $relative could be imported."}
}
foreach($relative in 'hlds.exe','cstrike/maps/de_dust2.bsp','cstrike/addons/amxmodx/configs/core.ini',
                    'cstrike/addons/metamod/dlls/metamod.dll','cstrike/addons/amxmodx/data/gamedata/common.games.txt'){
    if(!(Test-Cs16OwnerMatchAsset $relative)){throw "Required asset $relative could not be imported."}
}

$trace=@"
L 12/06/2026 - 20:12:34: -------- Mapchange to de_dust2 --------
 [  1] 0   ReflexCore Owner Bots   1.8         ReflexCore     reflexcore_  running
REFLEX_OWNER_ROSTER_$id
Reflex roster slot=1 userid=1 life=2 team=1
Reflex roster slot=2 userid=2 life=2 team=2
Reflex roster slot=3 userid=3 life=2 team=1
Reflex roster slot=4 userid=4 life=2 team=2
[ReflexCore] Owner bots: enabled. Reflex reservations: 4.
REFLEX_OWNER_CONFIG_$id
   VAC secure mode disabled.
L 12/06/2026 - 20:12:40: World triggered "Round_Start"
"@

$positive=Read-Cs16OwnerMatchEvidence $trace $id 2
if(!$positive -or $positive.roster.Count -ne 4 -or
   $positive.roster[0].userid -ne 1 -or $positive.roster[3].team -ne 2){
    throw 'The four distinct actors were not read back.'
}
$invalid=@(
    @{name='unverified plugin';trace=$trace.Replace('running','error');id=$id;teams=2},
    @{name='ordinary lobby';trace=$trace.Replace('ReflexCore Owner Bots','ReflexCore Local Lobby');id=$id;teams=2},
    @{name='wrong map';trace=$trace.Replace('de_dust2','de_reflex_dust2');id=$id;teams=2},
    @{name='duplicate userid';trace=$trace.Replace('slot=4 userid=4','slot=4 userid=1');id=$id;teams=2},
    @{name='duplicate slot';trace=$trace.Replace('slot=4 userid=4','slot=1 userid=4');id=$id;teams=2},
    @{name='wrong team';trace=$trace.Replace('slot=4 userid=4 life=2 team=2','slot=4 userid=4 life=2 team=1');id=$id;teams=2},
    @{name='wrong session';trace=$trace;id=$other;teams=2},
    @{name='wrong preset';trace=$trace;id=$id;teams=1},
    @{name='no round';trace=$trace.Replace('Round_Start','Round_End');id=$id;teams=2},
    @{name='no stable engine';trace=$trace.Replace('VAC secure mode disabled.','');id=$id;teams=2},
    @{name='no owned roster';trace=$trace.Replace("REFLEX_OWNER_ROSTER_$id",'');id=$id;teams=2}
)
foreach($case in $invalid){
    if(Read-Cs16OwnerMatchEvidence $case.trace $case.id $case.teams){
        throw "The readiness verifier accepted $($case.name)."
    }
}
'PASS: exact scoped roster, both teams, engine/map/configuration/round readback, and practice asset exclusions.'
