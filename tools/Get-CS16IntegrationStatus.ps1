#requires -Version 5.1
$ErrorActionPreference='Stop'
Import-Module (Join-Path $PSHOME 'Modules/Microsoft.PowerShell.Utility/Microsoft.PowerShell.Utility.psd1') -ErrorAction Stop
. (Join-Path $PSScriptRoot 'CS16IntegrationProfile.ps1')
$root=Split-Path $PSScriptRoot -Parent
$state='missing'
$detail='No managed integration is selected. Open Integration Setup if you want to configure a private practice server.'
$audit=$null
$owned=$false
try {
    $audit=[Threading.Mutex]::new($false,((Get-Cs16IntegrationMutexName $root)+'-Audit'))
    try { $owned=$audit.WaitOne(0) } catch [Threading.AbandonedMutexException] { $owned=$true }
    if(!$owned){
        $state='unavailable'
        $detail='An integration check is already running. Wait for it to finish, then check again.'
    }else{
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
    }
}catch [UnauthorizedAccessException], [Security.SecurityException] {
    $state='unavailable'
    $detail='Windows denied access to an integration file. Check file permissions for the same Windows account that runs Studio, then retry.'
}catch [IO.InvalidDataException] {
    if($_.Exception.Data['Cs16IntegrationState'] -ceq 'changes'){
        $state='changes'
        $detail=$_.Exception.Message
    }else{
        $state='repair'
        $detail='The integration record could not be read. Review the selected integration before running Setup.'
    }
}catch [IO.IOException] {
    $state='unavailable'
    $detail='An integration file could not be opened or read. Finish any Setup or game update in progress, then retry.'
}catch {
    $state='repair'
    $detail=$_.Exception.Message
}finally{
    if($audit){
        if($owned){$audit.ReleaseMutex()}
        $audit.Dispose()
    }
}
[pscustomobject]@{state=$state;detail=$detail;checked_utc=[DateTime]::UtcNow.ToString('o')}|ConvertTo-Json -Compress
