param([ValidateSet('status','stop','exit')][string]$Action='status')
$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $MyInvocation.MyCommand.Path -Parent) -Parent
$bridge = Join-Path $root 'data\bridge'
if(-not ('ReflexCore.Bridge.SupervisorEndpoint' -as [type])){
    Add-Type -Path (Join-Path $root 'tools/ReflexCore-Supervisor.cs')
}
$owner=[ReflexCore.Bridge.SupervisorEndpoint]::Resolve($root,'Tray')
if(!$owner){throw 'This installation has no compatible task supervisor.'}
if ($Action -eq 'status') {
    $status = Join-Path $bridge 'status.json'
    if (Test-Path -LiteralPath $status) { Get-Content -LiteralPath $status -Raw }
    else { Write-Warning 'No tray status. Start ReflexCore-Tray.ps1 first.' }
} else {
    $command=[ReflexCore.Bridge.SupervisorCommand]$Action
    if(!$owner.Request($command)){throw 'Task supervisor ownership changed.'}
    Write-Host "[ReflexCore] $Action requested."
}
