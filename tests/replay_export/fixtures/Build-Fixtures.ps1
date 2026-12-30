[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$OutputDirectory,
    [string]$SdkVersion = '8.0.427'
)
$ErrorActionPreference = 'Stop'
if ($SdkVersion -notmatch '^\d+\.\d+\.\d+$') { throw 'Expected a numeric .NET SDK version.' }
$dotnet = (Get-Command dotnet.exe -ErrorAction Stop).Source
$sdk = & $dotnet --list-sdks | Where-Object { $_ -match "^$([regex]::Escape($SdkVersion)) \[(.+)\]$" }
if (@($sdk).Count -ne 1 -or $sdk -notmatch '\[(.+)\]$') { throw "Required installed SDK: $SdkVersion" }
$compiler = Join-Path $Matches[1] "$SdkVersion/Roslyn/bincore/csc.dll"
$refs = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Reference Assemblies/Microsoft/Framework/.NETFramework/v4.8'
if (!(Test-Path -LiteralPath $compiler) -or !(Test-Path -LiteralPath "$refs/mscorlib.dll")) {
    throw 'Install the specified .NET SDK and .NET Framework 4.8 developer pack.'
}
$out = [IO.Path]::GetFullPath($OutputDirectory)
if (Test-Path -LiteralPath $out) {
    if (!(Test-Path -LiteralPath $out -PathType Container) -or @(Get-ChildItem -LiteralPath $out -Force).Count) {
        throw 'Use a new or empty build directory.'
    }
} else { [IO.Directory]::CreateDirectory($out) | Out-Null }
$repo = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../../..'))
$common = 'mscorlib', 'System', 'System.Core'
Push-Location -LiteralPath $out
try {
    foreach ($project in @(
        @{ Name='ReplayFormsFixture'; References=@('System.Windows.Forms','System.Drawing','Accessibility') }
        @{ Name='ReplayWpfFixture'; References=@('WindowsBase','PresentationCore','PresentationFramework','System.Xaml','UIAutomationTypes') }
    )) {
        $name = $project.Name
        $referenceArgs = foreach ($assembly in ($common + $project.References)) { "-reference:$refs/$assembly.dll" }
        $arguments = @('-nologo', '-noconfig', '-nostdlib+', '-langversion:latest', '-deterministic+',
            '-optimize+', '-target:winexe', '-platform:anycpu', '-warnaserror+', "-pathmap:$repo=/_/src",
            "-out:$name.exe", "-win32manifest:$PSScriptRoot/app.manifest")
        & $dotnet $compiler @arguments @referenceArgs "$repo/ui/OrdinaryFile.cs" "$repo/ui/ReplayPublication.cs" "$PSScriptRoot/FixtureSession.cs" "$PSScriptRoot/$name.cs"
        if ($LASTEXITCODE -ne 0) { throw "Fixture compilation failed: $name" }
        Get-FileHash -LiteralPath "$name.exe" -Algorithm SHA256
    }
} finally { Pop-Location }
