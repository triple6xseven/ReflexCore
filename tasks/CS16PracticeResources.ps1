# Resource admission and reporting shared by owned approach fixtures.
function Write-PracticeReceipt([string]$Path, $Value) {
    $temporary = $Path + '.pending-' + [guid]::NewGuid().ToString('N')
    try {
        $json = ConvertTo-Json -InputObject $Value -Depth 9
        [IO.File]::WriteAllText($temporary, $json, [Text.UTF8Encoding]::new($false))
        if ([IO.File]::Exists($Path)) { [IO.File]::Replace($temporary, $Path, [NullString]::Value) }
        else { [IO.File]::Move($temporary, $Path) }
    } finally { [IO.File]::Delete($temporary) }
}

function Get-PracticeResourceSample([string]$Phase, [Diagnostics.Stopwatch]$Clock, [int[]]$OwnedIds = @()) {
    $memory = Get-CimInstance Win32_PerfFormattedData_PerfOS_Memory -OperationTimeoutSec 3
    if (!$memory -or $memory.CommitLimit -le $memory.CommittedBytes -or $memory.AvailableMBytes -lt 0) {
        throw 'Host memory counters are unavailable.'
    }
    $groups = @(Get-Process -ErrorAction SilentlyContinue | Group-Object ProcessName | ForEach-Object {
        [pscustomobject]@{
            process = $_.Name
            count = $_.Count
            private_mib = [math]::Round(($_.Group.PrivateMemorySize64 | Measure-Object -Sum).Sum / 1MB, 2)
            working_mib = [math]::Round(($_.Group.WorkingSet64 | Measure-Object -Sum).Sum / 1MB, 2)
        }
    })
    $owned = @()
    if ($OwnedIds.Count -gt 0) {
        $owned = @(Get-Process -Id $OwnedIds -ErrorAction SilentlyContinue | ForEach-Object {
            [pscustomobject]@{
                process = $_.ProcessName
                private_mib = [math]::Round($_.PrivateMemorySize64 / 1MB, 2)
                working_mib = [math]::Round($_.WorkingSet64 / 1MB, 2)
                cpu_s = [math]::Round($_.TotalProcessorTime.TotalSeconds, 3)
            }
        })
    }
    [pscustomobject]@{
        phase = $Phase
        elapsed_s = [math]::Round($Clock.Elapsed.TotalSeconds, 3)
        available_mib = [int]$memory.AvailableMBytes
        commit_free_mib = [math]::Floor(($memory.CommitLimit - $memory.CommittedBytes) / 1MB)
        top_private = @($groups | Sort-Object private_mib -Descending | Select-Object -First 8)
        relevant = @($groups | Where-Object process -Match '^(cargo|rustc|link|cl|amxxpc|ollama.*|llama.*|hlds|hl|cstrike|reflex.*|codex|ChatGPT|robocopy)$' | Sort-Object process)
        owned = $owned
    }
}

function Assert-PracticeAdmission($Sample, [switch]$Preflight) {
    # The steady-state hard floors match the learning contract.
    $ram = if ($Preflight) { 2048 } else { 1536 }
    $commit = if ($Preflight) { 2560 } else { 2048 }
    if ($Sample.available_mib -lt $ram -or $Sample.commit_free_mib -lt $commit) {
        throw "Resource admission refused in $($Sample.phase): available RAM $($Sample.available_mib)/$ram MiB, commit headroom $($Sample.commit_free_mib)/$commit MiB."
    }
    $overlap = @($Sample.relevant | Where-Object process -Match '^(cargo|rustc|link|cl|hl|cstrike|ollama_llama_server|llama-server|reflex-vision-capture)$')
    if ($overlap.Count) {
        throw ('Owned practice deferred for active work: ' + ($overlap.process -join ', '))
    }
}
