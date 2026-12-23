#Requires -Version 5.1
function New-ReflexManagedTurn($Thread,$Turn) {
    [ordered]@{v=1;thread=$Thread;turn=$Turn;state='unknown';failure=$null;retry_reported=$false;plan_steps=0;plan_completed=0;total_tokens=$null}
}
function Get-ReflexManagedEventTurn($Message,$Thread) {
    $data=$Message.params
    if($data.threadId -isnot [string] -or $data.threadId -cne $Thread){return}
    $id=if($data.turn){$data.turn.id}else{$data.turnId}
    if($id -is [string] -and $id -cmatch '\A[a-zA-Z0-9-]{1,64}\z'){return $id}
}
function Update-ReflexManagedTurn($State,$Message,[switch]$RecordUsage) {
    if(!$State.turn -or $State.state -cin 'completed','failed','interrupted'){return $false}
    if((Get-ReflexManagedEventTurn $Message $State.thread) -cne $State.turn){return $false}
    $data=$Message.params
    switch -CaseSensitive ($Message.method){
        'turn/started' { $State.state='running' }
        'turn/plan/updated' {
            $steps=@($data.plan | Select-Object -First 32)
            $State.plan_steps=$steps.Count
            $State.plan_completed=@($steps | Where-Object {$_.status -ceq 'completed'}).Count
        }
        'thread/tokenUsage/updated' {
            # No inference from account allowance. Accept only the cumulative
            # counter for an already bound thread and turn, once per increase.
            if(!$RecordUsage -or !$State.turn){return $false}
            $tokens=$data.tokenUsage.total.totalTokens
            if(($tokens -isnot [int] -and $tokens -isnot [long]) -or $tokens -lt 0 -or
               ($null -ne $State.total_tokens -and $tokens -le $State.total_tokens)){return $false}
            $State.total_tokens=[long]$tokens
            foreach($name in 'last','total'){
                $fields=[ordered]@{}
                foreach($key in 'inputTokens','cachedInputTokens','outputTokens','reasoningOutputTokens','totalTokens'){
                    $value=$data.tokenUsage.$name.$key
                    if(($value -is [int] -or $value -is [long]) -and $value -ge 0 -and $value -le $tokens){
                        $fields[$key]=[long]$value
                    }
                }
                $State.Remove("tokens_$name")
                if($fields.Count){$State["tokens_$name"]=$fields}
            }
        }
        'error' {
            if($State.failure -ne 'allowance_exhausted'){$State.failure=Get-ReflexManagedFailure $data.error.codexErrorInfo}
            $State.retry_reported=$data.willRetry -eq $true
        }
        'turn/completed' {
            $State.state=switch -CaseSensitive ($data.turn.status){
                'completed' {'completed'}
                'failed' {'failed'}
                'interrupted' {'interrupted'}
                default {'unknown'}
            }
            if($State.state -eq 'failed' -and $data.turn.error -and $State.failure -ne 'allowance_exhausted'){$State.failure=Get-ReflexManagedFailure $data.turn.error.codexErrorInfo}
        }
        default { return $false }
    }
    return $true
}
function Get-ReflexManagedFailure($Kind) {
    switch -CaseSensitive ($Kind) {
        'usageLimitExceeded' {'allowance_exhausted'}
        'rateLimitExceeded' {'temporary_rate_limit'}
        'contextWindowExceeded' {'context_exhausted'}
        default {'unknown'}
    }
}

function Get-ReflexManagedKey([string]$ThreadId){
    $sha=[Security.Cryptography.SHA256]::Create()
    try { ([BitConverter]::ToString($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($ThreadId)))).Replace('-','').ToLowerInvariant() }
    finally { $sha.Dispose() }
}
