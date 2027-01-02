[CmdletBinding()]
param([Parameter(Mandatory)][string]$OutputDirectory)
$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath($OutputDirectory)
[void][IO.Directory]::CreateDirectory($root)
# PowerShell 7 runs on modern .NET. Its runtime folder has no Framework compiler.
$compiler = Join-Path ([Environment]::GetFolderPath('Windows')) 'Microsoft.NET/Framework64/v4.0.30319/csc.exe'
if (!(Test-Path -LiteralPath $compiler -PathType Leaf)) { throw 'The Windows .NET Framework x64 compiler is required.' }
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
    & $compiler /nologo /noconfig /nostdlib+ /target:winexe /platform:x64 /optimize+ /warnaserror+ @references "/out:$out" "/win32manifest:$manifest" @sources
    if ($LASTEXITCODE) { throw "Compilation failed for $name" }
    Get-FileHash -LiteralPath $out
}
