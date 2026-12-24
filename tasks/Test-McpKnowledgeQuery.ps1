#Requires -Version 5.1
# Parse and exercise the exact knowledge-query validator and argument branch.
# No server, observer, registry, external connector, live queue or desktop.
$ErrorActionPreference='Stop'
$checks=0
function Require([bool]$Condition,[string]$Reason) {
    $script:checks++
    if(!$Condition){throw $Reason}
}
$tokens=$null
$errors=$null
$ast=[System.Management.Automation.Language.Parser]::ParseFile(
    (Join-Path $PSScriptRoot '../tools/ReflexCore-Mcp.ps1'),[ref]$tokens,[ref]$errors)
Require (!$errors.Count) 'MCP launcher parse failed'
$definitions=@($ast.FindAll({param($n)
    $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and
    $n.Name -ceq 'Test-ReflexMcpKnowledgeQuery'
},$true))
Require ($definitions.Count -eq 1) 'Missing or ambiguous knowledge-query validator'
. ([scriptblock]::Create($definitions[0].Extent.Text))
$branches=@($ast.FindAll({param($n)
    $n -is [System.Management.Automation.Language.IfStatementAst] -and
    $n.Clauses[0].Item1.Extent.Text -ceq '$request.ContainsKey(''memory_query'')'
},$true))
Require ($branches.Count -eq 1) 'Missing or ambiguous knowledge-query argument branch'
$queryBranch=[scriptblock]::Create($branches[0].Extent.Text)

function New-Request {
    return ,([Collections.Generic.Dictionary[string,object]]::new([StringComparer]::Ordinal))
}
function Check-Query([string]$Name,$Value,[bool]$Allowed) {
    $valid=Test-ReflexMcpKnowledgeQuery $Value
    Require ($valid -is [bool] -and $valid -eq $Allowed) "Incorrect validator decision: $Name"
    $request=New-Request
    $request.Add('memory_query',$Value)
    $scope='bridge'
    $observerArguments=$null
    $accepted=$false
    try {
        . $queryBranch
        $accepted=$true
    }catch{
        Require ($_.Exception.Message -ceq 'Invalid knowledge query') "Unexpected branch rejection: $Name"
    }
    Require ($accepted -eq $Allowed) "Incorrect argument branch decision: $Name"
    if($Allowed){
        $nativeArguments=[string[]]$observerArguments
        Require ($nativeArguments.Count -eq 4 -and $nativeArguments[0] -ceq 'find' -and
            $nativeArguments[1] -ceq 'auto' -and $nativeArguments[2] -ceq $scope -and
            [string]::Equals($nativeArguments[3],$Value,[StringComparison]::Ordinal)) "Query not preserved as one exact argument: $Name"
    }else{
        Require ($null -eq $observerArguments) "Rejected query constructed observer arguments: $Name"
    }
}
function Text-FromCodes([int[]]$Codes) {
    return (-join ($Codes | ForEach-Object {[char]$_}))
}
# The script itself is ASCII: Windows PowerShell 5.1 must not rely on a BOM
# or the host's default legacy code page to construct these Unicode fixtures.
$russianUpper=Text-FromCodes ((0x0410..0x042F)+0x0401)
$russianLower=Text-FromCodes ((0x0430..0x044F)+0x0451)
$cyrillic=Text-FromCodes @(0x043F,0x043E,0x0438,0x0441,0x043A,32,0x043F,0x0430,0x043C,0x044F,0x0442,0x0438)
$letter=[string][char]0x0451
Check-Query 'ASCII allowlist' 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789 -_./' $true
Check-Query 'Russian capitals and Yo' $russianUpper $true
Check-Query 'Russian lowercase and yo' $russianLower $true
Check-Query 'Russian/English mixed' ($cyrillic+' Codex-v2/docs') $true
Check-Query 'Leading dash' '-fixture-query' $true
Check-Query 'Spacing preserved' ('  '+$cyrillic+'  ') $true
Check-Query 'ASCII one byte' 'x' $true
Check-Query 'ASCII exactly 128 bytes' ('x'*128) $true
Check-Query 'ASCII 129 bytes' ('x'*129) $false
Check-Query 'Russian exactly 128 bytes' ($letter*64) $true
Check-Query 'Russian 130 bytes' ($letter*65) $false
Check-Query 'Mixed exactly 128 bytes' (('x'*126)+$letter) $true
Check-Query 'Mixed 129 bytes' (('x'*127)+$letter) $false
Check-Query 'Empty' '' $false
Check-Query 'All spaces' (' '*128) $false
Check-Query 'Number not a string' 12 $false
Check-Query 'Null' $null $false
Check-Query 'Array not a string' @('alpha','beta') $false
Check-Query 'Boolean not a string' $true $false
$allowedAscii='ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789 -_./'
for($code=0;$code -lt 128;$code++){
    $character=[string][char]$code
    if(!$allowedAscii.Contains($character)){
        Check-Query ("Rejected ASCII code {0:X2}" -f $code) ('a'+$character+'b') $false
    }
}
foreach($code in @(0x00A0,0x00E9,0x0130,0x0301,0x0402,0x0404,0x0456,0x0491,0x200B,0x200D,
    0x2028,0x2029,0x202E,0x2066,0x2069,0x212A,0xD800,0xFF21)){
    Check-Query ("Rejected non-allowlisted code {0:X4}" -f $code) ('a'+[char]$code+'b') $false
}
Check-Query 'Surrogate-pair emoji' ('a'+[char]::ConvertFromUtf32(0x1F600)+'b') $false

# Preserve the existing mutually exclusive memory modes and their typed
# argument construction, independent of the expanded text alphabet.
foreach($extra in 'memory_topic','memory_history','since_commit'){
    $request=New-Request
    $request.Add('memory_query',$cyrillic)
    $request.Add($extra,'fixture')
    $observerArguments=$null
    $scope='bridge'
    $refused=$false
    try {. $queryBranch}catch{$refused=$_.Exception.Message -ceq 'Invalid knowledge query'}
    Require ($refused -and $null -eq $observerArguments) "Knowledge query accepted exclusive field $extra"
}
$request=New-Request
$request.Add('memory_topic','fixture-report-01')
$request.Add('since_commit',('a'*40))
$scope='universal'
. $queryBranch
Require (($observerArguments -join '|') -ceq ('recall|fixture-report-01|universal|'+('a'*40))) 'Existing exact topic comparison changed'
$request.Add('memory_history','yes')
. $queryBranch
Require (($observerArguments -join '|') -ceq ('recall-history|fixture-report-01|universal|'+('a'*40))) 'Existing history topic comparison changed'
"PASS: $checks knowledge-query validator and argument-boundary checks (isolated launcher AST)."
