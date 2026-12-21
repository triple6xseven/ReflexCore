#requires -Version 5.1
param([Parameter(Mandatory)][string]$ServerFolder)
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'CS16IntegrationProfile.ps1')

if($ServerFolder -notmatch '^[A-Za-z]:[\\/]'){throw 'Choose a dedicated server folder on a local drive.'}
$server=[IO.Path]::GetFullPath($ServerFolder).TrimEnd('\')
if($server.Length -le 3){throw 'Choose a dedicated folder instead of the drive root.'}
Assert-LobbyClientPath $server
if(![IO.Directory]::Exists($server)){throw 'Choose an existing Counter-Strike dedicated server folder.'}

$project=Split-Path -Parent $PSScriptRoot
$pins=Read-Cs16IntegrationJson (Join-Path $project 'packaging/cs16/upstream.json')
$enginePins=@($pins.valve.PSObject.Properties | Where-Object Name -cne 'cstrike/liblist.gam')
$modulePins=@($pins.server_modules.PSObject.Properties)
if($pins.schema -cne 'reflexcore.cs16.upstream.v1' -or
    !$pins.valve.'hlds.exe' -or !$pins.valve.'cstrike/dlls/mp.dll' -or !$pins.valve.'cstrike/maps/de_dust2.bsp' -or
    !$pins.server_modules.'cstrike/addons/metamod/dlls/metamod.dll' -or
    !$pins.server_modules.'cstrike/addons/amxmodx/dlls/amxmodx_mm.dll'){
    throw 'The server compatibility lock is unavailable.'
}

function Read-PinnedServerFile($Pin,[switch]$Native){
    $state='unverified'
    try {
        $path=Get-Cs16IntegrationChild $server $Pin.Name
        $info=Get-Item -LiteralPath $path -ErrorAction Stop
        if(!$info.PSIsContainer -and $info.Length -le 32MB){
            Assert-Cs16IntegrationHash $path $Pin.Value
            if($Native -or $Pin.Name -ceq 'cstrike/dlls/mp.dll'){
                Assert-Cs16IntegrationX86 $path -Dll
            }elseif($Pin.Name -ceq 'hlds.exe'){
                Assert-Cs16IntegrationX86 $path
            }
            $state='verified'
        }
    }catch [Management.Automation.ItemNotFoundException] {
        $state='missing'
    }catch {
        # A wrong hash, unsupported architecture, link or inaccessible path
        # does not verify its identity. The report carries only relative names.
    }
    [ordered]@{path=$Pin.Name;state=$state}
}

$engine=@(foreach($pin in $enginePins){Read-PinnedServerFile $pin})
$extensions=@(foreach($pin in $modulePins){Read-PinnedServerFile $pin -Native})
$state=if($engine | Where-Object state -cne 'verified'){'engine-unverified'}
    elseif($extensions | Where-Object state -ceq 'unverified'){'extension-unverified'}
    elseif($extensions | Where-Object state -ceq 'missing'){'extensions-required'}
    else{'pinned-files-verified'}

# These are proposed review targets. A separate owner-authorized transaction
# must verify the live loader, conflict-free changes, and rollback.
$review=@(
    @{path='cstrike/liblist.gam';proposal='review-engine-loader'},
    @{path='cstrike/addons/metamod/plugins.ini';proposal='review-amxx-registration'},
    @{path='cstrike/addons/amxmodx/configs/plugins.ini';proposal='review-reflex-registration'},
    @{path='cstrike/addons/amxmodx/plugins/reflexcore_lobby.amxx';proposal='reserve-qualified-server-module'},
    @{path='cstrike/addons/reflex-lobby';proposal='reserve-reflex-route-directory'}
)
$proposed=@(foreach($item in $review){
    $present='unverified'
    try {
        $path=Get-Cs16IntegrationChild $server $item.path
        $present=if(Test-Path -LiteralPath $path -ErrorAction Stop){'present'}else{'absent'}
    }catch {}
    [ordered]@{path=$item.path;proposal=$item.proposal;existing=$present}
})
[ordered]@{
    schema='reflexcore.cs16.server-plan.v1'
    state=$state
    valve_build=$pins.valve_build
    engine_files=$engine
    extension_files=$extensions
    proposed_changes=$proposed
    live_verification='required'
} | ConvertTo-Json -Depth 6
