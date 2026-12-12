param(
    [Parameter(Mandatory)][string]$Studio,
    [Parameter(Mandatory)][string]$Heading,
    [string]$ExpectedStatus='Chrome confirmed the heading highlight.'
)
$ErrorActionPreference='Stop'
if ([Threading.Thread]::CurrentThread.ApartmentState -ne 'STA' -or
    !$env:REFLEXCORE_COMPANION_DIRECTORY -or
    $env:LOCALAPPDATA -ne $env:TEMP -or $env:LOCALAPPDATA -ne $env:TMP) {
    throw 'Run this witness in an isolated STA profile.'
}
$paths = foreach ($reference in 'System','PresentationCore','PresentationFramework','WindowsBase','System.Xaml',
                               'System.Windows.Forms','System.Web.Extensions','System.Core') {
    [Reflection.Assembly]::LoadWithPartialName($reference).Location
}
[void][Reflection.Assembly]::LoadFrom($Studio)
$compiler = (Get-ChildItem (Join-Path $env:ProgramFiles 'dotnet/sdk/*/Roslyn/bincore/csc.dll') |
    Sort-Object { [version]($_.Directory.Parent.Parent.Name -replace '-.*$') } -Descending |
    Select-Object -First 1).FullName
$output = Join-Path $env:LOCALAPPDATA 'StudioChromeHeadingWitness.dll'
$parameters = @('/nologo', '/target:library', '/nostdlib', "/out:$output") +
    (@([object].Assembly.Location, $Studio) + $paths | ForEach-Object { "/reference:" + $_ }) +
    @(Join-Path $PSScriptRoot 'StudioChromeHeadingWitness.cs')
& dotnet $compiler @parameters
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
[void][Reflection.Assembly]::LoadFrom($output)
[StudioChromeHeadingWitness]::Run($Heading, $ExpectedStatus)
