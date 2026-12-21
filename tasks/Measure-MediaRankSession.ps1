# Called only from the generated, redirected profile in Test-MediaSubjects.ps1.
# Never pass user queues, images, model paths or prompts to this harness.
function Read-RankingBytes([IO.Stream]$Pipe,[int]$Size) {
    $data = [byte[]]::new($Size)
    $position = 0
    while ($position -lt $Size) {
        $op = $Pipe.ReadAsync($data,$position,($Size - $position))
        if (!$op.Wait(60000) -or !$op.Result) { throw 'Incomplete session response.' }
        $position += $op.Result
    }
    return ,$data
}

function Measure-SubjectSession([string]$ReferenceNative, [object[]]$Cases) {
    if ($env:LOCALAPPDATA -cne $scratch -or (Split-Path -Leaf $scratch) -cnotmatch '^media-subjects-[0-9a-f]{32}$') {
        throw 'Requires the owned redirected profile.'
    }
    $reference = (Get-FileHash -LiteralPath $ReferenceNative).Hash
    $rollover = $Cases.Count -eq 16
    if ($Cases.Count -notin 15,16) { throw 'Unknown session measurement.' }
    $s = [Diagnostics.ProcessStartInfo]::new($exe,'browser media-rank-session')
    $s.WorkingDirectory = $scratch
    $s.UseShellExecute = $false
    $s.CreateNoWindow = $true
    $s.RedirectStandardInput = $s.RedirectStandardOutput = $s.RedirectStandardError = $true
    $samples = [Collections.Generic.List[object]]::new()
    $i = 0
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $proc = [Diagnostics.Process]::Start($s)
    try {
        $pipe = $proc.StandardInput.BaseStream
        $read = $proc.StandardOutput.BaseStream
        $discard = $proc.StandardError.BaseStream.CopyToAsync([IO.Stream]::Null)
        foreach ($sample in $cases) {
            $bytes = $utf8.GetBytes(($sample.request | ConvertTo-Json -Compress) + [Environment]::NewLine)
            $cpu = if ($i) { $proc.TotalProcessorTime.TotalMilliseconds } else { 0 }
            if ($i) { $clock.Restart() }
            $i++
            $pipe.WriteByte($i)
            $pipe.Flush()
            if ((Read-RankingBytes $read 1)[0] -ne $i) { throw "No warm admission at request $i. Check memory headroom." }
            $pipe.Write($bytes,0,$bytes.Length)
            $pipe.Flush()
            $header = Read-RankingBytes $read 4
            $len = [int]$header[2] + 256 * [int]$header[3]
            $flags = [int]($i -lt 16) + 2 * [int]$sample.hit
            if ($header[0] -ne $i -or $header[1] -ne $flags -or $len -lt 1 -or $len -gt 8192) {
                throw "Unexpected session frame or early retirement at $i."
            }
            $raw = Read-RankingBytes $read $len
            $clock.Stop()
            $resident = $peak = $private = $null
            if ($i -lt 16) {
                $proc.Refresh()
                $resident = $proc.WorkingSet64
                $peak = $proc.PeakWorkingSet64
                $private = $proc.PrivateMemorySize64
            }
            $wall = [Math]::Round($clock.Elapsed.TotalMilliseconds,2)
            $answer = $utf8.GetString($raw) | ConvertFrom-Json
            Assert-SubjectScores $answer $sample.request
            $expected = $sample.expected
            foreach ($key in 'version','remembered','encoded','reused','rows','unavailable') {
                if (($answer.$key | ConvertTo-Json -Compress) -cne ($expected.$key | ConvertTo-Json -Compress)) {
                    throw "One-shot and session disagree at $i on $key."
                }
            }
            $textHit = ($header[1] -band 2) -ne 0
            $samples.Add([ordered]@{
                ordinal=$i; exact_scores=$true; text_reused=$textHit; baseline=$sample.baseline;
                wall_ms=$wall; native_ms=$answer.elapsed_ms; text_ms=$answer.text_ms;
                cpu_ms=($proc.TotalProcessorTime.TotalMilliseconds - $cpu);
                working_set=$resident; peak_ws=$peak; private_bytes=$private
            })
            if ($i -eq 1) {
                $held = $false
                try { $test = [IO.File]::Open((Join-Path $models 'vocab.txt'),'Open','Read','None'); $test.Dispose() }
                catch [IO.IOException] { $held = $true }
                if (!$held) { throw 'No pin on the disposable model asset.' }
            }
        }
        $idle = [Diagnostics.Stopwatch]::StartNew()
        $cpu = $proc.TotalProcessorTime.TotalMilliseconds
        $timeout = if ($rollover) { 5000 } else { 26000 }
        if (!$proc.WaitForExit($timeout) -or $proc.ExitCode -ne 0 -or
            (!$rollover -and $idle.ElapsedMilliseconds -lt 18500)) { throw 'Retirement boundary unconfirmed.' }
        [void]$discard.GetAwaiter().GetResult()
        if ($read.ReadByte() -ne -1) { throw 'Unsolicited session output.' }
        $test = [IO.File]::Open((Join-Path $models 'vocab.txt'),'Open','Read','None')
        $test.Dispose()
        if ((Get-FileHash -LiteralPath $ReferenceNative).Hash -cne $reference) { throw 'Reference changed.' }
        [ordered]@{reference=$reference; samples=$samples.ToArray(); pinned=$held;
            request_cap=$rollover; exit_ms=$idle.ElapsedMilliseconds; tail_cpu_ms=($proc.TotalProcessorTime.TotalMilliseconds-$cpu)}
    } finally {
        $proc.StandardInput.BaseStream.Dispose()
        if (!$proc.WaitForExit(5000) -and $proc.Path -ieq $exe) { $proc.Kill(); $proc.WaitForExit() }
        $proc.Dispose()
    }
}

function Compare-SubjectRequests([string]$ReferenceNative) {
    $cases = [Collections.Generic.List[object]]::new()
    # Reference and warm workers run separately to avoid competing for memory.
    # No persistent vectors for uncached trials. The 13-image trials reuse
    # only the deliberately populated, encrypted fixture cache.
    for ($i=0; $i -lt 15; $i++) {
        $lang = [int]([Math]::Floor($i / 2) % 4)
        $cached = $i -ge 6
        $ids = if ($cached) { $drawingIds } else { $drawingIds[1] }
        $case = @{ids=@($ids); include=$fixture.expected[1].words[$lang]; exclude=$fixture.expected[0].words[$lang];
                  minimum=@(240,270,300)[$i%3]; remember=$cached}
        if ($i -eq 12) { $case.include = $fixture.expected[1].words[0].ToUpperInvariant() + '!' }
        if ($i -eq 13) { $case.exclude = $null }
        if ($i -eq 14) { $case.exclude = $fixture.expected[2].words[$lang] }
        $baseReply = Invoke-SubjectWorker 'media-rank' $case -Native $ReferenceNative
        Assert-SubjectScores $baseReply $case
        $cases.Add(@{request=$case; expected=$baseReply; baseline=$timings[$timings.Count-1]; hit=($i -in 1,3,5,7,9,11)})
    }
    $measured = Measure-SubjectSession $ReferenceNative $cases.ToArray()
    # Check the request cap with an existing verified cache entry. No extra
    # photographs or new one-shot samples are needed for this boundary.
    $repeat = foreach ($i in 1..16) {
        $trial = $cases[6].Clone()
        $trial.hit = $i -gt 1
        $trial
    }
    $cap = Measure-SubjectSession $ReferenceNative $repeat
    $measured.cap = @{ count=$cap.samples.Count; exit_ms=$cap.exit_ms; pinned=$cap.pinned }
    $measured
}
