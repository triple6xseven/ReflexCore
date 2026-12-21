#requires -Version 5.1
# No game, global hooks, real input, screenshots or provider requests.
$ErrorActionPreference='Stop'
$tools=Join-Path $PSScriptRoot '..\tools'
Add-Type -Path @((Join-Path $tools 'ReflexCore-PracticeTarget.cs'),(Join-Path $PSScriptRoot 'SharedControlTargetFixture.cs')) -ReferencedAssemblies System.dll,System.Core.dll,System.Drawing.dll,System.Windows.Forms.dll,System.Web.Extensions.dll
. (Join-Path $tools 'ReflexCore-CS16LobbyService.ps1')
$session=[guid]::NewGuid().ToString('N')
$base=[IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\')
$root=Join-Path $base ('ReflexCore-PracticeTarget-'+$session)
$inlineSession=Join-Path $root $session
if(Test-Path -LiteralPath $root){throw 'Use a fresh fixture.'}
"Owned fixture $root"
$owner=$null
$socket=$null
try{
    $null=[IO.Directory]::CreateDirectory($inlineSession)
    $owner=[Diagnostics.Process]::GetCurrentProcess()
    $socket=[Net.Sockets.UdpClient]::new([Net.IPEndPoint]::new([Net.IPAddress]::Loopback,0))
    $OwnerProcessId=$owner.Id
    $OwnerCreationFileTime=$owner.StartTime.ToUniversalTime().ToFileTimeUtc()
    $inlineStarted=[DateTime]::UtcNow
    $port=27164
    $hostPort=$socket.Client.LocalEndPoint.Port
    $ShowLan=$false
    $file=Join-Path $inlineSession 'status.txt'
    $lines=@('schema=reflexcore.cs16.actor.v1',"actor_session=$session",'host_userid=17','host_life=4','host_team=t','learning_memory_rejected=0',
        "host_port=$hostPort",'pilot_mode=manual','pilot_link=connected')
    [IO.File]::WriteAllLines($file,$lines)
    if(!(Read-InlineActor $inlineSession $session)){throw 'Invalid actor heartbeat.'}
    # Use this process's real UDP endpoint in place of a game. No client lookup or binding changes.
    function Get-OrdinaryPlayerImage($ClientProcess){if($ClientProcess.Id -eq $PID){'owned-fixture'}}
    $id=[guid]::NewGuid().ToString('N')
    $selectedPlayer=Set-SelectedPlayerLink "$id connected $PID $OwnerCreationFileTime 17 preserve_bindings" $inlineSession $session
    if($selectedPlayer.state -cne 'sent' -or $selectedPlayer.mode -cne 'connected' -or
       $selectedPlayer.client_port -ne $hostPort -or $selectedPlayer.client_created -ne $OwnerCreationFileTime){
        throw 'Missing exact client selection'
    }
    # Publish a fresh actor heartbeat after the selection, independent of the confirmation request.
    [IO.File]::WriteAllLines($file,$lines)
    $actor=Read-InlineActor $inlineSession $session
    $server=@{server_pid=12;server_created=$OwnerCreationFileTime;endpoint='127.0.0.1:27164';startup_stage='ready'}
    Write-InlineLobbyState 'running' '' $actor $server
    [PracticeTargetFixture]::Check($inlineSession)
    foreach($signal in 'player.request','pilot-link.request','stop.signal'){
        $path=Join-Path $inlineSession $signal
        [IO.File]::WriteAllText($path,'request')
        if([PracticeTargetFixture]::Readable($inlineSession)){throw "Ignored $signal"}
        [IO.File]::Delete($path)
    }
    $status=Join-Path $inlineSession 'status.json'
    if(![PracticeTargetFixture]::Readable($inlineSession)){throw 'Heartbeat unavailable'}
    [IO.File]::SetLastWriteTimeUtc($status,[DateTime]::UtcNow.AddSeconds(-10))
    if([PracticeTargetFixture]::Readable($inlineSession)){throw 'Expired status was accepted.'}
    'PASS: process lifetime, expired status, both pending selection paths and Stop.'
    [IO.File]::WriteAllLines($file,$lines)
    $ShowLan=$true
    $lan=Set-SelectedPlayerLink "$id connected $PID $OwnerCreationFileTime 17 preserve_bindings" $inlineSession $session
    if($lan.state -cne 'sent' -or $lan.ContainsKey('client_pid') -or $lan.ContainsKey('mode')){throw 'LAN selection exposed a local tool binding'}
    'PASS: private selection and status serialization, LAN exclusion and ordinary connection preservation.'
}finally{
    if($socket){$socket.Dispose()}
    if($owner){$owner.Dispose()}
    if([IO.Path]::GetDirectoryName([IO.Path]::GetFullPath($root)) -ieq $base -and
       [IO.Path]::GetFileName($root) -ceq ('ReflexCore-PracticeTarget-'+$session) -and [IO.Directory]::Exists($root)){
        Remove-Item -LiteralPath $root -Recurse -Force
    }
}
