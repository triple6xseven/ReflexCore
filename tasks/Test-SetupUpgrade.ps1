#requires -Version 5.1
# Exercise the exact embedded transactions without driving a desktop wizard.
# Only the disposable hosted Windows account gets a temporary uninstall entry.
param(
    [Parameter(Mandatory)][Reflection.Assembly]$Baseline,
    [Parameter(Mandatory)][string]$Candidate,
    [Parameter(Mandatory)][string]$Work,
    [Parameter(Mandatory)][string]$SourceRevision,
    [Parameter(Mandatory)][string]$BaselineVersion,
    [Parameter(Mandatory)][string]$CandidateVersion
)
$ErrorActionPreference='Stop'
if(!$env:RUNNER_TEMP -or $env:REFLEXCORE_RUNNER_KIND -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows' -or
   $env:GITHUB_REF -cne 'refs/heads/main' -or $env:GITHUB_SHA -cne $SourceRevision -or
   (Split-Path $Work -Parent) -ine $env:RUNNER_TEMP -or (Split-Path $Work -Leaf) -cnotmatch '^preview-[0-9a-f]{32}$' -or
   (Get-Item -LiteralPath $Work).Attributes -band [IO.FileAttributes]::ReparsePoint){
    throw 'Only run the managed transaction witness in its fresh hosted runner directory.'
}
$root=Join-Path $Work 'Windows preview'
$stage=$root+'.reflexcore-setup'
if((Test-Path $root) -or (Test-Path $stage)){throw 'Refuse an existing installation.'}
$setup=[Reflection.Assembly]::LoadFile($Candidate)
$flags=[Reflection.BindingFlags]'Static,NonPublic'
$marker=Join-Path $root 'data\owned-check.txt'
$sentinel=[Guid]::NewGuid().ToString('N')
$record=Join-Path $root '.reflexcore-install.json'
$uninstall='HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\ReflexCore.'
. (Join-Path $PSScriptRoot '../tools/ReflexCore-ReleaseInputs.ps1')
. (Join-Path $PSScriptRoot '../tools/ReflexCore-WindowsPayload.ps1')
$candidateVersion=Get-ReflexSetupVersion $CandidateVersion
if($baselineVersion -ceq $candidateVersion){throw 'Upgrade witness needs distinct package versions.'}
$repository=Split-Path $PSScriptRoot -Parent
$copies=@(Get-ReflexWindowsPayloadCopies $repository @(Get-ReflexWindowsDependencyPackages $repository))
# The previous focused gate required at least 18 Chrome/Bridge sources in
# addition to three native/Studio binaries. Retain that lower bound rather
# than letting the much larger source tree mask a missing integration.
$integrationCopies=@($copies | Where-Object Relative -match '^(browser/chrome|plugins/reflexcore|\.agents/plugins)/')
if($integrationCopies.Count -lt 18){throw 'Missing product inputs.'}
$payloadEvidence=@(Get-ReflexWindowsPayloadEvidence $copies)

function Install-Candidate([Reflection.Assembly]$Assembly,[string]$Fault='none') {
    $method=$Assembly.GetType('InstallTransaction',$true).GetMethod('Install',$flags)
    # Windows PowerShell can preserve the PSObject wrapper from Join-Path
    # inside a reflection argument array. Bind both transactions by signature.
    $signature=[Func[string,bool,bool,bool,Threading.CancellationToken,Action[int],Action,bool]]
    $install=$method.CreateDelegate($signature)
    $cancel=[Threading.CancellationTokenSource]::new()
    $events=[Collections.Generic.List[int]]::new()
    $progress=[Action[int]]{param($value) $events.Add($value)}
    $sealing=[Action]{
        $events.Add(90)
        if($Fault -eq 'cancel'){$cancel.Cancel()}
        if($Fault -eq 'withdraw'){
            # Remove only this run's staged payload from publication after
            # validation. The real journal must restore the previous program.
            [IO.Directory]::Move("$stage\ReflexCore","$stage\withdrawn")
        }
    }
    try {
        $restart=$install.Invoke($root,$false,$false,$false,$cancel.Token,$progress,$sealing)
        if($Fault -ne 'none' -or $restart -or !$events.Contains(100)){throw 'Unexpected installation outcome.'}
    } catch {
        $cause=$_.Exception.GetBaseException()
        if(!$events.Contains(90) -or $events.Contains(100) -or $Fault -eq 'none' -or
           ($Fault -eq 'cancel' -and $cause -isnot [OperationCanceledException]) -or
           ($Fault -eq 'withdraw' -and $cause -isnot [IO.DirectoryNotFoundException])){throw}
    } finally {$cancel.Dispose()}
    if(Test-Path -LiteralPath $stage){throw 'Setup left a transaction directory.'}
}
function Read-ManagedInstallation([string]$Version) {
    $current=Get-Content -LiteralPath $record -Raw|ConvertFrom-Json
    $key=Get-ItemProperty -LiteralPath ($uninstall+$current.Id)
    if($current.Version -cne $Version -or $current.Transaction -cnotmatch '^[a-f0-9]{32}$' -or
       $key.DisplayVersion -cne $Version -or $key.InstallLocation -cne $root -or
       [IO.File]::ReadAllText("$root\VERSION.txt").Trim() -cne $Version -or
       !(Test-Path "$root\ReflexCore.exe") -or !(Test-Path "$root\ReflexCore-Uninstall.exe")){
        throw 'Setup record, launcher or shell registration mismatch.'
    }
    if($Version -ceq $candidateVersion){
        foreach($relative in (Get-ReflexReleaseInputs).Keys){
            if($relative.StartsWith('ReflexCore/')){
                Assert-ReflexReleaseInput $relative (Join-Path $root $relative.Substring('ReflexCore/'.Length))
            }
        }
        if([IO.File]::ReadAllText("$root\SOURCE-REVISION.txt").Trim() -cne $SourceRevision){throw 'Wrong installed source.'}
        # Verify the complete immutable copy contract, not just a manually
        # selected set of binaries, extension and plugin paths.
        Assert-ReflexWindowsPayloadEvidence $root $payloadEvidence -ManagedFiles $current.Files
        foreach($file in 'target/release/reflex-observer.exe','target/release/reflex-strategy-field.exe',
            'target/release/reflex-strategy-contour.exe','games/strategy/lab/controller.ps1.in',
            'games/strategy/lab/field.rs','games/strategy/lab/contour.rs.in',
            'games/strategy/lab/reference/Experience.txt','games/strategy/lab/reference/Hint.txt',
            'tools/Connect-ReflexCodex.ps1','tools/Invoke-DevObserver.ps1','tasks/Test-CodexSetup.ps1',
            'plugins/reflexcore/skills/reflex-desktop/SKILL.md',
            'plugins/reflexcore/.codex-plugin/plugin.json','.agents/plugins/marketplace.json'){
            if(!(Test-Path -LiteralPath (Join-Path $root $file) -PathType Leaf)){throw "Setup omitted $file"}
        }
    }
    return $current
}
function Remove-Candidate([bool]$Keep) {
    $prior=Read-ManagedInstallation $candidateVersion
    # Load the embedded uninstaller from bytes so the installed file can go.
    $remover=[Reflection.Assembly]::Load([IO.File]::ReadAllBytes("$root\ReflexCore-Uninstall.exe"))
    $method=$remover.GetType('InstallTransaction',$true).GetMethod('Remove',$flags)
    $method.CreateDelegate([Action[string,bool]]).Invoke($root,$Keep)
    if((Test-Path ($uninstall+$prior.Id)) -or (Test-Path $record) -or
       (Test-Path "$root\ReflexCore.exe") -or (Test-Path "$root\ReflexCore-Uninstall.exe")){
        throw 'Managed installation was not removed.'
    }
    if($Keep){
        if([IO.File]::ReadAllText($marker) -cne $sentinel -or
           [IO.File]::ReadAllText("$root\.reflexcore-retained") -cne $prior.Id){throw 'Retained data changed.'}
    }elseif(Test-Path $root){throw 'Disposable installation remains.'}
}

Install-Candidate $setup
$fresh=Read-ManagedInstallation $candidateVersion
# Use a child process so no loaded DLL blocks repair or removal.
& powershell.exe -STA -NoProfile -ExecutionPolicy Bypass -File "$root\tasks\Test-StrategySnapshot.ps1" -Root $root
if($LASTEXITCODE){throw 'Fresh installed reader or observer failed.'}
& python -B "$root\tasks\Test-FolderDiscovery.py" "$root\target\release\reflexcore.exe"
if($LASTEXITCODE){throw 'Fresh installed folder workflow failed.'}
Remove-Candidate $false
Write-Output 'Verified fresh Setup, installed folder checks and removal.'

Install-Candidate $Baseline
$previous=Read-ManagedInstallation $baselineVersion
[IO.File]::WriteAllText($marker,$sentinel)
$oldHash=(Get-FileHash "$root\target\release\reflexcore.exe").Hash
foreach($fault in 'cancel','withdraw'){
    Install-Candidate $setup $fault
    $recovered=Read-ManagedInstallation $baselineVersion
    if($recovered.Id -cne $previous.Id -or $recovered.Transaction -cne $previous.Transaction -or
       (Get-FileHash "$root\target\release\reflexcore.exe").Hash -cne $oldHash -or
       [IO.File]::ReadAllText($marker) -cne $sentinel){throw "Rollback failed for $fault"}
}
Write-Output "Verified cancellation and actual publication rollback to $baselineVersion."
Install-Candidate $setup
$updated=Read-ManagedInstallation $candidateVersion
if($updated.Id -cne $previous.Id -or $updated.Transaction -ceq $previous.Transaction -or
   [IO.File]::ReadAllText($marker) -cne $sentinel){throw 'Update failed to preserve data.'}
# Only the generated hosted installation is damaged for this repair check.
Remove-Item -LiteralPath "$root\browser\chrome\popup.css"
Install-Candidate $setup
$repaired=Read-ManagedInstallation $candidateVersion
if($repaired.Transaction -ceq $updated.Transaction -or $repaired.Id -cne $updated.Id){throw 'Repair did not replace the managed program.'}
Remove-Candidate $true
Install-Candidate $setup
$restored=Read-ManagedInstallation $candidateVersion
if($restored.Id -cne $previous.Id -or [IO.File]::ReadAllText($marker) -cne $sentinel){throw 'Retained data was not restored.'}
Remove-Candidate $false
Write-Output 'Verified update, missing-file repair by reinstall, retained data and complete removal.'
