param(
    [Parameter(Mandatory)][string]$Studio,
    [string]$Heading,
    [string]$ExpectedStatus='Chrome confirmed the heading highlight.',
    [ValidateRange(0,1000)][int]$ExpectedTabs=0,
    [switch]$RefreshSummary,
    [switch]$ReviewImage,
    [switch]$Installed,
    [ValidateRange(0,65535)][int]$SaveOwnedPngPort=0,
    [ValidateSet('png','jpg','jpeg','webp')][string]$SaveOwnedFormat='png'
)
$ErrorActionPreference='Stop'
if ([Threading.Thread]::CurrentThread.ApartmentState -ne 'STA' -or
    !$env:REFLEXCORE_COMPANION_DIRECTORY -or
    $env:LOCALAPPDATA -ne $env:TEMP -or $env:LOCALAPPDATA -ne $env:TMP) {
    throw 'Run this witness in an isolated STA profile.'
}
$runtime = $env:REFLEXCORE_CHROME_WITNESS_ROOT
if ($ExpectedTabs -or $ReviewImage -or $SaveOwnedPngPort) {
    $ownedRuntime = Join-Path (Split-Path -Parent $env:LOCALAPPDATA) 'runtime'
    if ($Installed) {
        # A registered host is read-only. Only a new, disposable pairing is
        # allowed. Never invoke the provision/remove path in this mode.
        $profile = Split-Path -Parent $env:LOCALAPPDATA
        $homeRoot = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'ReflexCore'
        $current = Get-Content -LiteralPath (Join-Path $homeRoot 'studio\current.json') -Raw | ConvertFrom-Json
        $ownedRuntime = Join-Path $homeRoot ('studio\' + $current.Revision)
        if ($env:REFLEXCORE_CHROME_WITNESS_SETUP -or $current.Revision -cnotmatch '^[a-f0-9]{40}$' -or
            $current.RuntimeRoot -ine $ownedRuntime -or $Studio -ine (Join-Path $ownedRuntime 'ui\bin\Release\net48\ReflexCore.Studio.dll') -or
            (Split-Path -Parent $profile) -ine (Join-Path $homeRoot 'testing\chrome-extension') -or
            (Split-Path -Leaf $profile) -cnotmatch '^owned-[a-zA-Z0-9]{6}$' -or
            (Split-Path -Leaf $env:LOCALAPPDATA) -cnotin 'registration-data','media-save' -or
            ((Get-Item -LiteralPath $profile).Attributes -band [IO.FileAttributes]::ReparsePoint) -or
            ((Get-Item -LiteralPath $env:LOCALAPPDATA).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'Unexpected installed-runtime fixture.'
        }
    }
    if ($Heading -or ($ReviewImage -and ($ExpectedTabs -or $RefreshSummary)) -or $runtime -ine $ownedRuntime -or
        !(Test-Path -LiteralPath (Join-Path $runtime 'target\release\reflexcore.exe') -PathType Leaf)) {
        throw 'A browser check requires the exact owned Chrome fixture runtime.'
    }
} elseif (!$Heading -or $RefreshSummary) {
    throw 'Specify a heading or the independently observed tab count.'
}
$paths = foreach ($reference in 'System','PresentationCore','PresentationFramework','WindowsBase','System.Xaml',
                               'System.Windows.Forms','System.Web.Extensions','System.Core') {
    [Reflection.Assembly]::LoadWithPartialName($reference).Location
}
[void][Reflection.Assembly]::LoadFrom($Studio)
if ($SaveOwnedPngPort) {
    if ($SaveOwnedPngPort -lt 1024 -or $ExpectedTabs -or $RefreshSummary -or $ReviewImage -or
        (Split-Path -Leaf $env:LOCALAPPDATA) -cne 'media-save') {
        throw 'Run this helper only in the dedicated owned image fixture.'
    }
    $ext = if ($SaveOwnedFormat -eq 'jpeg') { 'jpg' } else { $SaveOwnedFormat }
    $label = @{ png='PNG'; jpg='JPEG'; webp='WebP' }[$ext]
    $pattern = if ($ext -eq 'jpg') { '*.jpg;*.jpeg' } else { "*.$ext" }
    $target = Join-Path $env:LOCALAPPDATA "wpf-owned.$ext"
    if (Test-Path -LiteralPath $target) { throw 'The owned WPF output is already present.' }
    $save = [ReflexCore.Studio.StudioWindow].GetMethod('SaveBrowserImage', [Reflection.BindingFlags]'NonPublic,Static')
    $url = "http://127.0.0.1:$SaveOwnedPngPort/sample.$SaveOwnedFormat"
    $dialog = [ReflexCore.Studio.StudioWindow].GetMethod('ImageDialog', [Reflection.BindingFlags]'NonPublic,Static')
    foreach ($background in $false, $true) {
        $picker = $dialog.Invoke($null, @([string]$url, $background))
        $action = if ($background) { 'Queue a background download' } else { "Save a new $label" }
        if ($picker.Title -cne "$action without replacing existing files" -or !$picker.AddExtension -or
            $picker.FileName -cne "Chrome image.$ext" -or $picker.DefaultExt.TrimStart('.') -cne $ext -or
            $picker.Filter -cne "$label image ($pattern)|$pattern") { throw 'Incorrect original image format in the Studio picker.' }
    }
    $task = $save.Invoke($null, @([string]$runtime, [string]$url, [string]$target, 64, 32, [Threading.CancellationToken]::None))
    if (!$task.GetAwaiter().GetResult().StartsWith("Verified $label ", [StringComparison]::Ordinal)) {
        throw 'The WPF save helper did not verify its result.'
    }
    Write-Output "Studio save helper verified its generated $label."
    return
}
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
[StudioChromeHeadingWitness]::Run($Heading, $ExpectedStatus, $runtime, $ExpectedTabs, $RefreshSummary.IsPresent, $ReviewImage.IsPresent, $Installed.IsPresent)
