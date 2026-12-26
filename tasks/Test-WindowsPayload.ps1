#Requires -Version 5.1
# Exercise the exact copy and evidence operations used by both packaging and
# hosted Setup qualification, without compiling, installing or networking.
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
. (Join-Path $root 'tools/ReflexCore-WindowsPayload.ps1')
$owned=Join-Path ([IO.Path]::GetTempPath()) ('reflex-payload-'+[guid]::NewGuid().ToString('N'))
if(Test-Path -LiteralPath $owned){throw 'Choose a new payload fixture path.'}
[void][IO.Directory]::CreateDirectory($owned)
$source=Join-Path $owned 'source checkout'
$staged=Join-Path $owned 'package staging'
$installed=Join-Path $owned 'managed installation'
function New-File([string]$Path,[string]$Content){
    [void][IO.Directory]::CreateDirectory((Split-Path $Path -Parent))
    [IO.File]::WriteAllText($Path,$Content)
}
function Expect-Refusal([scriptblock]$Action,[string]$Message){
    try { & $Action }
    catch {
        if($_.Exception.Message -cne $Message){throw}
        return
    }
    throw "Accepted invalid payload: $Message"
}
function Check-Inventory([object[]]$Actual,[System.Collections.IDictionary]$Expected){
    if($Actual.Count -ne $Expected.Count){throw "Unexpected payload count $($Actual.Count) vs $($Expected.Count)"}
    foreach($copy in $Actual){
        if(!$Expected.Contains($copy.Relative) -or $copy.Source -cne $Expected[$copy.Relative]){
            throw "Unexpected payload copy $($copy.Source) -> $($copy.Relative)"
        }
    }
}
function Read-FixtureData([string]$Directory){
    # Compare names, exact bytes and modification times, not just file counts.
    $files=@(Get-ChildItem -LiteralPath $Directory -Recurse -File -Force | Sort-Object FullName)
    ($files | ForEach-Object {
        '{0}|{1}|{2}' -f $_.FullName.Substring($Directory.Length),$_.LastWriteTimeUtc.Ticks,(Get-FileHash -LiteralPath $_.FullName).Hash
    }) -join "`n"
}
try {
    [void][IO.Directory]::CreateDirectory($source)
    & git -C $source init -q --template=
    if($LASTEXITCODE){throw 'Cannot create disposable Git fixture.'}
    # Inventory the real tracked skills independently of the packaging selector.
    $skills=@(& git -C $root ls-files -- ':(glob)plugins/reflexcore/skills/*/SKILL.md')
    if($LASTEXITCODE -or !$skills.Count){throw 'Missing source plugin skills.'}
    $manifest='plugins/reflexcore/.codex-plugin/plugin.json'
    $bridgeFiles=@($manifest,'tools/ReflexCore-Mcp.ps1','tools/ReflexCore-Queue.cs','tools/ReflexCore-Mcp.cs','tools/ReflexCore-McpLab.cs','tools/ReflexCore-OracleObservationProtocol.cs')+$skills
    $shared=@('README.md','CHANGELOG.md','LICENSE','SECURITY.md','Cargo.toml','Cargo.lock',
        'docs/Help.md',("docs/Caf$([char]0xE9) note.md"),'ui/Fonts/catalog.json','ui/Fonts/Licenses/example.txt',
        'browser/chrome/popup.js','browser/chrome/next-module.js','plugins/reflexcore/plugin.json',
        '.agents/plugins/marketplace.json','companion3d/.gitignore','tools/helper.ps1','tasks/verify.ps1',
        'src/main.rs','examples/example.ps1','games/lab/fixture.json','assets/icon.ico','sandbox/probe.ps1','packaging/setup.cs')+$bridgeFiles
    $font='ui/Fonts/example.ttf'
    $reservation='data/private/mcp-submissions/0123456789abcdef0123456789abcdef.claim'
    $pending='data/bridge/pending/0123456789abcdef0123456789abcdef.job'
    $excluded=@('tests/test.py','private/secret.txt','data/settings.json',$reservation,$pending,'.github/workflows/build.yml',
        '.agents/skills/private/README.md','experiments/engine/src/main.rs','.agents/plugins/unrelated.json')
    foreach($name in $shared+@($font)+$excluded){New-File (Join-Path $source $name) $name}
    foreach($name in $bridgeFiles){[IO.File]::Copy((Join-Path $root $name),(Join-Path $source $name),$true)}
    & git -C $source add -f -- .
    if($LASTEXITCODE){throw 'Cannot stage disposable Git fixture.'}
    New-File (Join-Path $source 'browser/chrome/untracked.js') 'not shipped'
    $sameBinaries=@('target/release/reflexcore.exe','target/release/reflex-vision-capture.exe',
        'target/release/reflex-strategy-field.exe','target/release/reflex-strategy-contour.exe',
        'target/release/reflex-observer.exe','ui/bin/Release/net48/ReflexCore.Studio.dll')
    foreach($file in $sameBinaries){New-File (Join-Path $source $file) $file}
    $hostFiles=@('ReflexCore.StudioHost.exe','ReflexCore.StudioHost.exe.config')
    foreach($file in $hostFiles){New-File (Join-Path $source "tools/bin/Release/net48/$file") $file}
    $crate=Join-Path $owned 'registry/example-1.2.3'
    $licenseNames=@('LICENSE','COPYRIGHT.txt','NOTICE-MIT')
    foreach($file in $licenseNames+@('Cargo.toml','src/lib.rs','README.md')){New-File (Join-Path $crate $file) $file}
    $packages=@([pscustomobject]@{source='registry+fixture';name='example';version='1.2.3';manifest_path=(Join-Path $crate 'Cargo.toml')},
        [pscustomobject]@{source=$null;name='local';version='0.1.0';manifest_path=(Join-Path $source 'Cargo.toml')})
    $expected=[ordered]@{}
    foreach($file in $shared+$sameBinaries){$expected[$file]=Join-Path $source $file}
    $expected['ui/bin/Release/net48/Fonts/example.ttf']=Join-Path $source $font
    $expected['ui/bin/Release/net48/Fonts/catalog.json']=Join-Path $source 'ui/Fonts/catalog.json'
    foreach($file in $hostFiles){$expected["ui/bin/Release/net48/$file"]=Join-Path $source "tools/bin/Release/net48/$file"}
    foreach($file in $licenseNames){$expected["runtime/licenses/example-1.2.3/$file"]=Join-Path $crate $file}
    $copies=@(Get-ReflexWindowsPayloadCopies $source $packages)
    Check-Inventory $copies $expected
    $evidence=@(Get-ReflexWindowsPayloadEvidence $copies)
    Copy-ReflexWindowsPayloadFiles $staged $copies
    Assert-ReflexWindowsPayloadEvidence $staged $evidence
    if(Test-Path -LiteralPath (Join-Path $staged 'data')){throw 'Private runtime data shipped in payload.'}
    # Qualify the same mapping after an independent move to a directory with
    # a different root name and Windows-style managed inventory separators.
    [IO.Directory]::Move($staged,$installed)
    $record=@($expected.Keys | ForEach-Object {$_.Replace('/','\')})
    New-File (Join-Path $installed 'data/settings.json') 'existing user data'
    New-File (Join-Path $installed $reservation) 'existing private reservation'
    New-File (Join-Path $installed $pending) 'existing pending review'
    $data=Join-Path $installed 'data'
    $before=Read-FixtureData $data
    Assert-ReflexWindowsPayloadEvidence $installed $evidence -ManagedFiles $record
    # Pin a second immutable source inventory with deliberately different bytes
    # under the same visible plugin version. These scratch files are never run.
    $previousCopies=@(foreach($copy in $copies){
        if($bridgeFiles -cnotcontains $copy.Relative){$copy;continue}
        $previous=Join-Path (Join-Path $owned 'previous source') $copy.Relative
        [void][IO.Directory]::CreateDirectory((Split-Path $previous -Parent))
        $bytes=[IO.File]::ReadAllBytes($copy.Source)
        $lastLf=[Array]::LastIndexOf($bytes,[byte]10)
        if($lastLf -ge 0){$bytes[$lastLf]=32}else{$bytes=[byte[]]($bytes+32)}
        [IO.File]::WriteAllBytes($previous,$bytes)
        [pscustomobject]@{Source=$previous;Relative=$copy.Relative}
    })
    $previousEvidence=@(Get-ReflexWindowsPayloadEvidence $previousCopies)
    foreach($copy in $previousCopies){
        if($bridgeFiles -cnotcontains $copy.Relative){continue}
        $target=Join-Path $installed $copy.Relative
        [IO.File]::Copy($copy.Source,$target,$true)
        Expect-Refusal { Assert-ReflexWindowsPayloadEvidence $installed $evidence -ManagedFiles $record } "Payload bytes differ for $($copy.Relative)"
        [IO.File]::Copy((Join-Path $source $copy.Relative),$target,$true)
    }
    if((Read-FixtureData $data) -cne $before){throw 'Mixed-version verification changed runtime data.'}
    # Model restoring only the older managed files, not a Setup or live rollback.
    Copy-ReflexWindowsPayloadFiles $installed $previousCopies
    Assert-ReflexWindowsPayloadEvidence $installed $previousEvidence -ManagedFiles $record
    $manifestPath=Join-Path $installed $manifest
    if((Get-Content -Raw -LiteralPath $manifestPath | ConvertFrom-Json).version -cne
       (Get-Content -Raw -LiteralPath (Join-Path $source $manifest) | ConvertFrom-Json).version){throw 'Expected identical version labels.'}
    if((Read-FixtureData $data) -cne $before){throw 'Restoring previous payload files changed runtime data.'}
    Copy-ReflexWindowsPayloadFiles $installed $copies
    Assert-ReflexWindowsPayloadEvidence $installed $evidence -ManagedFiles $record
    if((Read-FixtureData $data) -cne $before){throw 'Restoring current payload files changed runtime data.'}
    foreach($file in @('ui/bin/Release/net48/Fonts/example.ttf','ui/bin/Release/net48/ReflexCore.StudioHost.exe.config',
        'runtime/licenses/example-1.2.3/NOTICE-MIT','docs/Help.md','browser/chrome/next-module.js')){
        $path=Join-Path $installed $file
        $bytes=[IO.File]::ReadAllBytes($path)
        [IO.File]::Delete($path)
        Expect-Refusal { Assert-ReflexWindowsPayloadEvidence $installed $evidence } "Missing payload file: $file"
        [IO.File]::WriteAllBytes($path,[byte[]]::new($bytes.Length))
        Expect-Refusal { Assert-ReflexWindowsPayloadEvidence $installed $evidence } "Payload bytes differ for $file"
        [IO.File]::WriteAllBytes($path,$bytes)
        $incomplete=@($record | Where-Object { $_ -cne $file.Replace('/','\') })
        Expect-Refusal { Assert-ReflexWindowsPayloadEvidence $installed $evidence -ManagedFiles $incomplete } "Missing managed payload record: $file"
    }
    Assert-ReflexWindowsPayloadEvidence $installed $evidence -ManagedFiles $record
    if((Read-FixtureData $data) -cne $before){throw 'Payload checks changed runtime data.'}
    $duplicate=Join-Path $owned 'registry/duplicate-1.0.0'
    New-File (Join-Path $duplicate 'LICENSE') 'license'
    $dependency=[pscustomobject]@{source='registry+fixture';name='duplicate';version='1.0.0';manifest_path=(Join-Path $duplicate 'Cargo.toml')}
    Expect-Refusal { Get-ReflexWindowsPayloadCopies $source @($dependency,$dependency) | Out-Null } 'Conflicting Windows payload destination: runtime/licenses/duplicate-1.0.0/LICENSE'
    [IO.File]::Delete((Join-Path $source 'docs/Help.md'))
    Expect-Refusal { Get-ReflexWindowsPayloadEvidence $copies | Out-Null } 'Missing package source for docs/Help.md'
    Expect-Refusal { Copy-ReflexWindowsPayloadFiles $staged $copies } 'Missing package source for docs/Help.md'
    Write-Output "PASS: exact $($copies.Count)-file payload; rejected $($bridgeFiles.Count) mixed Bridge inputs including $($skills.Count) skills; previous and current payloads verified without changing private runtime data."
} finally {
    if((Get-Item -LiteralPath $owned -Force).Attributes -band [IO.FileAttributes]::ReparsePoint){throw 'Payload fixture path changed.'}
    # Git marks loose objects read-only on Windows. The owned fixture has no
    # user data; force removal of its exact, newly created directory only.
    Remove-Item -LiteralPath $owned -Recurse -Force -ErrorAction Stop
    if(Test-Path -LiteralPath $owned){throw 'Payload fixture cleanup incomplete.'}
}
