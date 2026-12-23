# The development CI evidence contract: exact repository, commit, run and attempt.
# The v1 ledger is per Git worktree. Readers do not fetch, poll or repair it.
$script:ReflexCiRepo='triple6xseven/ReflexCore'
$script:ReflexCiLedgerName='reflex-ci-observations-v1.json'
$script:ReflexCiLedgerLimit=8192
$script:ReflexCiLedgerRows=24

function New-ReflexCiIdentity($Run,$Commit,$Attempt) {
    if($Run -isnot [string] -and $Run -isnot [int] -and $Run -isnot [long] -and $Run -isnot [ulong]){return}
    $id=[string]$Run
    $number=[uint64]0
    if($id -cnotmatch '\A[1-9][0-9]{0,19}\z' -or ![uint64]::TryParse($id,[ref]$number) -or
       $Commit -isnot [string] -or $Commit -cnotmatch '\A[a-f0-9]{40}\z' -or
       ($Attempt -isnot [int] -and $Attempt -isnot [long] -and $Attempt -isnot [uint32]) -or
       $Attempt -lt 1 -or $Attempt -gt [uint32]::MaxValue){return}
    [ordered]@{id=$id;commit=$Commit;attempt=[uint32]$Attempt}
}
function Get-ReflexCiIdentity($Packet) {
    if($Packet.task.ci) {
        $identity=New-ReflexCiIdentity $Packet.task.ci.run $Packet.task.ci.commit $Packet.task.ci.attempt
        if($Packet.pending_ci.run_id){
            $attempt=if($null -eq $Packet.pending_ci.attempt){$identity.attempt}else{$Packet.pending_ci.attempt}
            $pending=New-ReflexCiIdentity $Packet.pending_ci.run_id $Packet.pending_ci.commit $attempt
            if(!(Test-ReflexCiIdentity $identity $pending)){return}
        }
        return $identity
    }
    # Pre-structured checkpoints did not have an attempt field.
    $attempt=if($null -eq $Packet.pending_ci.attempt){1}else{$Packet.pending_ci.attempt}
    New-ReflexCiIdentity $Packet.pending_ci.run_id $Packet.pending_ci.commit $attempt
}
function Test-ReflexCiIdentity($Identity,$Entry) {
    $Identity -and $Entry -and $Identity.id -ceq $Entry.id -and
        $Identity.commit -ceq $Entry.commit -and $Identity.attempt -eq $Entry.attempt
}
function ConvertTo-ReflexCiStatus($Status,$Conclusion) {
    # GitHub status/conclusion are enums. Unknown new bounded values remain
    # observations, but never silently normalize into success or failure.
    if($Status -isnot [string] -or $Status -cnotmatch '\A[a-z_]{1,32}\z' -or
       ($null -ne $Conclusion -and
        ($Conclusion -isnot [string] -or $Conclusion -cnotmatch '\A[a-z_]{1,32}\z'))){return}
    [ordered]@{status=$Status;conclusion=$Conclusion}
}
function Get-ReflexCiResult($Entry) {
    if(!$Entry){return 'unknown'}
    if($Entry.status -ceq 'completed'){
        if($Entry.conclusion -ceq 'success'){return 'successful'}
        if($Entry.conclusion -ceq 'failure'){return 'failed'}
    }elseif($Entry.status -cin 'queued','in_progress' -and $null -eq $Entry.conclusion){
        return 'pending'
    }
    'unknown'
}
function ConvertFrom-ReflexCiResponse($Identity,$Response) {
    if(!$Identity -or !$Response -or $Response.repository.full_name -isnot [string] -or
       $Response.repository.full_name -cne $script:ReflexCiRepo){return}
    $actual=New-ReflexCiIdentity $Response.id $Response.head_sha $Response.run_attempt
    $status=ConvertTo-ReflexCiStatus $Response.status $Response.conclusion
    if(!(Test-ReflexCiIdentity $Identity $actual) -or !$status){return}
    [ordered]@{id=$actual.id;commit=$actual.commit;attempt=$actual.attempt;status=$status.status;conclusion=$status.conclusion}
}
function Read-ReflexCiLedger([string]$Path) {
    $stream=[IO.File]::Open($Path,'Open','Read','Read')
    try{
        if($stream.Length -gt $script:ReflexCiLedgerLimit){throw 'CI snapshot exceeds its budget'}
        $bytes=New-Object byte[] ([int]$stream.Length)
        $offset=0
        while($offset -lt $bytes.Length){
            $read=$stream.Read($bytes,$offset,$bytes.Length-$offset)
            if(!$read){throw 'CI snapshot changed during read'}
            $offset+=$read
        }
        $encoding=[Text.UTF8Encoding]::new($false,$true)
        $ledger=$encoding.GetString($bytes).TrimStart([char]0xfeff)|ConvertFrom-Json
    }finally{$stream.Dispose()}
    if($ledger.repo -isnot [string] -or $ledger.repo -cne $script:ReflexCiRepo -or $ledger.runs -isnot [array] -or
       $ledger.runs.Count -gt $script:ReflexCiLedgerRows){throw 'Invalid CI snapshot'}
    $keys=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach($row in $ledger.runs){
        $identity=New-ReflexCiIdentity $row.id $row.commit $row.attempt
        $status=ConvertTo-ReflexCiStatus $row.status $row.conclusion
        # The existing v1 writer stored a UTC observation time. No timestamp
        # interpretation is used to turn an old observation into a live one.
        if($row.observed_utc -is [datetime]){
            # Preserve the original instant on shells whose JSON parser
            # materializes ISO timestamps as DateTime objects.
            $row.observed_utc=$row.observed_utc.ToUniversalTime().ToString('o')
        }
        $stamp=[datetime]::MinValue
        if(!$identity -or !$status -or $row.id -isnot [string] -or
           $row.observed_utc -isnot [string] -or $row.observed_utc -cnotmatch '\A[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}(\.[0-9]{1,7})?Z\z' -or
           !$keys.Add($identity.id+'/'+$identity.attempt) -or
           ![datetime]::TryParse($row.observed_utc,[Globalization.CultureInfo]::InvariantCulture,
                [Globalization.DateTimeStyles]::RoundtripKind,[ref]$stamp)){throw 'Invalid CI observation'}
    }
    $ledger
}
function Find-ReflexCiObservation([string]$GitDirectory,$Identity) {
    if(!$Identity){return}
    try{
        $ledger=Read-ReflexCiLedger (Join-Path $GitDirectory $script:ReflexCiLedgerName)
        $match=@($ledger.runs|Where-Object {Test-ReflexCiIdentity $Identity $_})
        # Multiple apparent matches cannot be disambiguated by file order.
        if($match.Count -eq 1){$match[0]}
    }catch{}
}
function Get-ReflexCiEvidence($Identity,$Entry,[string]$Source) {
    if(!(Test-ReflexCiIdentity $Identity $Entry)){
        $Entry=$null
        $Source='unavailable'
    }
    # Use one projection for Tip-Top and MCP reconciliation. Do not copy
    # the complete transport response or timestamp into a freshness digest.
    [ordered]@{
        actual_sha=$Entry.commit
        actual_run=$(if($Entry){[uint64]$Entry.id}else{$null})
        actual_attempt=$Entry.attempt
        status=$Entry.status;conclusion=$Entry.conclusion
        outcome=(Get-ReflexCiResult $Entry);source=$Source
    }
}
function Save-ReflexCiObservation([string]$GitDirectory,$Entry) {
    $path=Join-Path $GitDirectory $script:ReflexCiLedgerName
    $pin=[IO.File]::Open($path+'.lock','OpenOrCreate','Write','None')
    $tmp=$path+'.'+[guid]::NewGuid().ToString('N')
    try{
        $prior=@()
        if([IO.File]::Exists($path)){
            $ledger=Read-ReflexCiLedger $path
            $prior=@($ledger.runs|Where-Object {$_.id -cne $Entry.id -or $_.attempt -ne $Entry.attempt}|
                Select-Object -First ($script:ReflexCiLedgerRows-1))
        }
        $data=[ordered]@{repo=$script:ReflexCiRepo;runs=@($Entry)+$prior}
        $encoding=[Text.UTF8Encoding]::new($false)
        $bytes=$encoding.GetBytes(($data|ConvertTo-Json -Depth 5 -Compress))
        if($bytes.Length -gt $script:ReflexCiLedgerLimit){throw 'CI snapshot exceeds its budget'}
        [IO.File]::WriteAllBytes($tmp,$bytes)
        if([IO.File]::Exists($path)){[IO.File]::Replace($tmp,$path,($path+'.previous'))}
        else{[IO.File]::Move($tmp,$path)}
    }finally{
        if([IO.File]::Exists($tmp)){[IO.File]::Delete($tmp)}
        $pin.Dispose()
    }
}
