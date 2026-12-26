[CmdletBinding()]
param([switch]$WorldStateQualification,[switch]$CrashComposition,[switch]$CrashDuringTerminalMove,[switch]$CompareComposition,[switch]$CompareManualComposition,[switch]$NotepadFocus,[switch]$Benchmark,[switch]$Mcp,[string]$CompareMcpReaders,[switch]$Composition,[switch]$BackgroundCompositionOnly,[ValidateRange(1,30)][int]$Sessions=4,
      [ValidateRange(1,30)][int]$WarmRuns=5,[string]$MetricsFile,[switch]$RequireOllamaStopped,
      [ValidateSet('intact','absent','partial','foreign-same-bytes','changed','legacy','busy','swapped','torn','no-receipt','wrong-attempt','alias')][string]$CrashEffect='intact')
$ErrorActionPreference='Stop'
if($PSBoundParameters.ContainsKey('CrashEffect') -and !($CrashComposition -or $CrashDuringTerminalMove)){
    throw 'CrashEffect requires a composition crash fixture'
}
if($CrashEffect -eq 'no-receipt' -and $CrashDuringTerminalMove){throw 'Use the worker boundary to simulate missing completion'}
if($CrashEffect -in 'partial','swapped','torn' -and $WorldStateQualification){throw 'Partial readback requires two planned outputs'}
if($BackgroundCompositionOnly -and !($Mcp -and $Composition)){throw 'BackgroundCompositionOnly requires -Mcp -Composition'}
$root=Split-Path $PSScriptRoot -Parent
# A separate MCP launcher compiles its own queue reader. Check those bytes
# before exercising the reviewed sources. Never run code from the supplied directory.
$readerFiles=@('ReflexCore-Mcp.ps1','ReflexCore-Mcp.cs','ReflexCore-McpLab.cs','ReflexCore-OracleObservationProtocol.cs','ReflexCore-Queue.cs')
if($PSBoundParameters.ContainsKey('CompareMcpReaders')){
    if(!$Mcp -or $CompareMcpReaders -notmatch '^[A-Za-z]:[\\/]' -or $CompareMcpReaders.Substring(2).Contains(':')){
        throw 'Use -Mcp -CompareMcpReaders with an absolute local launcher folder.'
    }
    $readerRoot=[IO.Path]::GetFullPath($CompareMcpReaders)
    $tools=Join-Path $readerRoot 'tools'
    foreach($part in $readerRoot,$tools){
        $folderInfo=Get-Item -LiteralPath $part -Force
        if(!$folderInfo.PSIsContainer -or ($folderInfo.Attributes -band [IO.FileAttributes]::ReparsePoint)){
            throw 'MCP reader comparison needs a regular launcher directory.'
        }
    }
    foreach($name in $readerFiles){
        $inputFile=Get-Item -LiteralPath (Join-Path $tools $name) -Force
        $reference=Get-Item -LiteralPath (Join-Path $root "tools/$name")
        if($inputFile.PSIsContainer -or ($inputFile.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
           $inputFile.Length -ne $reference.Length -or
           (Get-FileHash -LiteralPath $inputFile.FullName).Hash -cne (Get-FileHash -LiteralPath $reference.FullName).Hash){
            throw "MCP reader mismatch in $name. Check the launcher and runtime revisions before connecting."
        }
    }
    Write-Host 'The four MCP queue reader files matched on disk. Check a fresh process separately.'
}
if($Mcp){
    # Pure typed receipt regression runs before any worker fixture.
    & (Join-Path $PSScriptRoot 'Test-RetainedReceipts.ps1')
    & (Join-Path $PSScriptRoot 'Test-McpRuntimeDiscovery.ps1')
    & (Join-Path $PSScriptRoot 'Test-McpPresetReadiness.ps1')
    & (Join-Path $PSScriptRoot 'Test-McpConnectionEvidence.ps1')
    & (Join-Path $PSScriptRoot 'Test-McpTaskLifecycle.ps1')
    & (Join-Path $PSScriptRoot 'Test-McpSubmissionReplay.ps1')
    & (Join-Path $PSScriptRoot 'Test-McpSubmissionLookup.ps1')
    & (Join-Path $PSScriptRoot 'Test-McpReconnectRecovery.ps1')
    & (Join-Path $PSScriptRoot 'Test-CombinedMcpEvidence.ps1')
}
$temp=[IO.Path]::GetTempPath()
$fixture=Join-Path $temp ('ReflexHandoff-'+[guid]::NewGuid().ToString('N'))
$folder=Join-Path $fixture 'folder'
$list=Join-Path $fixture 'checklist.json'
$bridge=Join-Path $fixture 'data/bridge'
$observations=New-Object System.Collections.ArrayList
function Require($condition,$reason){if(!$condition){throw $reason}}
function Read-CrashOutput([string]$Name) {
    $path=Join-Path $folder $Name
    try {
        $attributes=[IO.File]::GetAttributes($path)
        Require (!(($attributes -band [IO.FileAttributes]::ReparsePoint) -or ($attributes -band [IO.FileAttributes]::Directory))) 'Crash output is not an ordinary file'
        $reader=[IO.File]::Open($path,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
    } catch {
        if($_.Exception.GetBaseException() -is [IO.FileNotFoundException]){return $null}
        throw
    }
    try {
        return [ReflexQueueFixtureOutput]::Read($reader)
    } finally {$reader.Dispose()}
}
function Write-CrashMetrics($observation) {
    if(!$MetricsFile){return}
    $writer=[IO.StreamWriter]::new([IO.File]::Open($MetricsFile,'CreateNew','Write','None'))
    try{$writer.Write(($observation | ConvertTo-Json -Depth 6))}finally{$writer.Dispose()}
}
function Check-Offline {
    if($RequireOllamaStopped){Require (!(Get-Process -Name ollama -ErrorAction SilentlyContinue)) 'Ollama server must be stopped for this measurement'}
}
function Checklist($entries) {
    $doc=@{schema='reflexcore.handoff.checklist.v1';name='Synthetic handoff';files=@($entries)}
    [IO.File]::WriteAllText($list,($doc|ConvertTo-Json -Depth 5))
}
function Open-Tray {
    $script:tray=$constructor.Invoke([object[]]@([string]$fixture,$true))
}
function Close-Tray {
    if($script:tray){
        [void]$type.GetMethod('ExitTray',[Reflection.BindingFlags]'Instance,NonPublic').Invoke($tray,@())
        $tray.Dispose();$script:tray=$null
    }
}
function Terminal-Job([string]$id,[switch]$Attempt) {
    $timer=[Diagnostics.Stopwatch]::StartNew()
    do {
        [void]$pump.Invoke($tray,@())
        $file=@([IO.Directory]::GetFiles((Join-Path $bridge 'queue-history'),"$id.*"))
        if($file.Count){break}
        Start-Sleep -Milliseconds 20
    }while($timer.Elapsed.TotalSeconds -lt 30)
    Require ($file.Count -eq 1) 'Queue did not publish exactly one terminal history entry'
    $lines=[IO.File]::ReadAllLines($file[0]);Require ($lines.Length -eq 3) 'Missing terminal receipt'
    $r=$lines[2]|ConvertFrom-Json
    Require ($r.task_id -ceq $id -and ($Attempt -or $r.run_id -ceq $id)) 'Foreign or missing receipt'
    return $r
}
function Stop-AfterWorkerExit([string]$id) {
    $activeField=$type.GetField('active',[Reflection.BindingFlags]'Instance,NonPublic')
    $jobField=$type.GetField('activeJob',[Reflection.BindingFlags]'Instance,NonPublic')
    $timer=[Diagnostics.Stopwatch]::StartNew()
    do{
        [void]$pump.Invoke($tray,@())
        $process=$activeField.GetValue($tray)
        if($process){break}
        Start-Sleep -Milliseconds 20
    }while($timer.Elapsed.TotalSeconds -lt 10)
    Require ($process -and [IO.Path]::GetFileNameWithoutExtension($jobField.GetValue($tray)) -ceq $id) 'Wrong or missing worker'
    Require ($process.WaitForExit(15000) -and $process.ExitCode -eq 0) 'The real worker did not succeed before Stop'
    Require ($store.Request($id,'cancel')) 'Stop was not accepted before terminal publication'
    $receipt=Terminal-Job $id
    $row=[ReflexCore.Bridge.QueueStore]::new($fixture).Snapshot()|Where-Object Id -ceq $id
    Require ($row.State -ceq 'cancelled' -and $receipt.outcome -ceq 'cancelled' -and
        $receipt.verification -ceq 'verified' -and $receipt.reason -ceq 'cancelled_effect_verified') 'Stop or verified effect was lost'
    return $receipt
}
function Run-Job([string]$report,[string]$expectedOutcome) {
    Check-Offline
    $id=$store.SubmitHandoff($folder,$list,$report)
    $r=Terminal-Job $id
    Require ($r.stage -ceq 'handoff') 'Incorrect stage'
    Require ($r.outcome -ceq $expectedOutcome) ("Unexpected outcome: "+$r.outcome+"/"+$r.reason)
    Require ($r.metrics.model_calls -eq 0 -and $null -ne $r.metrics.worker_startup_us) 'Missing or invalid worker measurement'
    Require (!$r.PSObject.Properties['path'] -and !$r.PSObject.Properties['folder'] -and !$r.PSObject.Properties['checklist']) 'Private input in shared receipt'
    Require (!(Test-Path -LiteralPath (Join-Path $fixture "data/private/handoff/$id.json"))) 'Private request retained'
    if($r.outcome -ceq 'verified'){Require ($r.verification -ceq 'verified' -and $r.reason -ceq 'disk_readback') 'Unverified receipt'}
    Check-Offline
    return $r
}
function Evaluate($report,$receipt,$entries,$states,$verdict) {
    $doc=[IO.File]::ReadAllText($report)|ConvertFrom-Json
    Require ($doc.schema -ceq 'reflexcore.handoff.report.v1' -and $doc.run_id -ceq $receipt.run_id) 'Wrong report'
    Require ($doc.verdict -ceq $verdict -and $doc.results.Count -eq $entries.Count -and $doc.checklist.files.Count -eq $entries.Count) 'Wrong verdict or count'
    for($i=0;$i -lt $entries.Count;$i++){
        Require ($doc.checklist.files[$i].path -ceq $entries[$i].path -and $doc.checklist.files[$i].sha256 -ceq $entries[$i].sha256) 'Checklist changed'
        Require ($doc.results[$i].status -ceq $states[$i]) 'Wrong observation'
        if($entries[$i].sha256 -and $states[$i] -in 'present','mismatched'){
            $actual=(Get-FileHash -LiteralPath (Join-Path $folder $entries[$i].path)).Hash
            Require ($doc.results[$i].observed_sha256 -ieq $actual) 'Digest disagrees with external evaluator'
        }
    }
}
try{
    foreach($d in 'folder','tools','tasks','target/release','data/bridge/queue-history'){
        [void][IO.Directory]::CreateDirectory((Join-Path $fixture $d))
    }
    foreach($f in 'tasks/compose-text.ps1','tools/ReflexCore-Fixture.ps1','tools/ReflexCore-VisionHost.cs','tools/ReflexCore-VisionLoop.ps1','tools/ReflexCore-NotepadReceipt.ps1','tools/ReflexCore-SkillMemory.ps1','tools/ReflexCore-QueuedWorker.ps1','tools/ReflexCore-ExtensionRename.cs','tasks/rename-extensions.ps1','tasks/verify-handoff.ps1','target/release/reflexcore.exe'){
        Copy-Item -LiteralPath (Join-Path $root $f) -Destination (Join-Path $fixture $f)
    }
    $sources=@('Queue','Supervisor','Tray','ExtensionRename','ResourceCounters','Companion','WidgetPreferences','CompanionHost','MenuStyle')|ForEach-Object{Join-Path $root ("tools/ReflexCore-"+$_+".cs")}
    $assembly=Join-Path $fixture 'QueueFixture.dll'
    $references=@('System.Windows.Forms.dll','System.Drawing.dll','System.Core.dll','System.Management.dll','System.Web.Extensions.dll')
    if($CrashDuringTerminalMove -or $Mcp){
        $compilerParameters=New-Object CodeDom.Compiler.CompilerParameters
        $compilerParameters.CompilerOptions='/define:REFLEX_QUEUE_COMMIT_FIXTURE'
        $compilerParameters.OutputAssembly=$assembly
        $compilerParameters.ReferencedAssemblies.AddRange([string[]]$references)
        [void]$compilerParameters.ReferencedAssemblies.Add('System.dll')
        $compiler=New-Object Microsoft.CSharp.CSharpCodeProvider
        try{
            $compiled=$compiler.CompileAssemblyFromFile($compilerParameters,[string[]]$sources)
            if($compiled.Errors.HasErrors){throw ($compiled.Errors -join [Environment]::NewLine)}
        }finally{$compiler.Dispose()}
    }else{
        Add-Type -Path $sources -OutputAssembly $assembly -ReferencedAssemblies $references
    }
    $null=[Reflection.Assembly]::Load([IO.File]::ReadAllBytes($assembly))
    $workflowSources=@('HandoffDraft','FolderWorkflow')|ForEach-Object{Join-Path $root ("tools/ReflexCore-"+$_+".cs")}
    Add-Type -Path $workflowSources -ReferencedAssemblies @($assembly,'System.Web.Extensions.dll')
    $store=[ReflexCore.Bridge.QueueStore]::new($fixture)
    $type=[ReflexCore.Bridge.TrayHost].Assembly.GetType('ReflexCore.Bridge.TrayWindow',$true)
    $constructor=$type.GetConstructor([type[]]@([string],[bool]))
    $pump=$type.GetMethod('Pump',[Reflection.BindingFlags]'Instance,NonPublic')
    if($CrashComposition -or $CrashDuringTerminalMove){
        Require ([IO.DriveInfo]::new([IO.Path]::GetPathRoot($folder)).DriveFormat -ceq 'NTFS') 'Crash readback requires NTFS'
        foreach($parent in $fixture,$folder){
            Require (!([IO.File]::GetAttributes($parent) -band [IO.FileAttributes]::ReparsePoint)) 'Crash output root was redirected'
        }
        Add-Type -TypeDefinition @"
using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using Microsoft.Win32.SafeHandles;

public sealed class ReflexQueueFixtureOutput {
    [StructLayout(LayoutKind.Sequential)]
    private struct FileId {
        public ulong Volume, Low, High;
    }

    [DllImport("kernel32.dll", SetLastError=true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool GetFileInformationByHandleEx(SafeFileHandle file, int kind, out FileId id, int size);

    public string Identity { get; private set; }
    public string Sha256 { get; private set; }

    public static ReflexQueueFixtureOutput Read(FileStream file) {
        FileId id;
        if(!GetFileInformationByHandleEx(file.SafeFileHandle,18,out id,Marshal.SizeOf(typeof(FileId))) ||
           (id.Low==0 && id.High==0))
            throw new IOException("NTFS identity unavailable");
        if(file.Length>4096)throw new IOException("Fixture output exceeds its readback bound");
        using(var sha=SHA256.Create()){
            return new ReflexQueueFixtureOutput {
                Identity=String.Format("{0:x16}:{1:x16}{2:x16}",id.Volume,id.High,id.Low),
                Sha256=BitConverter.ToString(sha.ComputeHash(file)).Replace("-","")
            };
        }
    }
}
"@
        $childScript=@'
$ErrorActionPreference='Stop'
$root=$env:REFLEX_C_CRASH_FIXTURE
[void][Reflection.Assembly]::LoadFrom((Join-Path $root 'QueueFixture.dll'))
$private=[Reflection.BindingFlags]'Instance,NonPublic'
$type=[ReflexCore.Bridge.TrayHost].Assembly.GetType('ReflexCore.Bridge.TrayWindow',$true)
$tray=$type.GetConstructor([type[]]@([string],[bool])).Invoke([object[]]@($root,$true))
$queue=[ReflexCore.Bridge.QueueStore]::new($root)
$request=[ReflexCore.Bridge.CompositionInput]::new()
$request.version=1
$copyOnly=$env:REFLEX_C_CRASH_COPY_ONLY -ceq '1'
$request.goal=if($copyOnly){'editor.derive_copy'}else{'editor.derive_chain'}
$request.editor='winforms-background'
$request.destination=Join-Path $root 'folder/first.txt'
$request.suffix=' draft'
if(!$copyOnly){
    $request.second_destination=Join-Path $root 'folder/second.txt'
    $request.second_suffix=' final'
}
$id=$queue.SubmitComposition($request)
if(!$queue.ApproveComposition($id,$queue.ReviewComposition($id))){throw 'Review failed'}
[void]$type.GetMethod('Pump',$private).Invoke($tray,@())
$worker=$type.GetField('active',$private).GetValue($tray)
if(!$worker -or !$worker.WaitForExit(25000) -or $worker.ExitCode){throw 'Owned worker did not finish'}
$pause=[Action[string]]{
    param([string]$jobId)
    [IO.File]::WriteAllText((Join-Path $root 'boundary.tmp'),$jobId)
    [IO.File]::Move((Join-Path $root 'boundary.tmp'),(Join-Path $root 'boundary.txt'))
    Start-Sleep -Seconds 35
}
if($env:REFLEX_C_CRASH_TERMINAL -eq '1'){
    [ReflexCore.Bridge.QueueStore]::BeforeFixtureTerminalMove=$pause
    [void]$type.GetMethod('Pump',$private).Invoke($tray,@())
}else{$pause.Invoke($id)}
'@
        $ps=Join-Path ([Environment]::SystemDirectory) 'WindowsPowerShell/v1.0/powershell.exe'
        $args64=[Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($childScript))
        $launch=[Diagnostics.ProcessStartInfo]::new($ps,"-NoProfile -STA -EncodedCommand $args64")
        $launch.UseShellExecute=$false
        $launch.CreateNoWindow=$true
        $crashScratch=[IO.Directory]::CreateDirectory((Join-Path $fixture 'scratch')).FullName
        $launch.EnvironmentVariables['TEMP']=$crashScratch
        $launch.EnvironmentVariables['TMP']=$crashScratch
        $launch.EnvironmentVariables['REFLEX_C_CRASH_FIXTURE']=$fixture
        $launch.EnvironmentVariables['REFLEX_C_CRASH_TERMINAL']=[string][int][bool]$CrashDuringTerminalMove
        $launch.EnvironmentVariables['REFLEX_C_CRASH_COPY_ONLY']=[string][int][bool]$WorldStateQualification
        $supervisor=[Diagnostics.Process]::Start($launch)
        try {
            $boundary=Join-Path $fixture 'boundary.txt'
            $timer=[Diagnostics.Stopwatch]::StartNew()
            while(!(Test-Path -LiteralPath $boundary) -and !$supervisor.HasExited -and $timer.Elapsed.TotalSeconds -lt 30){
                Start-Sleep -Milliseconds 30
            }
            Require (Test-Path -LiteralPath $boundary) 'Supervisor did not reach the commit boundary'
            $id=[IO.File]::ReadAllText($boundary)
            Require ([ReflexCore.Bridge.QueueStore]::ValidId($id)) 'Invalid queue identity'
            $claim=Join-Path $bridge "running/$id.job"
            $worker=Join-Path $bridge "running/$id.receipt.json"
            Require ((Test-Path -LiteralPath $claim) -and (Test-Path -LiteralPath $worker)) 'Worker completion evidence missing'
            $proof=Get-Content -Raw -LiteralPath $worker | ConvertFrom-Json
            $expectedOutputs=if($WorldStateQualification){1}else{2}
            Require ($proof.task_id -ceq $id -and $proof.outcome -ceq 'verified' -and
                $proof.published_outputs -eq $expectedOutputs -and $proof.completed_steps -eq (2+2*$expectedOutputs)) 'Unexpected worker evidence'
            if($CrashDuringTerminalMove){
                $manifest=[IO.File]::ReadAllLines($claim)
                Require ($manifest.Count -eq 3) 'Supervisor did not stage the terminal receipt'
                $staged=$manifest[2]|ConvertFrom-Json
                Require ($staged.run_id -ceq $proof.run_id -and $staged.verification -ceq 'verified') 'Staged terminal evidence does not match the attempt'
            }
            Require (@(Get-ChildItem -LiteralPath (Join-Path $bridge 'queue-history') -Filter "$id.*").Count -eq 0) 'Receipt already committed'
            $expectedText=[ordered]@{'first.txt'='ReflexCore verified 010 draft'}
            if(!$WorldStateQualification){$expectedText['second.txt']='ReflexCore verified 010 draft final'}
            $outputs=@{}
            foreach($name in $expectedText.Keys){
                $sha=[Security.Cryptography.SHA256]::Create()
                try{$digest=[BitConverter]::ToString($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($expectedText[$name]))).Replace('-','')}
                finally{$sha.Dispose()}
                $outputs[$name]=Read-CrashOutput $name
                Require ($outputs[$name] -and $outputs[$name].Sha256 -ceq $digest) "Published bytes differ: $name"
            }

            $supervisor.Kill()
            Require ($supervisor.WaitForExit(5000)) 'Supervisor remained running'
            $marker=[IO.Path]::ChangeExtension($claim,'spent')
            $records=[IO.File]::ReadAllLines($marker)
            $seals=@()
            if($records.Count -gt 0 -or $CrashEffect -ne 'legacy'){
                $authorization=Get-Content ([IO.Path]::ChangeExtension($claim,'claim.json')) -Raw|ConvertFrom-Json
                Require ($records.Count -eq $expectedOutputs) 'Expected a separate private seal per output'
                for($i=0;$i -lt $records.Count;$i++){
                    $prefix="out1 $($proof.run_id) $($authorization.digest) $($i+1) "
                    Require ($records[$i].StartsWith($prefix,[StringComparison]::Ordinal)) 'Misbound private seal'
                    $token=$records[$i].Substring($prefix.Length)
                    Require ($token -cmatch '^[0-9a-f]{128}$' -and !(Get-Content $worker -Raw).Contains($token)) 'Missing or public seal'
                    $seals+=$token
                }
            }else{'Legacy worker marker observed.'}
            # These changes model the current state at restart. Absence now does not undo a past publication.
            switch($CrashEffect){
                'absent' {foreach($name in $expectedText.Keys){[IO.File]::Delete((Join-Path $folder $name))}}
                'partial' {[IO.File]::Delete((Join-Path $folder 'second.txt'))}
                'changed' {[IO.File]::AppendAllText((Join-Path $folder 'first.txt'),' changed')}
                'legacy' { [IO.File]::WriteAllText($marker,'') }
                'no-receipt' { [IO.File]::Delete($worker) }
                'alias' {
                    $null=New-Item -ItemType HardLink -Path (Join-Path $folder 'alias.txt') -Target (Join-Path $folder 'first.txt')
                }
                'wrong-attempt' {
                    $otherRun='0'*$proof.run_id.Length
                    [IO.File]::WriteAllLines($marker,[string[]]@($records|ForEach-Object {$_.Replace($proof.run_id,$otherRun)}))
                }
                'torn' {
                    $records[1]=$records[1].Substring(0,$records[1].Length-40)
                    $seals[1]='-'
                    [IO.File]::WriteAllLines($marker,$records)
                }
                'swapped' {
                    $records[0]=$records[0].Replace($seals[0],$seals[1])
                    $records[1]=$records[1].Replace($seals[1],$seals[0])
                    [array]::Reverse($seals)
                    [IO.File]::WriteAllLines($marker,$records)
                }
                'foreign-same-bytes' {
                    $first=Join-Path $folder 'first.txt'
                    [IO.File]::Move($first,(Join-Path $folder 'retired-first.txt'))
                    [IO.File]::WriteAllBytes($first,[Text.Encoding]::UTF8.GetBytes($expectedText['first.txt']))
                }
            }
            $before=@{}
            foreach($name in $expectedText.Keys){$before[$name]=Read-CrashOutput $name}

            $archive=Join-Path $bridge "queue-history/recovery/$id.json"
            $terminal=Join-Path $bridge "queue-history/$id.interrupted"
            $interruptedRecoveryHash=$null
            if($CrashDuringTerminalMove -and $CrashEffect -eq 'intact'){
                $other=$store.Submit('verify-handoff',$false)
                [IO.File]::Move((Join-Path $bridge "pending/$other.job"),(Join-Path $bridge "running/$other.job"))
                $claimHash=(Get-FileHash -LiteralPath $claim).Hash
                $spend=[IO.File]::Open([IO.Path]::ChangeExtension($claim,'spent'),'Open','Read','None')
                try{
                    [ReflexCore.Bridge.TrayHost]::RecoverQueue($store)
                    Require ((Test-Path -LiteralPath $claim) -and !(Test-Path -LiteralPath $terminal) -and
                        !(Test-Path -LiteralPath $archive) -and $store.Requested($claim,'cancel')) 'Consumed attempt still in use was discarded'
                }finally{$spend.Dispose()}
                $locked=[IO.File]::Open($claim,'Open','Read','None')
                try{
                    [ReflexCore.Bridge.TrayHost]::RecoverQueue($store)
                    Require (!(Test-Path -LiteralPath $terminal) -and !(Test-Path -LiteralPath $archive) -and
                        $store.Requested($claim,'cancel') -and (Test-Path -LiteralPath $worker)) 'Locked evidence was discarded or left without Stop'
                    $otherRow=$store.Snapshot()|Where-Object Id -ceq $other
                    Require ($otherRow.State -ceq 'interrupted') 'A locked claim blocked unrelated recovery'
                }finally{$locked.Dispose()}
                Require ((Get-FileHash -LiteralPath $claim).Hash -ceq $claimHash) 'Deferred recovery rewrote the locked claim'

                [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($archive))
                [IO.File]::WriteAllText($archive,'unrelated fixture occupant')
                [ReflexCore.Bridge.TrayHost]::RecoverQueue($store)
                Require ([IO.File]::ReadAllText($archive) -ceq 'unrelated fixture occupant' -and
                    !(Test-Path -LiteralPath $terminal) -and $store.Requested($claim,'cancel') -and
                    (Get-FileHash -LiteralPath $claim).Hash -ceq $claimHash) 'Conflicting recovery output was overwritten or lost the claim'
                [IO.File]::WriteAllBytes($archive,[byte[]]@(0xC0,0xAF))
                [ReflexCore.Bridge.TrayHost]::RecoverQueue($store)
                Require ((Get-FileHash -LiteralPath $claim).Hash -ceq $claimHash -and
                    !(Test-Path -LiteralPath $terminal) -and (Get-Item -LiteralPath $archive).Length -eq 2) 'Malformed recovery bytes discarded a running claim'
                [IO.File]::Delete($archive)

                [ReflexCore.Bridge.QueueStore]::BeforeFixtureTerminalMove=[Action[string]]{throw 'Fixture interrupted recovery before moving history'}
                try {
                    [ReflexCore.Bridge.TrayHost]::RecoverQueue($store)
                    throw 'Recovery did not reach the history boundary'
                } catch {
                    if($_.Exception.GetBaseException().Message -cne 'Fixture interrupted recovery before moving history'){throw}
                } finally {
                    [ReflexCore.Bridge.QueueStore]::BeforeFixtureTerminalMove=$null
                }
                Require ((Test-Path -LiteralPath $archive) -and (Test-Path -LiteralPath $claim) -and
                    !(Test-Path -LiteralPath $terminal)) 'Recovery did not commit evidence before rewriting history'
                $interruptedRecoveryHash=(Get-FileHash -LiteralPath $archive).Hash
            }
            $held=$null
            try{
                if($CrashEffect -eq 'busy' -or $interruptedRecoveryHash){
                    $held=[IO.File]::Open((Join-Path $folder 'first.txt'),'Open','Read','None')
                }
                [ReflexCore.Bridge.TrayHost]::RecoverQueue($store)
            } finally {if($held){$held.Dispose()}}
            $archivePresent=Test-Path -LiteralPath $archive -PathType Leaf
            $archiveHash=if($archivePresent){(Get-FileHash -LiteralPath $archive).Hash}
            $terminalHash=(Get-FileHash -LiteralPath $terminal).Hash
            [ReflexCore.Bridge.TrayHost]::RecoverQueue($store)

            $recovered=@($store.Snapshot()|Where-Object Id -CEQ $id)
            Require ($recovered.Count -eq 1 -and $recovered[0].State -ceq 'interrupted') 'Expected one interrupted record'
            Require ($recovered[0].Receipt.verification -ceq 'unknown' -and $null -eq $recovered[0].Receipt.published_outputs) 'Recovery promoted uncommitted worker evidence'
            $notRunnable=!(Test-Path -LiteralPath $claim) -and !(Test-Path -LiteralPath (Join-Path $bridge "pending/$id.job"))
            Require $notRunnable 'Ambiguous job remains runnable'
            Require ((Get-FileHash -LiteralPath $terminal).Hash -ceq $terminalHash) 'Repeated recovery rewrote terminal history'

            $effect=@(foreach($name in $expectedText.Keys){
                $current=Read-CrashOutput $name
                Require (($null -eq $before[$name] -and $null -eq $current) -or
                    ($before[$name] -and $current -and $current.Identity -ceq $before[$name].Identity -and
                    $current.Sha256 -ceq $before[$name].Sha256)) "Recovery changed output state: $name"
                $original=$outputs[$name]
                $state=if(!$current){'absent'}elseif($current.Identity -cne $original.Identity){'foreign'}
                    elseif($current.Sha256 -cne $original.Sha256){'changed'}else{'intact'}
                if($state -eq 'foreign'){Require ($current.Sha256 -ceq $original.Sha256) "Replacement bytes differ: $name"}
                [ordered]@{name=$name;state=$state;original_id=$original.Identity;observed_id=$current.Identity;
                    expected_sha256=$original.Sha256;observed_sha256=$current.Sha256}
            })
            $expectedStates=switch($CrashEffect){
                {$_ -in 'intact','busy','legacy','swapped','alias','wrong-attempt','torn','no-receipt'} {foreach($name in $expectedText.Keys){'intact'}}
                'changed' {
                    'changed'
                    if(!$WorldStateQualification){'intact'}
                }
                'absent' {foreach($name in $expectedText.Keys){'absent'}}
                'partial' {'intact';'absent'}
                'foreign-same-bytes' {
                    'foreign'
                    if(!$WorldStateQualification){'intact'}
                }
            }
            Require (($effect.state -join ',') -ceq ($expectedStates -join ',')) 'Independent readback did not witness the selected effect control'
            $phase=if($CrashDuringTerminalMove){'staged'}elseif($CrashEffect -eq 'no-receipt'){'prepared'}else{'worker'}
            $historical=if($CrashDuringTerminalMove){$staged}else{$proof}
            $archiveMatches=$false
            if($archivePresent){
                $saved=Get-Content -Raw -LiteralPath $archive | ConvertFrom-Json
                $version=if($CrashEffect -in 'legacy','wrong-attempt'){'v1'}else{'v2'}
                $archiveMatches=$saved.schema -ceq "reflexcore.queue.interruption.$version" -and $saved.phase -ceq $phase
                if($version -ceq 'v2'){
                    $archiveMatches=$archiveMatches -and $saved.task_id -ceq $id -and $saved.run_id -ceq $proof.run_id
                }
                if($phase -ceq 'prepared'){
                    Require (!$saved.receipt) 'An observed file was presented as a worker completion'
                }else{
                    foreach($field in 'schema','task_id','run_id','stage','outcome','verification','reason','goal','editor','version','completed_steps','published_outputs'){
                        $archiveMatches=$archiveMatches -and $saved.receipt.$field -ceq $historical.$field
                    }
                }
                Require ((Get-FileHash -LiteralPath $archive).Hash -ceq $archiveHash) 'Repeated recovery rewrote the interruption evidence'
                if($interruptedRecoveryHash){
                    Require ($archiveHash -ceq $interruptedRecoveryHash) 'Resuming interrupted recovery changed its first evidence'
                }
            }
            $summary=$store.InterruptedOutputSummary($id)
            $seen=@()
            if($archivePresent -and $CrashEffect -in 'legacy','wrong-attempt'){
                Require (!$saved.PSObject.Properties['readback'] -and !$summary) 'Old receipts must not imply output identity'
            }elseif($archivePresent){
                $seen=@($saved.readback.states)
                $checks=@(foreach($row in $effect){
                    if($CrashEffect -in 'busy','alias' -and $row.name -eq 'first.txt'){'unknown'}
                    elseif($CrashEffect -eq 'torn' -and $row.name -eq 'second.txt'){'unknown'}
                    elseif($CrashEffect -eq 'swapped'){'replaced'}
                    else{switch($row.state){'intact'{'matched'} 'absent'{'missing'} 'foreign'{'replaced'} 'changed'{'changed'}}}
                })
                Require (($seen -join ',') -ceq ($checks -join ',') -and $saved.readback.proofs -ceq ($seals -join '.')) 'Runtime readback disagrees with the independent observation'
                Require ($summary -and $summary.Contains('No steps repeated') -and
                    !$summary.Contains($folder) -and !$summary.Contains(($seals -join '.'))) 'Missing or unsafe Studio summary'
                foreach($check in $checks){
                    $phrase=@{matched='Original file and contents matched';missing='Missing at the saved location';changed='Original file, changed contents';replaced='Identity did not match';unknown='Could not verify'}[$check]
                    Require ($summary.Contains($phrase)) 'Inspector text differs from the checked state'
                }
            }
            Require (!(Test-Path -LiteralPath $marker)) 'Consumed proof remained in the running queue'
            foreach($token in $seals){
                if($token -ne '-'){Require (!(Get-Content -Raw -LiteralPath $terminal).Contains($token)) 'Private proof reached the terminal result'}
            }
            # Save the independent witness even when a baseline loses its historical receipt.
            Write-CrashMetrics ([ordered]@{
                schema='reflexcore.queue.recovery-fixture.v1';task_id=$id;run_id=$proof.run_id;phase=$phase
                observed_at_restart=$seen;summary_verified=[bool]$summary
                selected_control=$CrashEffect;terminal_state=$recovered[0].State;terminal_verification=$recovered[0].Receipt.verification
                preserved_evidence=$archiveMatches;no_runnable_claim=$notRunnable;repeat_authorized=$false;effects=$effect
                interrupted_recovery_evidence_preserved=[bool]$interruptedRecoveryHash
                blocked_evidence_deferred=[bool]$interruptedRecoveryHash
            })
            Require $archiveMatches 'Recovery lost or changed the bound interrupted attempt evidence'
            Require ($store.DeleteHistory($id,'interrupted') -and !(Test-Path -LiteralPath $archive)) 'Removing history did not retire the associated historical evidence'
            "PASS: $phase interruption kept the available attempt evidence separate from the terminal result. Independent output readback matched $CrashEffect and nothing was replayed."
        } finally {
            if(!$supervisor.HasExited){$supervisor.Kill();[void]$supervisor.WaitForExit(5000)}
            $supervisor.Dispose()
        }
        return
    }
    Open-Tray
    if($WorldStateQualification){
        . (Join-Path $PSScriptRoot 'Test-WorldStateQueue.ps1')
        Invoke-WorldStateQueueQualification
        return
    }
    if($NotepadFocus){
        $clock=[Diagnostics.Stopwatch]::StartNew()
        $job=[ReflexCore.Bridge.CompositionInput]::new()
        $job.version=1
        $job.goal='editor.derive_chain'
        $job.editor='notepad'
        $job.destination=Join-Path $folder 'notepad-first.txt'
        $job.second_destination=Join-Path $folder 'notepad-second.txt'
        $job.suffix=' draft'
        $job.second_suffix=' final'
        $id=$store.SubmitComposition($job)
        Require ($store.ApproveComposition($id,$store.ReviewComposition($id))) 'Fixture approval failed'
        $proof=Terminal-Job $id -Attempt
        if($proof.verification -cne 'verified'){
            Require (!(Test-Path -LiteralPath $job.destination) -and !(Test-Path -LiteralPath $job.second_destination)) 'Unverified foreground task published output'
            throw ("Foreground qualification did not verify. Queue reason: "+$proof.reason)
        }
        $expected='ReflexCore '+[char]0x0416+[char]0x03A9+[char]::ConvertFromUtf32(0x1f600)
        $original=Join-Path $env:LOCALAPPDATA ('ReflexCore/runtime/fixtures/ReflexCore-VisionLoop-'+$proof.run_id+'.txt')
        Require ($proof.editor -ceq 'notepad' -and $proof.published_outputs -eq 2) 'Wrong Notepad receipt'
        Require ([IO.File]::ReadAllText($original) -ceq $expected) 'Wrong saved Notepad source'
        Require ([IO.File]::ReadAllText($job.destination) -ceq ($expected+' draft')) 'Wrong first Notepad copy'
        Require ([IO.File]::ReadAllText($job.second_destination) -ceq ($expected+' draft final')) 'Wrong second Notepad copy'
        Write-Output ("Notepad foreground qualification verified staged and final outputs in {0} ms." -f $clock.ElapsedMilliseconds)
        return
    }
    if($CompareComposition -or $CompareManualComposition){
        $rows=New-Object System.Collections.ArrayList
        $hostProcess=[Diagnostics.Process]::GetCurrentProcess()
        $arms=if($CompareManualComposition){@('manual','graph')}else{@('direct','queued')}
        for($pair=0;$pair -lt $Sessions;$pair++){
            $modes=if($pair%2){@($arms[1],$arms[0])}else{$arms}
            foreach($mode in $modes){
                $tag=[guid]::NewGuid().ToString('N')
                $first=Join-Path $folder ($tag+'-first.txt')
                $second=Join-Path $folder ($tag+'-second.txt')
                $proc=$null
                $observed=@{}
                $peak=0
                $samples=0
                $hostProcess.Refresh()
                $hostCpu=$hostProcess.TotalProcessorTime.TotalMilliseconds
                $clock=[Diagnostics.Stopwatch]::StartNew()
                try {
                    if($mode -eq 'queued'){
                        $job=[ReflexCore.Bridge.CompositionInput]::new()
                        $job.version=1
                        $job.goal='editor.derive_chain'
                        $job.editor='winforms-background'
                        $job.destination=$first
                        $job.second_destination=$second
                        $job.suffix=' draft'
                        $job.second_suffix=' final'
                        $id=$store.SubmitComposition($job)
                        Require ($store.ApproveComposition($id,$store.ReviewComposition($id))) 'Fixture approval failed'
                        [void]$pump.Invoke($tray,@())
                        $queueWorker=$type.GetField('active',[Reflection.BindingFlags]'Instance,NonPublic').GetValue($tray)
                        Require ($queueWorker -ne $null) 'Queue worker did not launch'
                        $proc=[Diagnostics.Process]::GetProcessById($queueWorker.Id)
                    }else{
                        $exe=Join-Path $fixture 'target/release/reflexcore.exe'
                        $arguments='agent compose-text winforms-background "'+$first+'" " draft" --then "'+$second+'" " final" --create --verify --consume --derive --publish'
                        $launch=[Diagnostics.ProcessStartInfo]::new($exe,$arguments)
                        $launch.WorkingDirectory=$fixture
                        $launch.UseShellExecute=$false
                        $launch.CreateNoWindow=$true
                        $launch.RedirectStandardOutput=$true
                        $launch.EnvironmentVariables.Remove('REFLEXCORE_COMPOSITION_BENCH')
                        if($mode -eq 'manual'){$launch.EnvironmentVariables['REFLEXCORE_COMPOSITION_BENCH']='manual'}
                        $proc=[Diagnostics.Process]::Start($launch)
                        $output=$proc.StandardOutput.ReadToEndAsync()
                    }
                    Require ($null -ne $proc) 'Worker did not launch'
                    $observed[$proc.Id]=$proc
                    $null=$proc.Handle
                    do{
                        $edges=@(Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId)
                        do{
                            $previous=$observed.Count
                            foreach($edge in $edges){
                                $key=[int]$edge.ProcessId
                                if(!$observed.ContainsKey($key) -and $observed.ContainsKey([int]$edge.ParentProcessId)){
                                    try{
                                        $p=[Diagnostics.Process]::GetProcessById($key)
                                        $null=$p.Handle
                                        $observed[$key]=$p
                                    }catch{}
                                }
                            }
                        }while($previous -ne $observed.Count)
                        $sum=0L
                        foreach($p in $observed.Values){
                            try{$p.Refresh();if(!$p.HasExited){$sum+=$p.PrivateMemorySize64}}catch{}
                        }
                        $peak=[Math]::Max($peak,$sum)
                        $samples++
                    }while(!$proc.WaitForExit(40) -and $clock.Elapsed.TotalSeconds -lt 25)
                    Require $proc.HasExited 'Worker timed out'
                    $cpu=0.0
                    foreach($p in $observed.Values){try{$cpu+=$p.TotalProcessorTime.TotalMilliseconds}catch{}}
                    if($mode -eq 'queued'){
                        $proof=Terminal-Job $id -Attempt
                        Require ($proof.published_outputs -eq 2 -and $proof.verification -ceq 'verified') 'Queue receipt differs'
                    }else{
                        Require ($proc.ExitCode -eq 0) 'Direct worker failed'
                        $proof=($output.GetAwaiter().GetResult().TrimEnd() -split "\r?\n")[-1]|ConvertFrom-Json
                        Require ($proof.outcome -ceq 'verified' -and $proof.steps.Count -eq 6) 'Direct receipt differs'
                        if($CompareManualComposition){
                            Require ($proof.orchestration -ceq $mode) 'Build with --features composition-benchmark and verify the selected arm'
                        }
                    }
                    Require ([IO.File]::ReadAllText($first) -ceq 'ReflexCore verified 010 draft') 'First result differs'
                    Require ([IO.File]::ReadAllText($second) -ceq 'ReflexCore verified 010 draft final') 'Second result differs'
                    $hostProcess.Refresh()
                    [void]$rows.Add([ordered]@{pair=$pair;mode=$mode;elapsed_ms=[Math]::Round($clock.Elapsed.TotalMilliseconds,1);worker_cpu_ms=$cpu;
                        host_cpu_ms=($hostProcess.TotalProcessorTime.TotalMilliseconds-$hostCpu);
                        peak_concurrent_private_bytes=$peak;samples=$samples;observed_processes=$observed.Count;verified=$true;run_id=$proof.run_id})
                } finally {
                    if($proc -and !$proc.HasExited){$proc.Kill();[void]$proc.WaitForExit(5000)}
                    foreach($p in $observed.Values){$p.Dispose()}
                }
            }
        }
        $json=ConvertTo-Json -InputObject @($rows) -Depth 4 -Compress
        if($MetricsFile){
            $writer=[IO.StreamWriter]::new([IO.File]::Open($MetricsFile,'CreateNew','Write','None'))
            try{$writer.Write($json)}finally{$writer.Dispose()}
        }else{$json}
        return
    }
    $unicode=([char]0x96ea).ToString()+'.txt'
    [IO.File]::WriteAllText((Join-Path $folder $unicode),'test')
    $good=(Get-FileHash -LiteralPath (Join-Path $folder $unicode)).Hash
    if($Mcp){
        # No worker may see a partial digest, even when the owner clicks Run next.
        $manual=$type.GetMethod('StartPending',[Reflection.BindingFlags]'Instance,NonPublic')
        $job=[ReflexCore.Bridge.CompositionInput]::new()
        $job.version=1;$job.goal='editor.derive_copy';$job.editor='winforms-background'
        $job.destination=Join-Path $folder 'blocked-copy.txt';$job.suffix=' draft'
        $stagedId=$store.SubmitComposition($job)
        $probe=[pscustomobject]@{observed=$false}
        [ReflexCore.Bridge.QueueStore]::BeforeApprovalPublication=[Action[string]]{
            param($publishing)
            $final=$store.Marker($stagedId,'approve')
            $stage=@([IO.Directory]::GetFiles((Split-Path $final),"$stagedId.approve.*.tmp"))
            Require ($publishing -ceq $stagedId -and $stage.Count -eq 1 -and !(Test-Path -LiteralPath $final)) 'Partially written approval became visible'
            [void]$manual.Invoke($tray,@($true))
            Require (Test-Path -LiteralPath (Join-Path $bridge "pending/$stagedId.job")) 'Tray claimed an unpublished approval'
            $probe.observed=$true
        }
        try{
            Require ($store.ApproveComposition($stagedId,$store.ReviewComposition($stagedId))) 'Approval failed to publish'
        }finally{[ReflexCore.Bridge.QueueStore]::BeforeApprovalPublication=$null}
        Require ($probe.observed -and [IO.File]::ReadAllText($store.Marker($stagedId,'approve')) -cmatch '^[0-9a-f]{64}$') 'Incomplete approval'
        Require ($store.Request($stagedId,'cancel')) 'Could not stop the staged request'
        $stopped=Terminal-Job $stagedId
        Require ($stopped.outcome -ceq 'cancelled' -and !(Test-Path -LiteralPath $job.destination)) 'Publication fixture executed'
        Write-Host 'Composition review marker appeared only after close. Manual run preserved the pending task.'
        foreach($f in $readerFiles){
            Copy-Item -LiteralPath (Join-Path $root "tools/$f") -Destination (Join-Path $fixture "tools/$f")
        }
        $settings=Join-Path $fixture 'data/settings'
        [void][IO.Directory]::CreateDirectory($settings)
        [IO.File]::WriteAllText((Join-Path $settings 'mcp-scope.txt'),$fixture)
        $start=New-Object Diagnostics.ProcessStartInfo
        $start.FileName=(Join-Path $PSHOME 'powershell.exe')
        $start.Arguments='-NoProfile -ExecutionPolicy Bypass -File "'+(Join-Path $fixture 'tools/ReflexCore-Mcp.ps1')+'"'
        $start.UseShellExecute=$false
        $start.RedirectStandardInput=$true
        $start.RedirectStandardOutput=$true
        $child=[Diagnostics.Process]::Start($start)
        $script:requestId=0
        function Invoke-Mcp($method,$params,[switch]$Notification){
            $body=@{jsonrpc='2.0';method=$method;params=$params}
            if(!$Notification){$body.id=++$script:requestId}
            $child.StandardInput.WriteLine(($body|ConvertTo-Json -Compress -Depth 8))
            if($Notification){return}
            $read=$child.StandardOutput.ReadLineAsync()
            Require ($read.Wait(12000) -and $read.Result) 'No MCP reply'
            $response=$read.Result|ConvertFrom-Json
            Require ($response.id -eq $body.id -and !$response.error) 'Invalid MCP reply'
            return $response.result
        }
        function Invoke-Tool($name,$arguments){
            Invoke-Mcp 'tools/call' @{name=$name;arguments=$arguments}
        }
        try{
            $hello=Invoke-Mcp 'initialize' @{protocolVersion='2025-06-18';capabilities=@{};clientInfo=@{name='test';version='1'}}
            Require ($hello.serverInfo.name -eq 'reflexcore') 'MCP server identity not found'
            Invoke-Mcp 'notifications/initialized' @{} -Notification
            Require ((Invoke-Mcp 'tools/list' @{}).tools.Count -eq 13) 'Wrong MCP tools'
            Require ((Invoke-Tool 'list_skills' @{}).isError) 'MCP did not honor the off switch'
            Require ((Invoke-Tool 'get_connection_evidence' @{}).isError) 'Connection evidence bypassed the off switch'
            Require ((Invoke-Tool 'get_submission_status' @{method='submit_saved_handoff';submission_id='0123456789abcdef0123456789abcdef';project='reflexcore';preset='release'}).isError) 'Submission lookup bypassed the off switch'
            [IO.File]::WriteAllText((Join-Path $settings 'mcp.enabled'),'on')
            # The live MCP connection must address an exact ID beyond Studio's
            # first 100 rows. These fixtures never call the tray pump.
            $pendingDir=Join-Path $bridge 'pending'
            $runningDir=Join-Path $bridge 'running'
            $historyDir=Join-Path $bridge 'queue-history'
            [void][IO.Directory]::CreateDirectory($pendingDir)
            [void][IO.Directory]::CreateDirectory($runningDir)
            $inert=@(1..100|ForEach-Object {'20260101000000000-'+('{0:x32}' -f $_)})
            foreach($id in $inert){
                [IO.File]::WriteAllText((Join-Path $pendingDir "$id.job"),"REVIEW`nverify-handoff.ps1")
            }
            Checklist @(@{path='absent'})
            $proposal=[ReflexCore.Bridge.FolderResultLink]::new()
            $proposal.folder=$folder;$proposal.checklist=$list;$proposal.report=Join-Path $fixture 'not-run.json'
            $exact=$store.SubmitFolderCheck($proposal,$false)
            Require (!$proposal.checklist_sha256) 'Submission changed the caller draft'
            $pendingPath=Join-Path $pendingDir "$exact.job"
            $runningPath=Join-Path $runningDir "$exact.job"
            $terminalPath=Join-Path $historyDir "$exact.cancelled"
            $marker=$store.Marker($exact,'cancel')
            Require (@($store.Snapshot()|Where-Object State -eq 'pending').Count -eq 100 -and
                !($store.Snapshot()|Where-Object Id -ceq $exact)) 'Studio projection no longer exercises the 100-row boundary'
            Require ((Invoke-Tool 'get_task_result' @{task_id=$exact}).structuredContent.state -ceq 'pending_approval') 'MCP lost exact task beyond projection'
            $lifecycle=(Invoke-Tool 'get_task_result' @{task_id=$exact}).structuredContent.lifecycle
            Require ($lifecycle.workflow_kind -ceq 'handoff' -and $lifecycle.approval_state -ceq 'awaiting_operator' -and $lifecycle.cancellation_state -ceq 'not_observed' -and $lifecycle.receipt_state -ceq 'absent') 'Pending lifecycle not truthful'
            Require ((Invoke-Tool 'get_task_result' @{task_id=$exact;extra='fixture'}).isError -and (Invoke-Tool 'cancel_task' @{task_id=$exact;extra='fixture'}).isError -and !(Test-Path -LiteralPath $marker)) 'Extra task arguments could change the queue'
            $lock=[Threading.Mutex]::new($false,"Local\ReflexCoreQueueDecision-$exact")
            try{
                Require ($lock.WaitOne(1000)) 'Fixture decision lock unavailable'
                try{
                    foreach($tool in 'get_task_result','cancel_task'){
                        $busy=Invoke-Tool $tool @{task_id=$exact}
                        Require ($busy.isError -and $busy._meta.'reflexcore/queue_decision' -ceq 'busy' -and
                            !$busy.structuredContent -and !(Test-Path -LiteralPath $marker)) 'MCP contention was not a safe, retryable nondecision'
                    }
                }finally{$lock.ReleaseMutex()}
            }finally{$lock.Dispose()}
            Require ((Invoke-Tool 'get_task_result' @{task_id=$exact}).structuredContent.state -ceq 'pending_approval') 'Same-ID retry did not settle'
            $missing=Invoke-Tool 'get_task_result' @{task_id=('20260101000000000-'+('e'*32))}
            Require ($missing.isError -and !$missing._meta) 'Missing task misreported as contention'
            Require ($store.ApproveHandoff($exact,$store.ReviewHandoff($exact))) 'Fixture could not record approval'
            Require ((Invoke-Tool 'get_task_result' @{task_id=$exact}).structuredContent.state -ceq 'queued') 'Approval status was lost'
            Require ((Invoke-Tool 'get_task_result' @{task_id=$exact}).structuredContent.lifecycle.approval_state -ceq 'recorded') 'Lifecycle lost validated approval evidence'
            [IO.File]::Copy($pendingPath,$runningPath)
            Require ((Invoke-Tool 'get_task_result' @{task_id=$exact}).isError -and
                (Invoke-Tool 'cancel_task' @{task_id=$exact}).isError -and
                !(Test-Path -LiteralPath $marker)) 'Ambiguous task names exposed authority'
            [IO.File]::Delete($runningPath)
            [IO.File]::Move($pendingPath,$runningPath)
            Require ((Invoke-Tool 'get_task_result' @{task_id=$exact}).structuredContent.state -ceq 'running') 'Moved task lost its exact identity'
            Require ((Invoke-Tool 'cancel_task' @{task_id=$exact}).structuredContent.cancellation_requested -and
                (Test-Path -LiteralPath $marker)) 'Exact cancellation marker was not published'
            Require (@(Get-ChildItem (Split-Path $marker -Parent) -Filter '*.cancel').Count -eq 1) 'Cancellation affected another task'
            Require ((Invoke-Tool 'get_task_result' @{task_id=$exact}).structuredContent.state -ceq 'stopping') 'Stop was not observed on the running task'
            Require ((Invoke-Tool 'get_task_result' @{task_id=$exact}).structuredContent.lifecycle.cancellation_state -ceq 'requested') 'Stop request reported as terminal'
            $store.Finish($runningPath,'cancelled')
            $terminal=(Invoke-Tool 'get_task_result' @{task_id=$exact}).structuredContent
            Require ($terminal.state -ceq 'cancelled' -and $terminal.receipt.task_id -ceq $exact -and
                (Test-Path -LiteralPath $terminalPath) -and !(Test-Path -LiteralPath $marker)) 'Exact terminal receipt did not match persisted effect'
            Require ($terminal.lifecycle.cancellation_state -ceq 'confirmed' -and $terminal.lifecycle.receipt_state -ceq 'not_verified') 'Terminal cancellation was confused with verified execution'
            Require (!(Invoke-Tool 'cancel_task' @{task_id=$exact}).structuredContent.cancellation_requested) 'Terminal task accepted another cancellation'
            $bad=$inert[99]
            $badPath=Join-Path $pendingDir "$bad.job"
            foreach($content in "UNKNOWN`nverify-handoff.ps1",("RUN`nverify-handoff.ps1`n"+('a'*2049)),"REVIEW`nnotepad-save.ps1"){
                [IO.File]::WriteAllText($badPath,$content)
                Require ((Invoke-Tool 'get_task_result' @{task_id=$bad}).isError -and
                    (Invoke-Tool 'cancel_task' @{task_id=$bad}).isError -and
                    !(Test-Path -LiteralPath $store.Marker($bad,'cancel'))) 'Malformed or disallowed task was accepted'
            }
            $foreign='20260101000000000-'+('f'*32)
            $foreignDir=Join-Path $fixture 'foreign/data/bridge/pending'
            [void][IO.Directory]::CreateDirectory($foreignDir)
            [IO.File]::WriteAllText((Join-Path $foreignDir "$foreign.job"),"REVIEW`nverify-handoff.ps1")
            foreach($id in $foreign, '../other'){
                Require ((Invoke-Tool 'get_task_result' @{task_id=$id}).isError -and
                    (Invoke-Tool 'cancel_task' @{task_id=$id}).isError) 'Foreign or invalid exact task ID was accepted'
            }
            foreach($id in $inert){[IO.File]::Delete((Join-Path $pendingDir "$id.job"))}
            [IO.File]::Delete($terminalPath)
            Write-Host 'MCP exact queue lookup passed 101 inert entries, contention, scope, transition and terminal readback.'
            $catalog=(Invoke-Tool 'list_skills' @{}).content[0].text|ConvertFrom-Json
            Require ($catalog.runtime_composition -ceq 'same_installation') 'Composition fixture is not from its compatible runtime'
            $copySteps=@('editor.create_document','artifact.verify_saved_text','artifact.derive_text','artifact.verify_derived')
            foreach($shape in @(@{goal='editor.derive_copy';steps=$copySteps;outputs=1},@{goal='editor.derive_chain';steps=($copySteps+@('artifact.derive_text','artifact.verify_derived'));outputs=2})){
                $plan=@($catalog.compositions|Where-Object id -ceq $shape.goal)
                Require ($plan.Count -eq 1 -and $plan[0].version -eq 1 -and (($plan[0].steps.skill -join ',') -ceq ($shape.steps -join ',')) -and
                    @($plan[0].steps|Where-Object version -ne 1).Count -eq 0 -and $plan[0].outputs -eq $shape.outputs -and $plan[0].submission -ceq 'studio_approval' -and
                    $plan[0].adapters -ccontains 'winforms-background') 'Incorrect background composition discovery contract'
            }
            $saved=@($catalog.skills|Where-Object id -ceq 'artifact.verify_saved_text')
            Require ($catalog.schema -ceq 'reflexcore.skill_catalog.v1' -and $saved.Count -eq 1 -and
                $saved[0].bindings.adapter -ccontains 'notepad' -and $saved[0].bindings.adapter -ccontains 'winforms') 'Missing saved-text skill bindings'
            foreach($variant in 'valid','foreign','unsupported'){
                $editorId=[datetime]::UtcNow.ToString('yyyyMMddHHmmssfff')+'-'+[guid]::NewGuid().ToString('N')
                $run=[guid]::NewGuid().ToString('N')
                $e=@{schema='reflexcore.skill.evidence.v1';skill_id='artifact.verify_saved_text';skill_version=1
                    run_id=$run;adapter='notepad';adapter_version=1;verifier_version=1;outcome='verified';readback_us=5}
                if($variant -eq 'foreign'){$e.run_id=[guid]::NewGuid().ToString('N')}
                if($variant -eq 'unsupported'){$e.verifier_version=2}
                $record=@{schema='reflexcore.task.receipt.v1';task_id=$editorId;run_id=$run;stage='notepad'
                    outcome='verified';verification='verified';reason='disk_readback';skill=$e}
                $history=Join-Path $bridge "queue-history/$editorId.completed"
                [IO.File]::WriteAllLines($history,@('RUN','notepad-save.ps1',($record|ConvertTo-Json -Depth 4 -Compress)))
                $reply=Invoke-Tool 'get_task_result' @{task_id=$editorId}
                if($variant -eq 'valid'){
                    Require ($reply.structuredContent.receipt.skill.run_id -ceq $run) 'Missing retained editor evidence'
                    Require ((Invoke-Tool 'cancel_task' @{task_id=$editorId}).isError) 'Editor discovery expanded cancellation authority'
                }else{Require ($reply.isError) 'Foreign or unsupported skill evidence was accepted'}
            }
            $mapping=@{reflexcore=$fixture;zxclaglab=$folder}
            [IO.File]::WriteAllText((Join-Path $settings 'mcp-projects.json'),($mapping|ConvertTo-Json -Compress))
            if($Composition){
                $copies=[IO.Directory]::CreateDirectory((Join-Path $folder 'composition')).FullName
                $modes=if($BackgroundCompositionOnly){@('winforms-background')}else{@('winforms-background','notepad')}
                foreach($mode in $modes){
                    $req=@{project='zxclaglab';goal='editor.derive_copy';editor=$mode;destination=('composition/'+ $mode+'.txt');suffix=' draft'}
                    if($mode -eq 'winforms-background'){$req.goal='editor.derive_chain';$req.second_destination='composition/second.txt';$req.second_suffix=' final'}
                    $reply=(Invoke-Tool 'submit_composition' $req).structuredContent
                    $id=$reply.task_id
                    Require ($reply.state -ceq 'pending_approval' -and !$store.Request($id,'approve')) 'Missing immutable approval gate'
                    [void]$pump.Invoke($tray,@())
                    Require (!(Test-Path (Join-Path $folder $req.destination))) 'Published before approval'
                    $review=$store.ReviewComposition($id)
                    Require (!$store.ApproveComposition($id,($review+' '))) 'Accepted changed review'
                    Require ($store.ApproveComposition($id,$review)) 'Could not approve reviewed request'
                    $waiting=(Invoke-Tool 'get_task_result' @{task_id=$id}).structuredContent
                    Require ($waiting.state -ceq 'queued' -and $waiting.next_action -ceq 'wait_for_status') 'MCP repeated a completed approval'
                    $r=Terminal-Job $id -Attempt
                    Require ($r.verification -ceq 'verified' -and $r.editor -ceq $mode -and $r.goal -ceq $req.goal) ('Composition failed: '+$r.reason)
                    $actual=(Invoke-Tool 'get_task_result' @{task_id=$id}).structuredContent.receipt
                    Require ($actual.run_id -ceq $r.run_id -and $actual.published_outputs -eq $r.published_outputs) 'Foreign MCP result'
                    if($mode -eq 'notepad'){
                        $expected='ReflexCore '+[char]0x0416+[char]0x03A9+[char]::ConvertFromUtf32(0x1f600)
                        $original=Join-Path $env:LOCALAPPDATA ('ReflexCore/runtime/fixtures/ReflexCore-VisionLoop-'+$r.run_id+'.txt')
                    }else{
                        $expected='ReflexCore verified 010'
                        $original=Join-Path $temp ('ReflexCore-save-'+$r.run_id+'/saved.txt')
                        Require ([IO.File]::ReadAllText((Join-Path $copies 'second.txt')) -ceq ($expected+' draft final')) 'Wrong second output'
                    }
                    Require ([IO.File]::ReadAllText($original) -ceq $expected -and [IO.File]::ReadAllText((Join-Path $folder $req.destination)) -ceq ($expected+' draft')) 'Original or copy mismatch'
                    Write-Output ("Queued {0} verified {1} published outputs" -f $mode,$r.published_outputs)
                }
                $req=@{project='zxclaglab';goal='editor.derive_copy';editor='winforms-background';destination='composition/cancelled.txt';suffix=' draft'}
                $queued=(Invoke-Tool 'submit_composition' $req).structuredContent
                Require ((Invoke-Tool 'cancel_task' @{task_id=$queued.task_id}).structuredContent.cancellation_requested) 'Composition did not accept cancellation'
                $cancelResult=Terminal-Job $queued.task_id -Attempt
                Require ($cancelResult.outcome -ceq 'cancelled' -and !(Test-Path (Join-Path $folder $req.destination))) 'Cancelled composition created an output'
                $req.goal='unknown'
                Require ((Invoke-Tool 'submit_composition' $req).isError) 'Unknown graph accepted'
                $req.goal='editor.derive_copy'
                $req.destination='../outside.txt'
                Require ((Invoke-Tool 'submit_composition' $req).isError) 'MCP escaped scope'
                $req.destination='changed.txt'
                $id=(Invoke-Tool 'submit_composition' $req).structuredContent.task_id
                Require ($store.ApproveComposition($id,$store.ReviewComposition($id))) 'Approval missing'
                [IO.File]::AppendAllText((Join-Path $fixture "data/private/handoff/$id.json"),' ')
                $rejected=Terminal-Job $id -Attempt
                Require ($rejected.verification -ne 'verified' -and !(Test-Path (Join-Path $folder 'changed.txt'))) 'Changed input executed'
            }
            $projects=(Invoke-Tool 'list_projects' @{}).content[0].text|ConvertFrom-Json
            Require ($projects.projects.Count -eq 2) 'MCP project discovery failed'
            Require ((Invoke-Tool 'submit_handoff_check' @{folder='.';checklist='checklist.json';report='unknown.json'}).isError) 'MCP chose an ambiguous project'
            Checklist @(@{path='absent'})
            [IO.File]::WriteAllText((Join-Path $settings 'mcp-handoff-presets.json'),'{"reflexcore":{"release":"folder"}}')
            $presetRoot=Join-Path $fixture 'data/private/mcp-checklists'
            [void][IO.Directory]::CreateDirectory($presetRoot)
            Copy-Item -LiteralPath $list -Destination (Join-Path $presetRoot 'reflexcore.release.json')
            $projects=Invoke-Tool 'list_projects' @{}
            Require ($projects.structuredContent.projects[0].presets[0] -eq 'release') 'Saved preset not present in structured discovery'
            Require ($projects.structuredContent.projects[0].preset_readiness.release -ceq 'available') 'Saved preset readiness not available in structured discovery'
            $saved=Invoke-Tool 'submit_saved_handoff' @{project='reflexcore';preset='release'}
            $savedId=$saved.structuredContent.task_id
            $pending=Invoke-Tool 'get_task_result' @{task_id=$savedId}
            Require ($pending.structuredContent.state -eq 'pending_approval' -and $pending.structuredContent.next_action -eq 'approve_in_studio') 'Missing approval state'
            Require ($store.ApproveHandoff($savedId,$store.ReviewHandoff($savedId))) 'Saved workflow could not be approved'
            $savedReceipt=Terminal-Job $savedId
            $savedResult=Invoke-Tool 'get_task_result' @{task_id=$savedId}
            Require ($savedResult.structuredContent.folder_verdict -eq 'needs_attention') 'Saved workflow lost folder verdict'
            Evaluate ($store.ReadFolderResult($savedId).report) $savedReceipt @(@{path='absent'}) @('missing') 'Needs attention'
            $feedback=(Invoke-Tool 'list_skills' @{}).structuredContent.handoff_feedback
            Require ($feedback.verified -eq 1 -and $feedback.verified_needs_attention -eq 1) 'Verified negative finding was not retained as workflow evidence'
            $changed=(Invoke-Tool 'submit_saved_handoff' @{project='reflexcore';preset='release'}).structuredContent
            $changedId=$changed.task_id
            [IO.File]::AppendAllText((Join-Path $presetRoot 'reflexcore.release.json'),' ')
            Require ($store.ApproveHandoff($changedId,$store.ReviewHandoff($changedId))) 'Changed-checklist job could not be approved for rejection'
            $changedReceipt=Terminal-Job $changedId
            Require ($changedReceipt.verification -ne 'verified' -and !(Test-Path -LiteralPath ($store.ReadFolderResult($changedId).report))) 'Edited checklist was accepted after approval'

            $lab=Join-Path $fixture 'data/private/mcp-lab'
            [void][IO.Directory]::CreateDirectory($lab)
            $labId='1'*32
            $testRun=@{schema='reflexcore.lab.run.v1';map='de_dust2';run_id=$labId;termination='truncated';
                server_log_confirmed=$false;shot_requests=1;discharges=0;hits=0;private_path='hidden'}
            [IO.File]::WriteAllText((Join-Path $lab ($labId+'.json')),($testRun|ConvertTo-Json -Compress))
            [IO.File]::WriteAllText((Join-Path $lab (('2'*32)+'.json')),($testRun|ConvertTo-Json -Compress))
            $runs=(Invoke-Tool 'list_lab_runs' @{}).structuredContent.runs
            Require ($runs.Count -eq 1 -and $runs[0].termination -eq 'truncated' -and
                $runs[0].shot_requests -eq 1 -and $runs[0].discharges -eq 0 -and
                $null -eq $runs[0].win -and !$runs[0].PSObject.Properties['private_path']) 'Invalid or private lab evidence escaped the adapter'

            $combat=Join-Path $fixture 'data/private/mcp-combat'
            [void][IO.Directory]::CreateDirectory($combat)
            $baselineId='3'*32;$candidateId='4'*32
            $record=@{schema='reflexcore.lab.combat.v1';map='de_reflex_lab';run_id=$baselineId;suite_id=('5'*32);
                scenario='stationary';policy='baseline';termination='completed';reason='weapon_timer_active';
                verifier='goldsrc_weapon_trace_v1';attacker_requests=1;discharges=0;playback_events=0;
                action_id=5;generation=1;reaction_us=100;observation_age_ms=10;damage_events=0;model_calls=0;
                memory_status='ineligible';private_path='hidden'}
            [IO.File]::WriteAllText((Join-Path $combat ($baselineId+'.json')),($record|ConvertTo-Json -Compress))
            $record.run_id=$candidateId;$record.policy='candidate';$record.reason='clip_decreased'
            $record.discharges=1;$record.playback_events=1
            [IO.File]::WriteAllText((Join-Path $combat ($candidateId+'.json')),($record|ConvertTo-Json -Compress))
            $compare=@{baseline_run_id=$baselineId;candidate_run_id=$candidateId}
            $paired=(Invoke-Tool 'compare_combat_runs' $compare).structuredContent
            Require ($paired.discharge_change -eq 1 -and $paired.damage_event_change -eq 0 -and !$paired.candidate.PSObject.Properties['private_path']) 'Combat comparison lost outcome or exposed private data'
            $record.suite_id='6'*32
            [IO.File]::WriteAllText((Join-Path $combat ($candidateId+'.json')),($record|ConvertTo-Json -Compress))
            Require ((Invoke-Tool 'compare_combat_runs' $compare).isError) 'MCP combined incompatible combat trials'
            $argsForCheck=@{project='reflexcore';folder='folder';checklist='checklist.json';report='mcp-report.json'}
            $outside=@{project='zxclaglab';folder='..';checklist='checklist.json';report='mcp-report.json'}
            Require ((Invoke-Tool 'submit_handoff_check' $outside).isError) 'MCP accepted a path outside the scope'
            $job=(Invoke-Tool 'submit_handoff_check' $argsForCheck).content[0].text|ConvertFrom-Json
            $id=$job.task_id
            Require ($job.state -eq 'pending_approval') 'MCP did not request approval'
            [void]$pump.Invoke($tray,@())
            Require (!(Test-Path (Join-Path $fixture $argsForCheck.report))) 'MCP executed without approval'
            # Keep the original MCP report path empty across both sides of the review boundary.
            [void]$manual.Invoke($tray,@($true))
            $pendingFile=Join-Path $bridge "pending/$id.job"
            Require ((Test-Path -LiteralPath $pendingFile) -and !$store.Request($id,'approve')) 'Run next or generic approval admitted an MCP check'
            $reviewed=$store.ReviewHandoff($id)
            $payload=Join-Path $fixture "data/private/handoff/$id.json"
            $linkFile=Join-Path $fixture "data/private/folder-results/$id.json"
            $original=[IO.File]::ReadAllText($payload)
            $previousLink=[IO.File]::ReadAllText($linkFile)
            $changed=$original.Replace('mcp-report.json','changed.json')
            Require ($null -ne $reviewed -and $changed -cne $original) 'No exact original review'
            [IO.File]::WriteAllText($payload,$changed)
            Require ($null -eq $store.ReviewHandoff($id)) 'Displayed folder data differed from private input'
            [IO.File]::WriteAllText($linkFile,$previousLink.Replace('mcp-report.json','changed.json'))
            Require (!$store.ApproveHandoff($id,$reviewed)) 'Stale review approved a changed request'
            $edited=$store.ReviewHandoff($id)
            Require ($store.ApproveHandoff($id,$edited)) 'Exact approval rejected'
            [IO.File]::WriteAllText($payload,$original)
            [IO.File]::WriteAllText($linkFile,$previousLink)
            Require ((Invoke-Tool 'get_task_result' @{task_id=$id}).structuredContent.state -ceq 'pending_approval') 'MCP trusted a stale marker'
            $refused=Terminal-Job $id
            Require ($refused.outcome -ceq 'failed' -and !(Test-Path (Join-Path $fixture 'changed.json')) -and
                !(Test-Path (Join-Path $fixture $argsForCheck.report))) 'Changed handoff ran'
            $id=(Invoke-Tool 'submit_handoff_check' $argsForCheck).structuredContent.task_id
            Require ($store.ApproveHandoff($id,$store.ReviewHandoff($id))) 'Could not approve MCP task'
            $receipt=Terminal-Job $id
            $result=(Invoke-Tool 'get_task_result' @{task_id=$id}).content[0].text|ConvertFrom-Json
            Require ($receipt.verification -eq 'verified' -and $result.receipt.run_id -eq $id -and $result.receipt.handoff.missing -eq 1 -and $result.receipt.metrics.model_calls -eq 0) 'Wrong MCP handoff receipt'
            Require (!$result.receipt.handoff.report_sha256) 'MCP exposed the report fingerprint'
            Evaluate (Join-Path $fixture $argsForCheck.report) $receipt @(@{path='absent'}) @('missing') 'Needs attention'
            $argsForCheck.report='mcp-cancelled.json'
            $cancelJob=(Invoke-Tool 'submit_handoff_check' $argsForCheck).content[0].text|ConvertFrom-Json
            $cancel=(Invoke-Tool 'cancel_task' @{task_id=$cancelJob.task_id}).content[0].text|ConvertFrom-Json
            Require ($cancel.cancellation_requested) 'MCP cancellation not accepted'
            $cancelReceipt=Terminal-Job $cancelJob.task_id
            Require ($cancelReceipt.outcome -eq 'cancelled' -and !(Test-Path (Join-Path $fixture $argsForCheck.report))) 'MCP task did not cancel before execution'
            Write-Host '[ReflexCore] MCP tested through the actual queue, worker and report readback.'
        }finally{
            $child.StandardInput.Close()
            if(!$child.WaitForExit(1500)){$child.Kill()}
            $child.Dispose()
        }
    }
    foreach($case in 'ready','missing','bad-hash','locked'){
        $entries=@(@{path=$unicode;sha256=$good});$states=@('present');$verdict='Ready';$outcome='verified';$lock=$null
        switch($case){
            'missing' {$entries+=@{path='absent'};$states+='missing';$verdict='Needs attention'}
            'bad-hash' {$entries[0].sha256='0'*64;$states=@('mismatched');$verdict='Needs attention'}
            'locked' {$lock=[IO.File]::Open((Join-Path $folder $unicode),'Open','ReadWrite','None');$states=@('unreadable');$outcome='unverified';$verdict='Needs attention'}
        }
        try{
            Checklist $entries
            $report=Join-Path $fixture "$case.json"
            $r=Run-Job $report $outcome
            Evaluate $report $r $entries $states $verdict
        }finally{if($lock){$lock.Dispose()}}
    }
    $existing=Join-Path $fixture 'ready.json';$before=(Get-FileHash -LiteralPath $existing).Hash
    [void](Run-Job $existing 'failed');Require ((Get-FileHash -LiteralPath $existing).Hash -ceq $before) 'Existing output overwritten'
    $outside=Join-Path $fixture 'outside'
    [void][IO.Directory]::CreateDirectory($outside)
    $junction=Join-Path $folder 'linked'
    [void](New-Item -ItemType Junction -Path $junction -Target $outside)
    try{
        foreach($path in '../checklist.json','linked/secret','NUL','data:stream'){
            Checklist @(@{path=$path});$report=Join-Path $fixture 'refused.json'
            [void](Run-Job $report 'failed');Require (!(Test-Path -LiteralPath $report)) 'Out-of-scope output published'
        }
    }finally{[IO.Directory]::Delete($junction)}
    [string[]]$draftLines=@()
    $draft=[ReflexCore.Control.HandoffDraft]::Build(('Verify "'+$unicode+'" SHA256: '+$good+' and absent.txt.'),[ref]$draftLines)
    Require ($draft.ToString() -ceq 'Draft') 'Text draft was rejected'
    $draftEntries=@(foreach($line in $draftLines){
        $parts=$line -split ' \| ',2
        @{path=$parts[0];sha256=if($parts.Count -eq 2){$parts[1]}else{$null}}
    })
    Checklist $draftEntries
    $report=Join-Path $fixture 'from-text.json'
    $r=Run-Job $report 'verified'
    Evaluate $report $r @(@{path=$unicode;sha256=$good.ToLowerInvariant()},@{path='absent.txt'}) @('present','missing') 'Needs attention'
    Write-Output 'Text draft passed through the native verifier and published a verified report.'
    [string[]]$flowFiles=@(); [string]$old=''; [string]$new=''
    $sentence='Check README.md, then change .txt to .log.'
    Require ([ReflexCore.Control.FolderWorkflow]::TryBuild($sentence,[ref]$flowFiles,[ref]$old,[ref]$new)) 'English workflow request not recognized'
    Require ($flowFiles.Count -eq 1 -and $flowFiles[0] -ceq 'README.md' -and $old -ceq '.txt' -and $new -ceq '.log') 'Wrong workflow fields'
    $ru='Проверь, что в папке есть README.md, затем поменяй .txt на .log'
    Require ([ReflexCore.Control.FolderWorkflow]::TryBuild($ru,[ref]$flowFiles,[ref]$old,[ref]$new)) 'Russian workflow request not recognized'
    Checklist @(@{path='README.md'})
    $guard=[ReflexCore.Bridge.FolderResultLink]::new()
    $guard.folder=$folder;$guard.checklist=$list;$guard.checklist_sha256=(Get-FileHash -LiteralPath $list).Hash
    $guard.old_extension='.txt';$guard.new_extension='.log'
    foreach($ready in $false,$true){
        if($ready){[IO.File]::WriteAllText((Join-Path $folder 'README.md'),'ready')}
        $guard.report=Join-Path $fixture "workflow-$ready.json"
        $task=$store.SubmitFolderCheck($guard)
        [void](Terminal-Job $task)
        $row=$store.Snapshot()|Where-Object Id -ceq $task
        $link=$store.ReadFolderResult($task)
        $valid=[ReflexCore.Control.FolderWorkflow]::MatchesReport($link.report,$row.Receipt)
        Require $valid 'Local report did not match its receipt'
        Require ($row.Receipt.handoff.report_sha256 -ceq (Get-FileHash $link.report).Hash.ToLowerInvariant()) 'Report digest mismatch'
        $reportBytes=[IO.File]::ReadAllBytes($link.report)
        try{
            $altered=[Text.Encoding]::UTF8.GetString($reportBytes).Replace('README.md','CHANGE.md')
            Require ($altered.Contains('CHANGE.md')) 'Report fixture path missing'
            [IO.File]::WriteAllText($link.report,$altered)
            Require (![ReflexCore.Control.FolderWorkflow]::MatchesReport($link.report,$row.Receipt)) 'Same counts hid a changed report'
        }finally{[IO.File]::WriteAllBytes($link.report,$reportBytes)}
        Require (([ReflexCore.Control.FolderWorkflow]::CanContinue($row.Receipt,$link,$valid)) -eq $ready) 'Readiness gate failed'
        Require ($row.Receipt.handoff.present -eq [int]$ready -and $row.Receipt.handoff.missing -eq [int](!$ready)) 'Wrong card summary'
        if($ready){
            $other=Join-Path $fixture 'workflow-False.json'
            Require (![ReflexCore.Control.FolderWorkflow]::MatchesReport($other,$row.Receipt)) 'Foreign report accepted'
        }
    }
    $plan=[ReflexCore.Control.ExtensionRename]::Preview($folder,'.txt','.log')
    [IO.File]::Delete((Join-Path $folder 'README.md'))
    $blocked=$store.SubmitRename($folder,'.txt','.log',$plan.Fingerprint(),$link)
    $r=Terminal-Job $blocked
    Require ($r.outcome -ceq 'failed' -and $r.renamed -eq 0 -and [IO.File]::Exists((Join-Path $folder $unicode))) 'Stale readiness allowed a rename'
    [IO.File]::WriteAllText((Join-Path $folder 'README.md'),'ready')
    $renamed=$store.SubmitRename($folder,'.txt','.log',$plan.Fingerprint(),$link)
    $r=Terminal-Job $renamed
    Require ($r.stage -ceq 'rename' -and $r.outcome -ceq 'verified' -and $r.renamed -eq 1) 'Queued rename failed'
    Require ([IO.File]::ReadAllText((Join-Path $folder ([IO.Path]::ChangeExtension($unicode,'.log')))) -ceq 'test') 'Wrong renamed artifact'
    $journal=Join-Path ([ReflexCore.Control.ExtensionRename]::JournalDirectory) "$renamed.jsonl"
    try { Require ([ReflexCore.Control.ExtensionRename]::ConfirmedCount($renamed) -eq 1) 'Journal count mismatch' }
    finally { [IO.File]::Delete($journal) }
    $pending=$store.SubmitRename($folder,'.txt','.log',$plan.Fingerprint(),$link)
    Require ($store.Request($pending,'cancel')) 'Cancellation was not accepted'
    $r=Terminal-Job $pending
    Require ($r.outcome -ceq 'cancelled') 'Pending rename was not cancelled'
    Write-Output 'Folder workflow passed both languages, result binding, readiness gating, queued rename and pending cancellation.'
    $lateReport=Join-Path $fixture 'late-stop.json'
    $entries=@(@{path='README.md';sha256=(Get-FileHash -LiteralPath (Join-Path $folder 'README.md')).Hash.ToLowerInvariant()})
    Checklist $entries
    $lateHandoff=$store.SubmitHandoff($folder,$list,$lateReport)
    $r=Stop-AfterWorkerExit $lateHandoff
    Evaluate $lateReport $r $entries @('present') 'Ready'
    $lateSource=Join-Path $folder 'late-stop.txt'
    $lateTarget=Join-Path $folder 'late-stop.log'
    [IO.File]::WriteAllText($lateSource,'independent readback')
    $latePlan=[ReflexCore.Control.ExtensionRename]::Preview($folder,'.txt','.log')
    $lateRename=$store.SubmitRename($folder,'.txt','.log',$latePlan.Fingerprint(),$null)
    $journal=Join-Path ([ReflexCore.Control.ExtensionRename]::JournalDirectory) "$lateRename.jsonl"
    try {
        $r=Stop-AfterWorkerExit $lateRename
        Require ($r.renamed -eq 1 -and ![IO.File]::Exists($lateSource) -and
            [IO.File]::ReadAllText($lateTarget) -ceq 'independent readback') 'Cancelled rename receipt differs from disk'
    } finally { [IO.File]::Delete($journal) }
    Write-Output 'Real handoff and rename workers retained independent disk evidence after accepted post-exit Stop.'
    Close-Tray
    Write-Output 'Queue acceptance passed: ready, Unicode, missing, mismatch, unreadable, collision and scope rejection.'
    if($Benchmark){
        $bytes=New-Object byte[] 131072
        ([Random]::new(701242)).NextBytes($bytes)
        $meta=@();$hashed=@();$states=@()
        foreach($i in 1..100){
            $name="file-$i.bin";$path=Join-Path $folder $name
            [IO.File]::WriteAllBytes($path,$bytes)
            $meta+=@{path=$name};$hashed+=@{path=$name;sha256=(Get-FileHash -LiteralPath $path).Hash};$states+='present'
        }
        for($s=0;$s -lt $Sessions;$s++){
            $modes=if($s%2){'hash','metadata'}else{'metadata','hash'}
            foreach($mode in $modes){
                $entries=if($mode -ceq 'hash'){$hashed}else{$meta}
                Checklist $entries
                Open-Tray
                for($i=0;$i -le $WarmRuns;$i++){
                    $report=Join-Path $fixture "$s-$mode-$i.json"
                    $r=Run-Job $report 'verified'
                    Evaluate $report $r $entries $states 'Ready'
                    $phase=if($i){'warm'}else{'cold'}
                    [void]$observations.Add([pscustomobject]@{mode=$mode;phase=$phase;session=$s;run_id=$r.run_id;outcome=$r.outcome;metrics=$r.metrics})
                }
                Close-Tray
            }
        }
        if($MetricsFile){
            $json=ConvertTo-Json -InputObject @($observations) -Depth 5
            $writer=[IO.StreamWriter]::new([IO.File]::Open($MetricsFile,'CreateNew','Write','None'))
            try{$writer.Write($json)}finally{$writer.Dispose()}
        }
        foreach($group in ($observations|Group-Object mode,phase)){
            Write-Output ($group.Name+' verified='+$group.Count)
            foreach($field in 'queue_wait_us','worker_startup_us','check_us','write_us','readback_us','worker_us','peak_private_bytes','bytes_hashed','model_calls'){
                $v=@($group.Group|ForEach-Object{$_.metrics.$field}|Sort-Object)
                Write-Output ("{0} p50={1} p95={2} max={3}" -f $field,$v[[math]::Ceiling($v.Count*.5)-1],$v[[math]::Ceiling($v.Count*.95)-1],$v[-1])
            }
        }
    }
}finally{
    Close-Tray
    $resolved=[IO.Path]::GetFullPath($fixture)
    if([IO.Path]::GetDirectoryName($resolved).TrimEnd('\') -ceq $temp.TrimEnd('\') -and [IO.Path]::GetFileName($resolved) -cmatch '^ReflexHandoff-[a-f0-9]{32}$'){
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
