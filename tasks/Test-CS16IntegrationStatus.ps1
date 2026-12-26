$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$parent=[IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\')
$scratch=Join-Path $parent ('reflex-cs16-status-'+[guid]::NewGuid().ToString('N'))
$tools=Join-Path $scratch 'tools'
$settings=Join-Path $scratch 'data/settings'
$slotId='00112233445566778899aabbccddeeff'
$server=Join-Path $scratch "profiles/$slotId/server"
$dll=Join-Path $server 'cstrike/dlls/mp.dll'
$map=Join-Path $server 'cstrike/maps/de_dust2.bsp'
$status=Join-Path $tools 'Get-CS16IntegrationStatus.ps1'
$pointer=Join-Path $settings 'cs16-integration.json'
$manifest=Join-Path (Split-Path $server -Parent) 'integration.json'
$revision='0123456789abcdef0123456789abcdef01234567'
$version='0.7.1-alpha.2-windows.4'
function Assert-State([string]$Expected) {
    $result=& $status | ConvertFrom-Json
    if($result.state -cne $Expected -or !$result.detail -or
        $result.detail.Contains($scratch) -or ([DateTimeOffset]$result.checked_utc).Offset.TotalMinutes -ne 0){
        throw "Expected $Expected with an actionable diagnostic and UTC timestamp. Received $($result.state)."
    }
}
try {
    foreach($directory in $tools,$settings,(Split-Path $dll -Parent),(Split-Path $map -Parent)){
        [void][IO.Directory]::CreateDirectory($directory)
    }
    foreach($name in 'Get-CS16IntegrationStatus.ps1','CS16IntegrationProfile.ps1','CS16ClientBindings.ps1'){
        [IO.File]::Copy((Join-Path $root "tools/$name"),(Join-Path $tools $name))
    }
    Assert-State 'missing'
    $legacy=Join-Path $settings 'cs16-lobby-build.json'
    [IO.File]::WriteAllText($legacy,'{}')
    Assert-State 'legacy'
    [IO.File]::Delete($legacy)
    [IO.File]::WriteAllText($pointer,'{not json')
    Assert-State 'repair'

    # These inert byte headers exercise x86 validation without a game binary or a launch.
    $header=New-Object byte[] 256
    $header[0]=0x4d; $header[1]=0x5a; $header[0x3c]=0x80
    $header[0x80]=0x50; $header[0x81]=0x45; $header[0x84]=0x4c; $header[0x85]=1
    $header[0x98]=0x0b; $header[0x99]=1
    [IO.File]::WriteAllBytes((Join-Path $server 'hlds.exe'),$header)
    $header[0x97]=0x20
    [IO.File]::WriteAllBytes($dll,$header)
    [IO.File]::WriteAllText($map,'inert fixture map')
    $mapSha=(Get-FileHash -LiteralPath $map).Hash
    [IO.File]::WriteAllText((Join-Path $scratch 'VERSION.txt'),$version)
    [IO.File]::WriteAllText((Join-Path $scratch 'SOURCE-REVISION.txt'),$revision)
    $critical=@{'cstrike/maps/de_dust2.bsp'=$mapSha;'cstrike/dlls/mp.dll'=(Get-FileHash -LiteralPath $dll).Hash}
    $build=@{schema='reflexcore.cs16.lobby-build.v1';map_sha256=$mapSha;pilot_movement_protocol=1}
    [IO.File]::WriteAllText($manifest,(@{schema='reflexcore.cs16.integration.v1';build=$build;version=$version;
        revision=$revision;lobby_version='fixture';critical=$critical}|ConvertTo-Json -Depth 4))
    [IO.File]::WriteAllText($pointer,(@{schema='reflexcore.cs16.integration-selection.v1';slot=$slotId;
        location=(Join-Path $scratch 'profiles');manifest_sha256=(Get-FileHash -LiteralPath $manifest).Hash}|ConvertTo-Json))
    Assert-State 'verified'
    # A Beta build can only use an add-on from the exact same source revision.
    $version='0.7.1-beta.1-windows.34'
    [IO.File]::WriteAllText((Join-Path $scratch 'VERSION.txt'),$version)
    Assert-State 'repair'
    $beta=Get-Content -LiteralPath $manifest -Raw|ConvertFrom-Json
    $beta.version=$version
    [IO.File]::WriteAllText($manifest,($beta|ConvertTo-Json -Depth 4))
    $selection=Get-Content -LiteralPath $pointer -Raw|ConvertFrom-Json
    $selection.manifest_sha256=(Get-FileHash -LiteralPath $manifest).Hash
    [IO.File]::WriteAllText($pointer,($selection|ConvertTo-Json))
    Assert-State 'verified'
    [IO.File]::WriteAllText((Join-Path $scratch 'SOURCE-REVISION.txt'),('a'*40))
    Assert-State 'repair'
    [IO.File]::WriteAllText((Join-Path $scratch 'SOURCE-REVISION.txt'),$revision)
    . (Join-Path $tools 'CS16IntegrationProfile.ps1')
    $gate=Get-Cs16IntegrationMutexName $scratch
    $setup=[Threading.Mutex]::new($true,$gate)
    try { Assert-State 'verified' } finally { $setup.ReleaseMutex(); $setup.Dispose() }
    $audit=[Threading.Mutex]::new($true,($gate+'-Audit'))
    try {
        $blocked=& (Join-Path $PSHOME 'powershell.exe') -NoProfile -NonInteractive -File $status | ConvertFrom-Json
        if($blocked.state -cne 'unavailable' -or $blocked.detail -notlike '*already running*'){
            throw 'The second audit did not respect the first audit owner.'
        }
    } finally { $audit.ReleaseMutex(); $audit.Dispose() }
    $locked=[IO.File]::Open($dll,'Open','Read','None')
    try { Assert-State 'unavailable' } finally { $locked.Dispose() }
    [IO.File]::WriteAllText($map,'changed fixture map')
    Assert-State 'changes'
    [IO.File]::Delete($map)
    Assert-State 'repair'

    $studio=[Reflection.Assembly]::LoadFrom((Join-Path $root 'ui/bin/Release/net48/ReflexCore.Studio.dll'))
    $window=$studio.GetType('ReflexCore.Studio.StudioWindow',$true)
    $download=$window.GetMethod('IntegrationDownload',[Reflection.BindingFlags]'Static,NonPublic')
    $releases='https://github.com/triple6xseven/ReflexCore/releases'
    if($download.Invoke($null,@($version)) -cne "$releases/download/v$version/ReflexCore-CS16-Integration-Setup-win-x64.exe" -or
       $download.Invoke($null,@('../unrelated')) -cne $releases){throw 'Expected the matching add-on and a bounded fallback.'}
    $binding=[Reflection.BindingFlags]'Static,NonPublic'
    $invoke=$window.GetMethod('InvokeLocalPlayProcess',$binding)
    $binding=[Reflection.BindingFlags]'Instance,NonPublic'
    $powershell=Join-Path $PSHOME 'powershell.exe'
    function Assert-Outcome([string]$Arguments,[TimeSpan]$Deadline,[Threading.CancellationToken]$Token,[int]$ExitCode,[string]$Text){
        $result=$invoke.Invoke($null,@($scratch.PSObject.BaseObject,$powershell.PSObject.BaseObject,
            $Arguments.PSObject.BaseObject,$Deadline.PSObject.BaseObject,$Token.PSObject.BaseObject))
        $type=$result.GetType()
        $code=$type.GetField('ExitCode',$binding).GetValue($result)
        $detail=$type.GetField('FailureDetail',$binding).GetValue($result)
        if($code -ne $ExitCode -or $detail -notlike $Text){
            throw "Expected runner exit $ExitCode with detail matching $Text. Received exit $code and detail $detail."
        }
    }
    $sleep='-NoProfile -NonInteractive -Command "Start-Sleep -Seconds 30"'
    Assert-Outcome $sleep ([TimeSpan]::FromMilliseconds(300)) ([Threading.CancellationToken]::None) -3 '*time limit*'
    $cancel=[Threading.CancellationTokenSource]::new()
    try {
        $cancel.CancelAfter(700)
        Assert-Outcome $sleep ([TimeSpan]::FromSeconds(10)) $cancel.Token -2 '*cancelled*'
    } finally { $cancel.Dispose() }
    $blocked='-NoProfile -NonInteractive -Command "[Console]::Error.WriteLine(''PSSecurityException''); exit 1"'
    Assert-Outcome $blocked ([TimeSpan]::FromSeconds(10)) ([Threading.CancellationToken]::None) 1 '*PowerShell script policy*'
    Write-Output 'PASS CS 1.6 integration status and owned subprocess outcomes'
} finally {
    if([IO.Directory]::Exists($scratch) -and [IO.Path]::GetDirectoryName([IO.DirectoryInfo]::new($scratch).FullName) -ceq $parent){
        Remove-Item -LiteralPath $scratch -Recurse -Force
    }
}
