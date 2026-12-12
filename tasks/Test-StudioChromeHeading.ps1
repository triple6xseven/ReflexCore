param(
    [Parameter(Mandatory)][string]$Studio,
    [string]$Heading,
    [string]$ExpectedStatus='Chrome confirmed the heading highlight.',
    [ValidateRange(0,1000)][int]$ExpectedTabs=0,
    [switch]$RefreshSummary
)
$ErrorActionPreference='Stop'
if ([Threading.Thread]::CurrentThread.ApartmentState -ne 'STA' -or
    !$env:REFLEXCORE_COMPANION_DIRECTORY -or
    $env:LOCALAPPDATA -ne $env:TEMP -or $env:LOCALAPPDATA -ne $env:TMP) {
    throw 'Run this witness in an isolated STA profile.'
}
$runtime = $env:REFLEXCORE_CHROME_WITNESS_ROOT
if ($ExpectedTabs) {
    $ownedRuntime = Join-Path (Split-Path -Parent $env:LOCALAPPDATA) 'runtime'
    if ($Heading -or $runtime -ine $ownedRuntime -or
        !(Test-Path -LiteralPath (Join-Path $runtime 'target\release\reflexcore.exe') -PathType Leaf)) {
        throw 'A summary requires the exact owned Chrome fixture runtime.'
    }
} elseif (!$Heading -or $RefreshSummary) {
    throw 'Specify a heading or the independently observed tab count.'
}
$paths = foreach ($reference in 'System','PresentationCore','PresentationFramework','WindowsBase','System.Xaml',
                               'System.Windows.Forms','System.Web.Extensions','System.Core') {
    [Reflection.Assembly]::LoadWithPartialName($reference).Location
}
[void][Reflection.Assembly]::LoadFrom($Studio)
$compiler = (Get-ChildItem (Join-Path $env:ProgramFiles 'dotnet/sdk/*/Roslyn/bincore/csc.dll') |
    Sort-Object { [version]($_.Directory.Parent.Parent.Name -replace '-.*$') } -Descending |
    Select-Object -First 1).FullName
$output = Join-Path $env:LOCALAPPDATA ('StudioChromeHeadingWitness-' + [guid]::NewGuid().ToString('N') + '.dll')
$parameters = @('/nologo', '/target:library', '/nostdlib', "/out:$output") +
    (@([object].Assembly.Location, $Studio) + $paths | ForEach-Object { "/reference:" + $_ }) +
    @(Join-Path $PSScriptRoot 'StudioChromeHeadingWitness.cs')
& dotnet $compiler @parameters
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
[void][Reflection.Assembly]::LoadFrom($output)
[StudioChromeHeadingWitness]::Run($Heading, $ExpectedStatus, $runtime, $ExpectedTabs, $RefreshSummary.IsPresent)
