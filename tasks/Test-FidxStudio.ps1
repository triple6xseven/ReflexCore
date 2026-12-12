param(
    [Parameter(Mandatory)][string]$Studio,
    [Parameter(Mandatory)][string]$Fidx,
    [Parameter(Mandatory)][string]$Snapshot,
    [Parameter(Mandatory)][string]$ScopeReceipt,
    [Parameter(Mandatory)][string]$ExpectedPath
)

$ErrorActionPreference = 'Stop'
if ([Threading.Thread]::CurrentThread.ApartmentState -ne 'STA' -or
    -not $env:REFLEXCORE_COMPANION_DIRECTORY -or
    $env:LOCALAPPDATA -ne $env:TEMP -or $env:LOCALAPPDATA -ne $env:TMP) {
    throw 'Run this fixture in an isolated STA profile.'
}

$references = @(
    'System', 'PresentationCore', 'PresentationFramework', 'WindowsBase', 'System.Xaml',
    'System.Windows.Forms', 'System.Web.Extensions', 'System.Core'
)
$paths = foreach ($reference in $references) {
    [Reflection.Assembly]::LoadWithPartialName($reference).Location
}
[void][Reflection.Assembly]::LoadFrom($Studio)
$fixture = Join-Path $PSScriptRoot 'FidxStudioFixture.cs'
$compiler = (Get-ChildItem (Join-Path $env:ProgramFiles 'dotnet/sdk/*/Roslyn/bincore/csc.dll') |
    Sort-Object { [version]($_.Directory.Parent.Parent.Name -replace '-.*$') } -Descending |
    Select-Object -First 1).FullName
if (-not $compiler) { throw 'The .NET SDK C# compiler is unavailable.' }
$mscorlib = [object].Assembly.Location
$output = Join-Path $env:LOCALAPPDATA 'FidxStudioFixture.dll'
$compilerArgs = @('/nologo', '/target:library', '/nostdlib', "/out:$output") +
    (@($mscorlib, $Studio) + $paths | ForEach-Object { "/reference:" + $_ }) + @($fixture)
& dotnet $compiler @compilerArgs
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

[void][Reflection.Assembly]::LoadFrom($output)
[FidxStudioFixture]::Run($Fidx, $Snapshot, [IO.File]::ReadAllText($ScopeReceipt), $ExpectedPath)
