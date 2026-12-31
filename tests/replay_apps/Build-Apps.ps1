[CmdletBinding()]
param([Parameter(Mandatory)][string]$OutputDirectory)
$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath($OutputDirectory)
[void][IO.Directory]::CreateDirectory($root)
$framework = [Runtime.InteropServices.RuntimeEnvironment]::GetRuntimeDirectory()
$refs = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Reference Assemblies/Microsoft/Framework/.NETFramework/v4.8'
foreach ($name in 'FindForms','FindWpf') {
    $out = Join-Path $root "$name.exe"
    if (Test-Path -LiteralPath $out) { throw 'Use an empty output folder.' }
    $list = if ($name -eq 'FindForms') { 'System.Windows.Forms','System.Drawing' }
            else { 'System.Xaml','WindowsBase','PresentationCore','PresentationFramework','UIAutomationTypes' }
    $references = (@('mscorlib','System','System.Core') + $list) | ForEach-Object { "/reference:$refs\$_.dll" }
    $manifest = [IO.Path]::GetFullPath("$PSScriptRoot\..\replay_export\fixtures\app.manifest")
    $sources = @("$PSScriptRoot\WindowBounds.cs","$PSScriptRoot\$name.cs")
    if ($name -eq 'FindForms') { $sources += "$PSScriptRoot\WindowsFind.cs" }
    & "$framework\csc.exe" /nologo /noconfig /nostdlib+ /target:winexe /platform:x64 /optimize+ /warnaserror+ @references "/out:$out" "/win32manifest:$manifest" @sources
    if ($LASTEXITCODE) { throw "Compilation failed for $name" }
    Get-FileHash -LiteralPath $out
}
