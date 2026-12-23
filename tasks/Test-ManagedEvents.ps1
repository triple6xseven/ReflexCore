#Requires -Version 5.1
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot '../tools/ReflexCore-ManagedEvents.ps1')
$state=[ordered]@{thread='owned';turn=$null;state='unknown';failure=$null}
function Event($thread,$turn,$kind){
    @{method='error';params=@{threadId=$thread;turnId=$turn;willRetry=$false;error=@{codexErrorInfo=$kind;message='Not persisted'}}}
}
if(Update-ReflexManagedTurn $state (Event 'foreign' 'turn-a' 'usageLimitExceeded')){throw 'Foreign turn accepted'}
if(Update-ReflexManagedTurn $state (Event 'owned' 'turn-a' 'usageLimitExceeded')){throw 'Notification bound an unacknowledged turn'}
$state.turn='turn-a'
if(!(Update-ReflexManagedTurn $state (Event 'owned' 'turn-a' 'rateLimitExceeded')) -or $state.failure -ne 'temporary_rate_limit'){throw 'Temporary limit misclassified'}
if(!(Update-ReflexManagedTurn $state (Event 'owned' 'turn-a' 'contextWindowExceeded')) -or $state.failure -ne 'context_exhausted'){throw 'Context exhaustion misclassified'}
if(Update-ReflexManagedTurn $state (Event 'owned' 'turn-b' 'usageLimitExceeded')){throw 'Unrelated turn accepted'}
if(!(Update-ReflexManagedTurn $state (Event 'owned' 'turn-a' 'usageLimitExceeded')) -or $state.failure -ne 'allowance_exhausted'){throw 'Authoritative limit ignored'}
$null=Update-ReflexManagedTurn $state @{method='turn/completed';params=@{threadId='owned';turn=@{id='turn-a';status='failed';error=@{codexErrorInfo='other'}}}}
if($state.state -ne 'failed' -or $state.failure -ne 'allowance_exhausted'){throw 'Terminal event erased exhaustion evidence'}
$sample=@{method='thread/tokenUsage/updated';params=@{threadId='owned';turnId='turn-a';tokenUsage=@{last=@{inputTokens=10;cachedInputTokens=8;outputTokens=2;reasoningOutputTokens=1;totalTokens=12};total=@{inputTokens=26;cachedInputTokens=20;outputTokens=4;reasoningOutputTokens=2;totalTokens=30}}}}
if(Update-ReflexManagedTurn $state $sample -RecordUsage){throw 'Late tokens changed a terminal receipt'}
$state=[ordered]@{thread='owned';turn='turn-a';state='running'}
if(Update-ReflexManagedTurn $state $sample){throw 'Token receipt ignored the default-off gate'}
if(!(Update-ReflexManagedTurn $state $sample -RecordUsage)){throw 'Bound usage was not recorded'}
if(Update-ReflexManagedTurn $state $sample -RecordUsage){throw 'Duplicate total was counted'}
$sample.params.tokenUsage.total.totalTokens=29
if(Update-ReflexManagedTurn $state $sample -RecordUsage){throw 'Regressing total was counted'}
$sample.params.threadId='foreign'
$sample.params.tokenUsage.total.totalTokens=63
if(Update-ReflexManagedTurn $state $sample -RecordUsage){throw 'Other thread changed totals'}
if($state.tokens_last.cachedInputTokens -ne 8 -or $state.tokens_total.totalTokens -ne 30){throw 'Usage breakdowns were conflated'}
'PASS: managed event correlation, exhaustion classification and independent usage counters.'

if($env:OS -eq 'Windows_NT'){& (Join-Path $PSScriptRoot 'Test-ManagedTurnAcknowledgement.ps1')}
