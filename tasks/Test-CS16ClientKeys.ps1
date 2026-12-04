#requires -Version 5.1
$ErrorActionPreference='Stop'
$runtime=Split-Path $PSScriptRoot -Parent
$launcher=Join-Path $runtime 'tools/ReflexCore-CS16Lobby.ps1'
$originalLocal=$env:LOCALAPPDATA
$temp=[IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\')
$token=[guid]::NewGuid().ToString('N')
$fixture=Join-Path $temp ('ReflexCore-ClientKeys-'+$token)
$client=Join-Path $fixture 'hl.exe'
$game=Join-Path $fixture 'cstrike'
$names=@('config.cfg','userconfig.cfg','reflexcore-lobby.cfg','reflexcore_lobby.cfg')
function Assert-KeyTest([bool]$Value,[string]$Message){if(!$Value){throw $Message}}
try{
    $env:LOCALAPPDATA=Join-Path $fixture 'appdata'
    [void][IO.Directory]::CreateDirectory($game)
    [IO.File]::WriteAllText($client,'disposable client identity')
    $before=@{}
    foreach($name in $names){
        $file=Join-Path $game $name
        $bytes=[Text.Encoding]::GetEncoding(1252).GetBytes(("// "+[char]0xE9+" "+$name+"`r`nbind F9 old_action"))
        [IO.File]::WriteAllBytes($file,$bytes)
        $before[$name]=(Get-FileHash -LiteralPath $file).Hash
    }
    & $launcher -InstallKeys -Client $client
    foreach($name in $names){
        $backup=(Join-Path $game $name)+'.reflex-'+$before[$name]+'.bak'
        Assert-KeyTest ((Get-FileHash -LiteralPath $backup).Hash -ceq $before[$name]) ('Original backup mismatch: '+$name)
    }
    $cfg=Join-Path $game 'userconfig.cfg'
    [byte[]]$result=[IO.File]::ReadAllBytes($cfg)
    $original=[IO.File]::ReadAllBytes(($cfg+'.reflex-'+$before['userconfig.cfg']+'.bak'))
    Assert-KeyTest ([Convert]::ToBase64String($result,0,$original.Length) -ceq [Convert]::ToBase64String($original)) 'User binding bytes changed.'
    $expected=(Get-FileHash -LiteralPath (Join-Path $runtime 'games/cs16-practice/reflexcore-lobby.cfg')).Hash
    Assert-KeyTest ((Get-FileHash -LiteralPath (Join-Path $game 'reflexcore-lobby.cfg')).Hash -ceq $expected) 'Published bindings were not selected.'
    Assert-KeyTest ([IO.File]::ReadAllText((Join-Path $game 'reflexcore_lobby.cfg')).Trim() -ceq 'exec reflexcore-lobby.cfg') 'GoldSrc startup did not get a compatible cfg entry point.'
    Assert-KeyTest ((Get-FileHash -LiteralPath (Join-Path $game 'config.cfg')).Hash -ceq $before['config.cfg']) 'Current config changed.'
    & $launcher -InstallKeys -Client $client
    Assert-KeyTest (@(Get-ChildItem -LiteralPath $game -Filter '*.bak').Count -eq $names.Count) 'Reinstall produced duplicate backups.'
    Assert-KeyTest (@(Select-String -LiteralPath $cfg -Pattern '^exec reflexcore-lobby\.cfg$').Count -eq 1) 'Expected one key loader.'
    $bad=(Join-Path $game 'config.cfg')+'.reflex-'+$before['config.cfg']+'.bak'
    [IO.File]::WriteAllText($bad,'damaged previous backup')
    $blocked=$false
    try{& $launcher -InstallKeys -Client $client}catch{$blocked=$_.Exception.Message -like '*saved client backup differs*'}
    Assert-KeyTest $blocked 'Install accepted a corrupted backup.'
    'PASS: original bytes, recovery copies, active key file, repeat installation and corrupt backup refusal.'
}finally{
    $env:LOCALAPPDATA=$originalLocal
    if([IO.Path]::GetDirectoryName([IO.Path]::GetFullPath($fixture)) -ieq $temp -and
        [IO.Path]::GetFileName($fixture) -ceq ('ReflexCore-ClientKeys-'+$token) -and [IO.Directory]::Exists($fixture)){
        Remove-Item -LiteralPath $fixture -Recurse -Force
    }
}
