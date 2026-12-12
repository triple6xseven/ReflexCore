#requires -Version 5.1
param(
    [Parameter(Mandatory)][ValidateSet('Enable','Disable')][string]$Action,
    [Parameter(Mandatory)][ValidatePattern('^[a-p]{32}$')][string]$ExtensionId,
    [Parameter(Mandatory)][string]$RuntimeRoot
)
$ErrorActionPreference='Stop'
$ExtensionId=$ExtensionId.ToLowerInvariant()
$hostName='com.reflexcore.chrome_local_page'
$name="Software\Google\Chrome\NativeMessagingHosts\$hostName"
$native=(Resolve-Path -LiteralPath (Join-Path $RuntimeRoot 'target/release/reflexcore.exe')).ProviderPath
$userBase=Join-Path $env:LOCALAPPDATA 'ReflexCore'
if(!(Test-Path -LiteralPath $userBase -PathType Container)){
    throw 'Open Studio once or prepare its normal local data directory before enabling the Chrome host.'
}
foreach($item in $userBase,$native){
    if((Get-Item -LiteralPath $item -Force).Attributes -band [IO.FileAttributes]::ReparsePoint){
        throw 'The Chrome host requires an ordinary local installation and manifest directory.'
    }
}
$manifest=Join-Path $userBase 'chrome-local-page-host.json'
$expected=[ordered]@{
    name=$hostName
    description='ReflexCore Studio Chrome heading skill'
    path=$native
    type='stdio'
    allowed_origins=@("chrome-extension://$ExtensionId/")
}|ConvertTo-Json -Compress
$encoding=[Text.UTF8Encoding]::new($false)
function Confirm-OwnedManifest {
    if(!(Test-Path -LiteralPath $manifest -PathType Leaf) -or
        ((Get-Item -LiteralPath $manifest -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        [IO.File]::ReadAllText($manifest) -cne $expected){
        throw 'The Chrome host manifest belongs to a different setup.'
    }
}
$root=[Microsoft.Win32.RegistryKey]::OpenBaseKey('CurrentUser','Registry64')
try {
    foreach($view in 'Registry32','Registry64'){
        $machine=[Microsoft.Win32.RegistryKey]::OpenBaseKey('LocalMachine',$view)
        try {
            $other=$machine.OpenSubKey($name)
            if($other){$other.Dispose();throw 'A system-wide host with this name already exists.'}
        } finally {$machine.Dispose()}
    }
    $current=$root.OpenSubKey($name)
    if($current){
        try {
            $keys=@($current.GetValueNames())
            $same=$keys.Count -eq 1 -and $keys[0] -ceq '' -and
                $current.GetValue('') -ceq $manifest -and $current.SubKeyCount -eq 0
        } finally {$current.Dispose()}
        if(!$same){throw 'The existing Chrome host belongs to a different setup.'}
        Confirm-OwnedManifest
        if($Action -eq 'Disable'){
            $root.DeleteSubKey($name,$true)
            [IO.File]::Delete($manifest)
        }
    } else {
        $view32=[Microsoft.Win32.RegistryKey]::OpenBaseKey('CurrentUser','Registry32')
        try {
            $opposite=$view32.OpenSubKey($name)
            if($opposite){$opposite.Dispose();throw 'An existing 32-bit Chrome host uses this name.'}
        } finally {$view32.Dispose()}
        if(Test-Path -LiteralPath $manifest){
            Confirm-OwnedManifest
            if($Action -eq 'Disable'){[IO.File]::Delete($manifest)}
        } elseif($Action -eq 'Enable'){
            $file=[IO.File]::Open($manifest,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
            try {
                $bytes=$encoding.GetBytes($expected)
                $file.Write($bytes,0,$bytes.Length)
                $file.Flush()
            } finally {$file.Dispose()}
        }
        if($Action -eq 'Enable'){
            $key=$root.CreateSubKey($name)
            try {
                if($key.ValueCount -ne 0 -or $key.SubKeyCount -ne 0){throw 'The Chrome host appeared during setup.'}
                $key.SetValue('',$manifest,'String')
                if($key.GetValue('') -cne $manifest){throw 'The Chrome host registration did not verify.'}
            } finally {$key.Dispose()}
        }
    }
    [ordered]@{host=$hostName;enabled=$Action -eq 'Enable';extension_id=$ExtensionId}|ConvertTo-Json -Compress
} finally {$root.Dispose()}
