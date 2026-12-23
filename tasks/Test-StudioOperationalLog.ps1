[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$SettingsDir,
    [string]$Project,
    [switch]$VerifyClipboard
)
$ErrorActionPreference='Stop'
if(!$Project){$Project=Split-Path -Parent $MyInvocation.MyCommand.Path | Split-Path -Parent}
$SettingsDir=[IO.Path]::GetFullPath($SettingsDir)
if(Test-Path -LiteralPath $SettingsDir){throw 'Use a new private settings folder for this fixture.'}
[IO.Directory]::CreateDirectory($SettingsDir)|Out-Null
$env:REFLEXCORE_COMPANION_DIRECTORY=$SettingsDir
Add-Type -AssemblyName WindowsBase,PresentationCore,PresentationFramework,System.Xaml,System.Windows.Forms,WindowsFormsIntegration
$asm=[Reflection.Assembly]::LoadFrom((Join-Path $Project 'ui/bin/Release/net48/ReflexCore.Studio.dll'))
$app=[Windows.Application]::new()
$app.ShutdownMode=[Windows.ShutdownMode]::OnExplicitShutdown
$native=[Windows.Forms.TabControl]::new()
$native.TabPages.Add([Windows.Forms.TabPage]::new('Agent'))
$w=[ReflexCore.Studio.StudioWindow]::new($native,'', [Action[string]]{param($s)},[Action]{},[Func[string]]{'Fixture'},$Project)
$flags=[Reflection.BindingFlags]'Instance,NonPublic'
function Field([string]$Name){return $w.GetType().GetField($Name,$flags).GetValue($w)}
$log=Field logs
$eventType=$asm.GetType('ReflexCore.Studio.OperationalEvent')
$record=$log.GetType().GetMethod('Record',$flags)
function Emit([string]$Name){$record.Invoke($log,@([Enum]::Parse($eventType,$Name),$null,$null))}
function Press($control){$control.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Primitives.ButtonBase]::ClickEvent))}
$w.SelectPage(11)
$actions=(Field logsWorkspace).Children[0].Children[0]
if((Field logList).Items.Count -ne 1 -or (Field logList).Items[0].Component -cne 'Studio'){throw 'Studio launch record missing'}
Emit LobbyStarting
Emit LobbyWorkerFailed
$w.GetType().GetMethod('RefreshLogs',$flags).Invoke($w,@())
if((Field logList).Items.Count -ne 3){throw 'Live sources did not reach Logs'}
(Field logSeverity).SelectedItem='ERROR'
if((Field logList).Items.Count -ne 1 -or (Field logList).Items[0].Severity -cne 'ERROR'){throw 'Severity filter failed'}
(Field logSearch).Text='missing'
if((Field logList).Items.Count){throw 'Search rejected no records'}
(Field logSearch).Text='reported failure'
if((Field logList).Items.Count -ne 1){throw 'Search did not return worker error'}
(Field logComponent).SelectedItem='Studio'
if((Field logList).Items.Count){throw 'Component filter returned wrong producer'}
(Field logComponent).SelectedIndex=0
(Field logSearch).Text=''
(Field logSeverity).SelectedIndex=0
if($VerifyClipboard){
 Add-Type -TypeDefinition @"
using System.Runtime.InteropServices;
public static class LogClipboardFixture
{
    [DllImport("user32.dll")] public static extern uint GetClipboardSequenceNumber();
}
"@
 $before=[LogClipboardFixture]::GetClipboardSequenceNumber()
 $current=[Windows.Clipboard]::GetDataObject()
 if($current -and @($current.GetFormats($false)|Where-Object {$_ -notin 'Text','UnicodeText','System.String','Locale','OEMText'}).Count){
     throw 'Clipboard fixture requires an empty clipboard or plain text so the existing content can be restored.'
 }
 $oldText=if([Windows.Clipboard]::ContainsText()){[Windows.Clipboard]::GetText()}
 $lastWrite=$null
 try{
     if([LogClipboardFixture]::GetClipboardSequenceNumber() -ne $before){throw 'Clipboard changed before the fixture write.'}
     (Field logSeverity).SelectedItem='ERROR'
     (Field logList).SelectedIndex=0
     Press $actions.Children[4]
     $lastWrite=[LogClipboardFixture]::GetClipboardSequenceNumber()
     $selected=[Windows.Clipboard]::GetText()
     if($before -eq $lastWrite -or $selected -notmatch 'LobbyWorkerFailed' -or
        $selected -match 'StudioStarted'){throw 'Copy selected did not write the one filtered entry.'}
     Press $actions.Children[5]
     $lastWrite=[LogClipboardFixture]::GetClipboardSequenceNumber()
     $all=[Windows.Clipboard]::GetText()
     if($all -notmatch 'StudioStarted' -or $all -notmatch 'LobbyStarting' -or
        $all -notmatch 'LobbyWorkerFailed'){throw 'Copy all used active filters.'}
 }finally{
     if($null -ne $lastWrite -and [LogClipboardFixture]::GetClipboardSequenceNumber() -eq $lastWrite){
         if($oldText){[Windows.Clipboard]::SetText($oldText)}else{[Windows.Clipboard]::Clear()}
     }
     (Field logSeverity).SelectedIndex=0
 }
}
(Field logList).SelectedIndex=1
$previousSelection=(Field logList).SelectedItem
$actions.Children[2].IsChecked=$false
$actions.Children[1].IsChecked=$true
Emit LobbyWorkerLost
$w.GetType().GetMethod('RefreshLogs',$flags).Invoke($w,@())
if((Field logList).Items.Count -ne 3){throw 'Pause admitted new displayed events'}
$actions.Children[1].IsChecked=$false
if((Field logList).Items.Count -ne 4){throw 'Refresh missed events collected while paused'}
if((Field logList).SelectedItem -ne $previousSelection){throw 'Live append reset selection'}
Press $actions.Children[3]
if((Field logList).Items.Count){throw 'Clear view did not clear displayed events'}
$snapshot=$log.GetType().GetMethod('Snapshot',$flags)
if(@($snapshot.Invoke($log,@())).Count -ne 4){throw 'Clear view erased retained evidence'}
# A partial save must not erase unrelated settings when the current file
# cannot be merged. Exercise the normal checkbox and observe the actual file.
$prefPath=Join-Path $SettingsDir 'studio-logging.json'
[IO.File]::WriteAllText($prefPath, '{"other":"keep"')
$original=[IO.File]::ReadAllBytes($prefPath)
$actions.Children[0].IsChecked=$false
if(!$actions.Children[0].IsChecked -or (Field logFeedback).Text -ne 'Could not save logging preference.' -or
   [Convert]::ToBase64String([IO.File]::ReadAllBytes($prefPath)) -cne [Convert]::ToBase64String($original)){
    throw 'A partial save replaced malformed preferences or reported success.'
}
[IO.File]::WriteAllText($prefPath, '{"other":"keep"}')
$actions.Children[0].IsChecked=$false
Emit LobbyHeartbeatLost
if(@($snapshot.Invoke($log,@())).Count -ne 4){throw 'Disabled logging retained a message'}
$prefs=Get-Content -Raw -LiteralPath (Join-Path $SettingsDir 'studio-logging.json')|ConvertFrom-Json
if($prefs.enabled -ne $false -or $prefs.other -cne 'keep'){throw 'Logging preference did not merge after repair'}
$actions.Children[0].IsChecked=$true
for($i=0;$i -lt 600;$i++){Emit LobbyHeartbeatLost}
if(@($snapshot.Invoke($log,@())).Count -ne 512){throw 'Log exceeded bounded buffer'}
if($log.GetType().GetProperty('Dropped',$flags).GetValue($log) -ne 92){throw 'Dropped events were not counted'}
# Use an owned in-process handle and status file to exercise the exact Studio
# reader without launching HLDS or reading any real game logs.
$lobby=Field csLobby
$lobbyType=$lobby.GetType()
$session=Join-Path $SettingsDir 'fixture-session'
[IO.Directory]::CreateDirectory($session)|Out-Null
$status=Join-Path $session 'status.json'
$workerField=$lobbyType.GetField('worker',$flags)
$worker=[Diagnostics.Process]::GetCurrentProcess()
$workerField.SetValue($lobby,$worker)
$lobbyType.GetField('session',$flags).SetValue($lobby,$session)
$refresh=$lobbyType.GetMethod('Refresh',$flags)
try{
 $packet=@{schema='reflexcore.cs16.lobby-status.v1';session='wrong-session';state='failed';detail='private-fixture-sentinel'}
 $packet|ConvertTo-Json -Compress|Set-Content -LiteralPath $status -Encoding UTF8
 $refresh.Invoke($lobby,@())
 if($log.GetType().GetProperty('Dropped',$flags).GetValue($log) -ne 92){throw 'Foreign worker event admitted'}
 $packet.session='fixture-session'
 $packet.diagnostic_id='filesystem_mount_assertion'
 $packet|ConvertTo-Json -Compress|Set-Content -LiteralPath $status -Encoding UTF8
 $refresh.Invoke($lobby,@())
 $recent=@($snapshot.Invoke($log,@()))[-1]
 if($recent.Line -notmatch 'filesystem_stdio.dll assertion' -or $recent.Line -match 'private-fixture-sentinel'){
     throw 'Expected bounded diagnostic or raw worker text was handled incorrectly.'
 }
 $refresh.Invoke($lobby,@())
 if($log.GetType().GetProperty('Dropped',$flags).GetValue($log) -ne 93){throw 'Repeated packet duplicated event'}
 $w.ObserveTrayReport('one','queue','queue','t1','')
 $w.ObserveTrayReport('one','queue','queue','t1','')
 $w.ObserveTrayReport('one','none','queue','t1','t2')
 $w.ObserveTrayReport('one','none','queue','t1','t2')
 $w.ObserveTrayReport('two','none','private-fixture-sentinel','t3','')
 $w.GetType().GetMethod('RefreshLogs',$flags).Invoke($w,@())
 (Field logComponent).SelectedItem='Tray'
 $rows=(Field logList).Items
 if($rows.Count -ne 3 -or $rows[0].Line -notmatch 'TrayQueueDelayed' -or
    $rows[1].Line -notmatch 'TrayStatusRetried' -or $rows[2].Line -notmatch 'TrayRecovered' -or
    ($rows.Line -join '') -match 'private-fixture-sentinel'){throw 'Tray status was duplicated, unfiltered or unsanitized'}
}finally{
 $workerField.SetValue($lobby,$null)
 $worker.Dispose()
 $w.Close()
 $app.Shutdown()
}
'PASS: WPF Logs filters, pause, clear, persisted preference, disabled logging, bounded retention, and session-bound diagnostic redaction.'
