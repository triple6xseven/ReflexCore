param(
    [ValidateSet('baseline','read','close')][string]$Mode,
    [Parameter(Mandatory)][string]$Parent,
    [Parameter(Mandatory)][string]$Target,
    [string]$ExpectedHwnd
)
$ErrorActionPreference='Stop'
Add-Type -TypeDefinition '
using System;
using System.Runtime.InteropServices;
public static class ExplorerFixtureNative {
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr handle);
}
'
$shell=New-Object -ComObject Shell.Application
$foreground=[ExplorerFixtureNative]::GetForegroundWindow().ToInt64()
$all=@($shell.Windows())
$handles=@(foreach($entry in $all){ try { [string]$entry.HWND } catch {} })
$matching=@(foreach($entry in $all){
    try {
        if([long]$entry.HWND -ne $foreground){continue}
        $view=$entry.Document
        if(![string]::Equals([string]$view.Folder.Self.Path,$Parent,[StringComparison]::Ordinal)){continue}
        $selection=$view.SelectedItems()
        if([int]$selection.Count -ne 1){continue}
        if(![string]::Equals([string]$selection.Item(0).Path,$Target,[StringComparison]::Ordinal)){continue}
        if([ExplorerFixtureNative]::GetForegroundWindow().ToInt64() -eq $foreground){ $entry }
    } catch {}
})
if($Mode -eq 'close') {
    if($matching.Count -ne 1 -or [string]$foreground -cne $ExpectedHwnd -or
       @($handles | Where-Object {$_ -ceq $ExpectedHwnd}).Count -ne 1) {
         throw 'Cannot prove that the exact owned fixture window remains selected and unique.'
    }
    $matching[0].Quit()
    for($i=0;$i -lt 20 -and [ExplorerFixtureNative]::IsWindow([IntPtr]$foreground);$i++){
        Start-Sleep -Milliseconds 100
    }
    [pscustomobject]@{closed=![ExplorerFixtureNative]::IsWindow([IntPtr]$foreground)} | ConvertTo-Json -Compress
    exit
}
[pscustomobject]@{
  witnessed=$matching.Count -eq 1
  hwnd=if($matching.Count -eq 1){[string]$foreground}else{$null}
  handles=if($Mode -eq 'baseline'){@($handles)}else{@()}
} | ConvertTo-Json -Compress
