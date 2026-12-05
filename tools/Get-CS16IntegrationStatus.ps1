#requires -Version 5.1
$ErrorActionPreference='Stop'
Import-Module (Join-Path $PSHOME 'Modules/Microsoft.PowerShell.Utility/Microsoft.PowerShell.Utility.psd1') -ErrorAction Stop
. (Join-Path $PSScriptRoot 'CS16IntegrationProfile.ps1')
$root=Split-Path $PSScriptRoot -Parent
$state='missing'
$detail='Install the matching CS 1.6 Integration package to run a private practice server.'
try {
    $profile=Get-Cs16IntegrationProfile $root -Verify
    if($profile){
        $state='verified'
        $client=if($profile.Settings.client_exe){'Game detected. Compatible x86 client and Dust II.'}
            else{'Game not selected. Choose the client in Setup or Studio before joining.'}
        $detail="$client AMX Mod X 1.10.0.5488, Metamod-P 1.21p38 and YaPB 4.4.957 verified. Lobby $($profile.Manifest.lobby_version) and movement protocol $($profile.Build.pilot_movement_protocol) verified. Dust II and all four routes verified."
    }elseif([IO.File]::Exists((Join-Path $root 'data/settings/cs16-lobby-build.json'))){
        $state='legacy'
        $detail='An existing prepared local server is configured. Its loaded modules are checked on start.'
    }
}catch {
    $state='repair'
    $detail=$_.Exception.Message
}
[pscustomobject]@{state=$state;detail=$detail}|ConvertTo-Json -Compress
