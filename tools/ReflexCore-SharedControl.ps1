param([switch]$SelfTest,[string]$PracticeBinding='')
$ErrorActionPreference='Stop'
$root=Split-Path (Split-Path $MyInvocation.MyCommand.Path -Parent) -Parent
try {
    if (!$SelfTest -and !$PracticeBinding) {
        Add-Type -AssemblyName System.Windows.Forms
        [void][Windows.Forms.MessageBox]::Show(
            'Connect a player in a private Studio session. Leave F9 in Manual, then open CS 1.6 & Control > Diagnostics & Replays > Advanced fixtures and Shared Control.',
            'Open Shared Control from Studio')
        return
    }
    if (-not $SelfTest) {
        try { & (Join-Path $root 'tools\Ensure-ReflexCore-Tray.ps1') }
        catch { Write-Warning 'Tray not started; main UI will still open.' }
    }
    $src=Join-Path $root 'tools\ReflexCore-SharedControl.cs'
    Add-Type -Path @($src,(Join-Path $PSScriptRoot 'ReflexCore-PracticeTarget.cs'),(Join-Path $PSScriptRoot "ReflexCore-ThemePalettes.cs"),(Join-Path $PSScriptRoot 'ReflexCore-SharedProvider.cs')) -ReferencedAssemblies @('System.Windows.Forms.dll','System.Drawing.dll','System.Core.dll','System.Web.Extensions.dll','System.Net.Http.dll','System.Runtime.Serialization.dll','System.Xml.dll') -ErrorAction Stop
    if($SelfTest){[ReflexCore.SharedControl.Lab]::SelfTest($root);exit 0}
    [ReflexCore.SharedControl.Lab]::Run($root,$PracticeBinding)
} catch {
    $dir=Join-Path $root 'data\bridge'
    New-Item -ItemType Directory -Path $dir -Force | Out-Null
    [IO.File]::WriteAllText((Join-Path $dir 'cs16-shared-control-error.txt'),$_.Exception.GetType().Name+': '+$_.Exception.Message)
    Write-Error $_
    exit 1
}
