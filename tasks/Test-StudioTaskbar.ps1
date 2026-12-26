# Windows PowerShell 5.1. Test only a disposable link, never a user's pin.
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$work = Join-Path ([IO.Path]::GetTempPath()) ('Reflex Link ' + [guid]::NewGuid().ToString('N'))
$null = [IO.Directory]::CreateDirectory($work)
$file = Join-Path $work 'Studio test.lnk'
$target = Join-Path ([Environment]::SystemDirectory) 'wscript.exe'
$argsLine = '"' + (Join-Path $work 'Launch Test.vbs') + '"'
$icon = (Join-Path $root 'assets/reflexcore.ico') + ',0'
$shell = $null
$link = $null
try {
    Add-Type -Path (Join-Path $root 'ui/StudioTaskbar.cs')
    $shell = New-Object -ComObject WScript.Shell
    $link = $shell.CreateShortcut($file)
    $link.TargetPath = $target
    $link.Arguments = $argsLine
    $link.IconLocation = $icon
    $link.WorkingDirectory = $work
    $link.Save()
    $null = [Runtime.InteropServices.Marshal]::FinalReleaseComObject($link)
    $link = $null
    if ([ReflexCore.Studio.StudioTaskbar]::ReadShortcut($file)) { throw 'Expected an unassigned identity.' }
    [ReflexCore.Studio.StudioTaskbar]::RegisterShortcut($file)
    $first = (Get-FileHash -LiteralPath $file).Hash
    [ReflexCore.Studio.StudioTaskbar]::RegisterShortcut($file)
    $link = $shell.CreateShortcut($file)
    if ([ReflexCore.Studio.StudioTaskbar]::ReadShortcut($file) -cne 'ReflexCore.Studio' -or
        (Get-FileHash -LiteralPath $file).Hash -cne $first -or $link.TargetPath -ine $target -or
        $link.Arguments -cne $argsLine -or $link.WorkingDirectory -ine $work -or
        [IO.Path]::GetFullPath(($link.IconLocation -split ',')[0]) -ine [IO.Path]::GetFullPath(($icon -split ',')[0])) {
        throw 'Identity, target or arguments changed on re-registration.'
    }
    'PASS Studio identity, repeated registration, launch command, icon and directory.'
} finally {
    if ($link) { $null = [Runtime.InteropServices.Marshal]::FinalReleaseComObject($link) }
    if ($shell) { $null = [Runtime.InteropServices.Marshal]::FinalReleaseComObject($shell) }
    if (Test-Path -LiteralPath $file) { [IO.File]::Delete($file) }
    [IO.Directory]::Delete($work, $false)
}
