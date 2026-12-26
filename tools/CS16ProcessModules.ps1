# Windows PowerShell normally supervises a 32-bit GoldSrc process from a 64-bit host.
function Import-LobbyModuleReader {
    if (-not ('ReflexCore.Studio.LocalGameModules' -as [type])) {
        $runtime = Split-Path $PSScriptRoot -Parent
        $studio = @('ui/bin/Release/net48/ReflexCore.Studio.dll','tools/bin/Release/net48/ReflexCore.Studio.dll') |
            ForEach-Object { Join-Path $runtime $_ } | Where-Object { [IO.File]::Exists($_) } | Select-Object -First 1
        if ($studio) {
            [void][Reflection.Assembly]::LoadFrom($studio)
        } else {
            Add-Type -Path (Join-Path $runtime 'ui/LocalGameModules.cs') -ErrorAction Stop
        }
    }
}

function Get-LobbyModulePaths([Diagnostics.Process]$Process) {
    Import-LobbyModuleReader
    [ReflexCore.Studio.LocalGameModules]::Read($Process)
}
