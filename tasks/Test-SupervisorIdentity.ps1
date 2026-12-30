#Requires -Version 5.1
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$temp=[IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\')
$fixture=Join-Path $temp ('ReflexCore-Supervisor-'+[Guid]::NewGuid().ToString('N'))
$a=Join-Path $fixture 'A'
$b=Join-Path $fixture 'B'
$bridge='data/bridge'
$marker='data/bridge/supervisor-Tray.txt'
$oldTray=$newTray=$studio=$null
$child=$null
function Require($condition,[string]$message){if(!$condition){throw $message}}
try {
    foreach($runtime in $a,$b){
        foreach($relative in 'tools',$bridge){
            [void][IO.Directory]::CreateDirectory((Join-Path $runtime $relative))
        }
        foreach($file in 'ReflexCore-Supervisor.cs','ReflexCore-Control.ps1'){
            Copy-Item -LiteralPath (Join-Path $root "tools/$file") -Destination (Join-Path $runtime 'tools')
        }
    }
    Add-Type -Path (Join-Path $root 'tools/ReflexCore-Supervisor.cs')
    $oldTray=[ReflexCore.Bridge.SupervisorEndpoint]::new($a,'Tray')
    $studio=[ReflexCore.Bridge.SupervisorEndpoint]::new($a,'Studio')
    $old=[ReflexCore.Bridge.SupervisorEndpoint]::Resolve($a,'Tray')
    Require ($old -and $old.IsLive()) 'Matching supervisor was unavailable'
    Require (!([ReflexCore.Bridge.SupervisorEndpoint]::Resolve($b,'Tray'))) 'An empty runtime borrowed a tray'
    Require (!$old.Request('Models')) 'Tray accepted a Studio command'
    Require (!$old.Request('Shelf')) 'Tray accepted the Studio Shelf command'
    $aMarker=Join-Path $a $marker
    $record=[IO.File]::ReadAllText($aMarker)
    [IO.File]::Copy($aMarker,(Join-Path $b $marker))
    Require (!([ReflexCore.Bridge.SupervisorEndpoint]::Resolve($b,'Tray'))) 'Copied owner record routed to a foreign installation'
    Require (!$oldTray.Consume('Stop')) 'Foreign lookup dispatched Stop'
    $hostScript=Join-Path $fixture 'fixture-host.ps1'
    @'
param([string]$Runtime)
$ErrorActionPreference='Stop'
Add-Type -Path (Join-Path $Runtime 'tools/ReflexCore-Supervisor.cs')
$owner=[ReflexCore.Bridge.SupervisorEndpoint]::new($Runtime,'Tray')
try{
    $deadline=[Diagnostics.Stopwatch]::StartNew()
    while(!$owner.Consume('Exit')){
        if($deadline.Elapsed.TotalSeconds -gt 12){throw 'Missing fixture exit'}
        Start-Sleep -Milliseconds 25
    }
    # Simulate the interval between taking the Studio mutex and publishing its endpoint.
    Start-Sleep -Milliseconds 250
    $opening=[ReflexCore.Bridge.SupervisorEndpoint]::new($Runtime,'Studio')
    try {
        while(!$opening.Consume('Overview')){
            if($deadline.Elapsed.TotalSeconds -gt 12){throw 'Missing launch activation'}
            Start-Sleep -Milliseconds 25
        }
        [IO.File]::WriteAllText((Join-Path $Runtime 'exit-ack.txt'),'exit')
    } finally { $opening.Dispose() }
} finally{$owner.Dispose()}
'@ | Set-Content -LiteralPath $hostScript -Encoding UTF8
    $arguments='-NoProfile -File "'+$hostScript+'" -Runtime "'+$b+'"'
    $child=Start-Process -FilePath (Join-Path $PSHOME 'powershell.exe') -WindowStyle Hidden -PassThru -ArgumentList $arguments
    $deadline=[Diagnostics.Stopwatch]::StartNew()
    do{
        $foreign=[ReflexCore.Bridge.SupervisorEndpoint]::Resolve($b,'Tray')
        if(!$foreign){Start-Sleep -Milliseconds 25}
    }until($foreign -or $child.HasExited -or $deadline.Elapsed.TotalSeconds -gt 8)
    Require ($foreign -and $foreign.Request('Exit')) 'Separate fixture process owner was unavailable'
    $late=[ReflexCore.Bridge.SupervisorEndpoint]::ResolveStartingStudio($b)
    Require ($late -and $late.Request('Overview') -and !$studio.Consume('Overview')) 'Launch lost or misrouted the activation during startup'
    Require ($child.WaitForExit(8000) -and $child.ExitCode -eq 0 -and
             (Test-Path -LiteralPath (Join-Path $b 'exit-ack.txt'))) 'Separate fixture process did not acknowledge the owned command'
    Require (!$foreign.IsLive() -and !$foreign.Request('Stop') -and !$late.IsLive()) 'Dead supervisor accepted a command'
    Require (!$oldTray.Consume('Exit')) 'A command to the other runtime reached this tray'
    $fields=$record.Split(' ')
    $fields[2]=([long]$fields[2]-1).ToString([Globalization.CultureInfo]::InvariantCulture)
    [IO.File]::WriteAllText($aMarker,($fields -join ' '))
    Require (!([ReflexCore.Bridge.SupervisorEndpoint]::Resolve($a,'Tray'))) 'Wrong process lifetime was accepted'
    [IO.File]::WriteAllText($aMarker,$record)
    & (Join-Path $PSHOME 'powershell.exe') -NoProfile -File (Join-Path $a 'tools/ReflexCore-Control.ps1') -Action stop
    Require ($LASTEXITCODE -eq 0 -and $oldTray.Consume('Stop') -and !$oldTray.Consume('Stop')) 'Stop did not reach precisely the owned tray'
    Require (!$studio.Consume('Exit')) 'Tray Stop affected Studio lifecycle'
    $sameStudio=[ReflexCore.Bridge.SupervisorEndpoint]::Resolve($a,'Studio')
    Require ($sameStudio.Request('Diagnostics') -and $studio.Consume('Diagnostics')) 'Matching Studio activation was unavailable'
    Require (!([ReflexCore.Bridge.SupervisorEndpoint]::Resolve($b,'Studio'))) 'A foreign runtime could focus Studio'
    Require ($sameStudio.Request('Exit') -and $sameStudio.WithdrawExit() -and !$studio.Consume('Exit')) 'A withdrawn close request remained pending'
    Require ($sameStudio.Request('Exit') -and $studio.Consume('Exit')) 'Owned Studio could not acknowledge the close request'
    Require (!$oldTray.Consume('Exit')) 'Studio close affected tray lifecycle'

    $oldTray.Dispose()
    Require (!$old.IsLive() -and !$old.Request('Stop')) 'Disposed generation still accepted Stop'
    $newTray=[ReflexCore.Bridge.SupervisorEndpoint]::new($a,'Tray')
    Require (!$old.Request('Stop') -and !$newTray.Consume('Stop')) 'Stale Stop crossed into the next generation'
    $current=[ReflexCore.Bridge.SupervisorEndpoint]::Resolve($a,'Tray')
    Require ($current.Request('Stop') -and $newTray.Consume('Stop')) 'Replacement generation rejected a new Stop'
    Require (!(Test-Path -LiteralPath (Join-Path $a 'data/bridge/control.txt'))) 'Legacy Stop file was written'
    Require (!(Test-Path -LiteralPath (Join-Path $a 'data/bridge/global-stop.signal'))) 'Ordinary Stop broadcast an emergency signal'
    Require (!(Test-Path -LiteralPath (Join-Path $a 'data/bridge/running')) -and
             !(Test-Path -LiteralPath (Join-Path $b 'data/bridge/running'))) 'An inert supervisor probe dispatched a job'

    Rename-Item -LiteralPath $a -NewName 'Retired'
    [void][IO.Directory]::CreateDirectory((Join-Path $a $bridge))
    [IO.File]::Copy((Join-Path $fixture "Retired/$marker"),$aMarker)
    Require (!([ReflexCore.Bridge.SupervisorEndpoint]::Resolve($a,'Tray')) -and !$current.Request('Stop')) 'Same-path root replacement preserved command authority'
    Require (!$newTray.Consume('Stop')) 'Replaced root signaled the old tray'
    Write-Output 'PASS: root and process identity, cross-process Stop, Studio lifecycle, stale generation and same-path root replacement. No job dispatch.'
} finally {
    if($child){
        if(!$child.HasExited){$child.Kill();$child.WaitForExit()}
        $child.Dispose()
    }
    foreach($endpoint in $studio,$newTray,$oldTray){if($endpoint){$endpoint.Dispose()}}
    if(Test-Path -LiteralPath $fixture){
        $resolved=(Resolve-Path -LiteralPath $fixture).Path
        if([IO.Path]::GetDirectoryName($resolved) -eq $temp -and [IO.Path]::GetFileName($resolved) -like 'ReflexCore-Supervisor-*'){
            Remove-Item -LiteralPath $resolved -Recurse -Force
        }
    }
}
