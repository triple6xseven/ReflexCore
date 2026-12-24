#Requires -Version 5.1
# Pure MCP decoder and discovery schema. No Studio process, pipe or settings.
$ErrorActionPreference = 'Stop'
if ($PSVersionTable.PSEdition -ne 'Desktop') { throw 'Use Windows PowerShell for the .NET Framework bridge.' }
$tools = Join-Path $PSScriptRoot '..\tools'
Add-Type -Path @((Join-Path $tools 'ReflexCore-Queue.cs'), (Join-Path $tools 'ReflexCore-Mcp.cs'), (Join-Path $tools 'ReflexCore-McpLab.cs'), (Join-Path $tools 'ReflexCore-OracleObservationProtocol.cs')) -ReferencedAssemblies 'System.Core.dll','System.Web.Extensions.dll'
$bridge = [ReflexCore.Bridge.McpServer]
$flags = [Reflection.BindingFlags]'Static,NonPublic'
$decode = $bridge.GetMethod('ProbeReceipt', $flags)
$schema = $bridge.GetMethod('ProbeTool', $flags)
$id = $bridge.GetMethod('ProbeId', $flags)
$a = 'a' * 32
$b = 'b' * 32
$upper = 'A' * 32
$zero = '0' * 32
$script:checks = 0
function Check($Condition, [string]$Label) {
    if (!$Condition) { throw "Studio probe contract: $Label" }
    $script:checks++
}
function Expect-Receipt([string]$Response, [string]$Requested, [string]$Op, [string]$State, [string[]]$Fields, [string]$Ticket) {
    $value = $decode.Invoke($null, [object[]]@($Response, $Requested, $Op))
    Check ($value.state -ceq $State) "state for $Response"
    Check ((($value.PSObject.Properties.Name | Sort-Object) -join ',') -ceq (($Fields | Sort-Object) -join ',')) "packet shape for $Response"
    if ($Fields -ccontains 'ticket') { Check ($value.ticket -ceq $Ticket) "ticket for $Response" }
    if ($Fields -ccontains 'buttons') { Check ((@($value.buttons).Count -eq 1) -and ($value.buttons[0] -ceq 'probe')) 'fixed button list' }
}
function Reject-Receipt([string]$Response, [string]$Requested, [string]$Op) {
    $rejected = $false
    try { $null = $decode.Invoke($null, [object[]]@($Response, $Requested, $Op)) }
    catch {
        if ($_.Exception.GetBaseException() -isnot [IO.InvalidDataException]) { throw }
        $rejected = $true
    }
    Check $rejected "malformed or mismatched response accepted: $Response"
}

Expect-Receipt "SC1 ready $a" '-' read ready @('state','ticket','buttons') $a
foreach ($state in 'done','stopped','unconfirmed') {
    foreach ($op in 'read','probe','stop') {
        Expect-Receipt "SC1 $state $a" $a $op $state @('state','ticket') $a
    }
    Reject-Receipt "SC1 $state $a" '-' read
    Reject-Receipt "SC1 $state $a" $b read
    Reject-Receipt "SC1 $state $a $b" $a read
    Reject-Receipt "SC1 $state $upper" $a read
}
foreach ($state in 'invalid','busy','stale','expired') { Expect-Receipt "SC1 $state" $a read $state @('state') '' }
Reject-Receipt "SC1 ready $a" $a read
Reject-Receipt "SC1 ready $a" $a probe
foreach ($bad in @("SC1 ready $zero", "SC1 ready $upper", 'SC1 ready', "SC1 ready $a probe", "SC1  ready $a", "SC1`tready $a", "SC1 ready $a`n", "SC1 ready $a`r", "SC2 ready $a")) {
    Reject-Receipt $bad '-' read
}
foreach ($bad in @('SC1 unavailable', "SC1 busy $a", 'SC1', '')) { Reject-Receipt $bad $a read }
foreach ($bad in @($zero, $upper, "$a`n", "$a`r", "$a ", $a.Substring(1), '-', '', $null)) {
    $args1 = New-Object 'object[]' 1
    $args1[0] = $bad
    Check (-not $id.Invoke($null, $args1)) 'noncanonical ticket accepted'
}
Check ($id.Invoke($null, [object[]]@($a))) 'canonical ticket rejected'
Check ($id.Invoke($null, [object[]]@($b))) 'canonical second ticket rejected'

foreach ($press in $false,$true) {
    $tool = $schema.Invoke($null, [object[]]@($press))
    $inputSchema = $tool.inputSchema
    $packet = $tool.outputSchema.properties.packet
    $expectedName = if ($press) { 'press_control' } else { 'get_control_state' }
    $expectedFields = if ($press) { 'button,ticket' } else { 'ticket' }
    $expectedRequired = if ($press) { 'button,ticket' } else { '' }
    Check ($tool.name -ceq $expectedName) 'tool name'
    Check (($inputSchema.type -ceq 'object') -and !$inputSchema.additionalProperties) 'closed input schema'
    Check ((($inputSchema.properties.Keys | Sort-Object) -join ',') -ceq $expectedFields) 'exact schema argument fields'
    Check ((($inputSchema.required | Sort-Object) -join ',') -ceq $expectedRequired) 'exact schema required fields'
    Check ($inputSchema.properties['ticket'].type -ceq 'string') 'string ticket schema'
    if ($press) { Check (($inputSchema.properties['button'].PSObject.Properties['enum'].Value -join ',') -ceq 'probe,stop') 'fixed button enum' }
    Check ((!$tool.outputSchema.additionalProperties) -and (!$packet.additionalProperties)) 'closed output schema'
    Check ((($packet.properties.Keys | Sort-Object) -join ',') -ceq 'buttons,next_action,state,ticket') 'exact output schema fields'
    Check (($packet.required -join ',') -ceq 'state') 'required packet state'
    Check (($packet.properties['state'].PSObject.Properties['enum'].Value -join ',') -ceq 'ready,done,stopped,unconfirmed,invalid,busy,stale,expired,unavailable') 'bounded state enum'
    Check ($tool.annotations.readOnlyHint -eq (-not $press)) 'read-only annotation'
}
"PASS: $checks pure Studio probe decoder and schema checks. No Studio connection."
