#Requires -Version 5.1
# Disposable launcher/runtime installations, no workers, UI, or live settings.
$ErrorActionPreference='Stop'
$root=Join-Path ([IO.Path]::GetTempPath()) ('Reflex-runtime-discovery-'+[guid]::NewGuid().ToString('N'))
if(Test-Path -LiteralPath $root){throw 'Use a fresh scratch directory'}
[void][IO.Directory]::CreateDirectory($root)
$tag=[guid]::NewGuid().ToString('N')
$marker=Join-Path $root 'fixture.owned'
[IO.File]::WriteAllText($marker,$tag)
$child=$null
$tools=Join-Path $PSScriptRoot '..\tools'
$windowsPowerShell="$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
$launcher=Join-Path $root 'launcher'
$separate=Join-Path $root 'runtime'
function Require($Condition,[string]$Detail){if(!$Condition){throw $Detail}}
function Close-Client {
    if($script:child){
        if(!$script:child.HasExited){
            $script:child.StandardInput.Close()
            if(!$script:child.WaitForExit(3000)){$script:child.Kill();$script:child.WaitForExit()}
        }
        $script:child.Dispose()
        $script:child=$null
    }
}
function Start-Client([string]$RuntimeRoot){
    $start=[Diagnostics.ProcessStartInfo]::new()
    $start.FileName=$windowsPowerShell
    $start.Arguments='-NoLogo -NoProfile -NonInteractive -File "'+(Join-Path $launcher 'tools\ReflexCore-Mcp.ps1')+'"'
    if($RuntimeRoot){$start.Arguments+=' -RuntimeRoot "'+$RuntimeRoot+'"'}
    $start.WorkingDirectory=$launcher
    $start.UseShellExecute=$false
    $start.CreateNoWindow=$true
    $start.RedirectStandardInput=$true
    $start.RedirectStandardOutput=$true
    $start.RedirectStandardError=$true
    $script:child=[Diagnostics.Process]::Start($start)
    $script:serial=0
}
function Invoke-Method([string]$Method,[hashtable]$Params,[switch]$Notification){
    $body=@{jsonrpc='2.0';method=$Method;params=$Params}
    if(!$Notification){$body.id=++$script:serial}
    $child.StandardInput.WriteLine(($body|ConvertTo-Json -Compress -Depth 8))
    if($Notification){return}
    $read=$child.StandardOutput.ReadLineAsync()
    if(!$read.Wait(10000)){throw "MCP timed out: $Method"}
    if(!$read.Result){
        if($child.HasExited){throw "MCP exited: $($child.StandardError.ReadToEnd())"}
        throw "MCP missing reply: $Method"
    }
    $reply=$read.Result|ConvertFrom-Json
    Require ($reply.id -eq $body.id -and !$reply.error) "Unexpected MCP RPC response: $Method"
    $reply.result
}
function Invoke-Tool([string]$Name,[hashtable]$Arguments){
    Invoke-Method 'tools/call' @{name=$Name;arguments=$Arguments}
}
function Prove-Discovery([string]$RuntimeRoot,[bool]$Compatible,[string]$Project){
    try{
        Start-Client $RuntimeRoot
        $hello=Invoke-Method initialize @{protocolVersion='2025-06-18'}
        Require ($hello.serverInfo.name -ceq 'reflexcore') 'MCP identity missing'
        Invoke-Method 'notifications/initialized' @{} -Notification
        $catalog=(Invoke-Method 'tools/list' @{}).tools
        Require ($catalog.Count -eq $(if($Compatible){13}else{12})) 'Wrong regular tool count'
        foreach($name in 'list_skills','list_projects','submit_handoff_check','submit_saved_handoff','get_task_result','cancel_task','get_connection_evidence','get_submission_status'){
            Require ($catalog.name -ccontains $name) "Lost existing runtime tool: $name"
        }
        Require (($catalog.name -ccontains 'submit_composition') -eq $Compatible) 'MCP discovery disagrees with runtime compatibility'
        # These remain developer-only in the current main. Discovery here
        # only checks their absence; it does not fetch or invoke controls.
        foreach($name in 'get_control_state','press_control','get_shared_controls','press_shared_button','get_window_observation'){
            Require ($catalog.name -cnotcontains $name) "Developer-only tool advertised by regular launcher: $name"
        }
        $lookup=$catalog|Where-Object name -ceq 'get_submission_status'
        Require ($lookup.annotations.readOnlyHint -eq $true -and $lookup.annotations.destructiveHint -eq $false -and
            $lookup.annotations.openWorldHint -eq $false -and $lookup.inputSchema.additionalProperties -eq $false -and
            (($lookup.inputSchema.required|Sort-Object) -join ',') -ceq 'method,submission_id') 'Submission lookup must remain an exact read-only recovery tool'
        if($Compatible){
            $submit=$catalog|Where-Object name -ceq 'submit_composition'
            $schema=$submit.inputSchema
            Require ($schema.additionalProperties -eq $false -and (($schema.required|Sort-Object) -join ',') -ceq 'destination,editor,goal,project,suffix' -and
                (($schema.properties.PSObject.Properties.Name|Sort-Object) -join ',') -ceq 'destination,editor,goal,project,second_destination,second_suffix,submission_id,suffix') 'Composition client schema not exact'
            Require ($schema.properties.submission_id.type -ceq 'string' -and $schema.properties.submission_id.minLength -eq 32 -and
                $schema.properties.submission_id.maxLength -eq 32) 'Missing submission identity capability'
            # Old or unknown client fields must not become a general input proxy.
            $bad=@{project=$Project;goal='editor.derive_copy';editor='winforms-background';destination='new.txt';suffix=' fixture';submission_id=('0'*32)}
            Require ((Invoke-Tool submit_composition $bad).isError) 'Zero submission identity accepted'
            $bad.submission_id='0123456789abcdef0123456789abcdef';$bad.text='ignored fixture'
            Require ((Invoke-Tool submit_composition $bad).isError) 'Unknown editor text argument accepted'
        }
        $listSkills=$catalog|Where-Object name -ceq 'list_skills'
        Require ($listSkills.outputSchema.required -ccontains 'runtime_composition') 'Runtime composition status missing from output schema'
        $skills=Invoke-Tool list_skills @{}
        Require (!$skills.isError) 'Synthetic installed registry unavailable'
        $expected=if($Compatible){'same_installation'}else{'incompatible_queue'}
        Require ($skills.structuredContent.runtime_composition -ceq $expected) 'Runtime composition status misreported'
        # The compatible and split registries can both expose native plans;
        # only compatible discovery is permitted to expose the submit method.
        Require ($skills.structuredContent.compositions.Count -eq 2) 'Synthetic native plan catalogue lost'
        foreach($shape in @(@{goal='editor.derive_copy';steps=4;outputs=1},@{goal='editor.derive_chain';steps=6;outputs=2})){
            $plan=@($skills.structuredContent.compositions|Where-Object id -ceq $shape.goal)
            Require ($plan.Count -eq 1 -and $plan[0].version -eq 1 -and $plan[0].submission -ceq 'studio_approval' -and
                $plan[0].adapters -ccontains 'winforms-background' -and $plan[0].steps.Count -eq $shape.steps -and
                $plan[0].outputs -eq $shape.outputs) 'Synthetic plan discoverability changed'
        }
        $identity=(Invoke-Tool get_connection_evidence @{}).structuredContent.packet
        Require ($identity.schema -ceq 'reflexcore.connection.evidence.v1' -and $identity.runtime_composition -ceq $expected -and
            $identity.connection_instance -cmatch '^(?!0{32}$)[0-9a-f]{32}$' -and $identity.mcp_source_state -ceq 'matching_loaded_source' -and
            $identity.runtime_revision -ceq 'unknown' -and $identity.runtime_revision_state -ceq 'unknown' -and !$identity.developer_tools) 'Wrong connection evidence for the actual launcher'
        Require ((Invoke-Tool get_connection_evidence @{}).structuredContent.packet.connection_instance -ceq $identity.connection_instance) 'Connection identity changed within one process'
        $projects=Invoke-Tool list_projects @{}
        Require (!$projects.isError -and $projects.structuredContent.projects.Count -eq 1 -and
            $projects.structuredContent.projects[0].project -ceq $Project -and
            $projects.structuredContent.projects[0].available) 'Discovery used the wrong runtime project mapping'
        if(!$Compatible){
            # A syntactically valid request to the synthetic installation is
            # still forbidden. There is deliberately no tray or worker process.
            $denied=Invoke-Tool submit_composition @{
                project=$Project;goal='editor.derive_copy';editor='winforms-background';destination='new.txt';suffix=' fixture';submission_id='0123456789abcdef0123456789abcdef'
            }
            Require ($denied.isError -and ($denied.content[0].text -like '*matching Studio queue and worker installation*')) 'Split runtime direct submission was not rejected by compatibility guard'
        }
        foreach($base in $launcher,$separate){
            Require (!(Test-Path -LiteralPath (Join-Path $base 'data\bridge\pending'))) 'Discovery or denied submission changed the queue'
            Require (!(Test-Path -LiteralPath (Join-Path $base 'data\private\mcp-submissions'))) 'Denied submission reserved an identity'
            Require (!(Test-Path -LiteralPath (Join-Path $base 'scope\new.txt'))) 'Synthetic output unexpectedly created'
        }
    }finally{Close-Client}
}
try{
    # Only implements the read-only CLI request issued by list_skills.
    # It never invokes a real ReflexCore binary or any input provider.
    $source=Join-Path $root 'RegistryFixture.cs'
    @'
using System;
using System.IO;
static class RegistryFixture {
    static int Main(string[] args) {
        if(args.Length!=2 || args[0]!="learning" || args[1]!="registry" || !File.Exists("fixture.owned"))return 3;
        string derive="{\"skill\":\"artifact.derive_text\",\"version\":1},{\"skill\":\"artifact.verify_derived\",\"version\":1}";
        string copy="{\"skill\":\"editor.create_document\",\"version\":1},{\"skill\":\"artifact.verify_saved_text\",\"version\":1},"+derive;
        Console.WriteLine("{\"schema\":\"reflexcore.skill_catalog.v1\",\"skills\":[],\"compositions\":["+
            "{\"id\":\"editor.derive_copy\",\"version\":1,\"submission\":\"studio_approval\",\"adapters\":[\"winforms-background\"],\"outputs\":1,\"steps\":["+copy+"]},"+
            "{\"id\":\"editor.derive_chain\",\"version\":1,\"submission\":\"studio_approval\",\"adapters\":[\"winforms-background\"],\"outputs\":2,\"steps\":["+copy+","+derive+"]}],\"bounded_replay_statistics\":[]}");
        return 0;
    }
}
'@ | Set-Content -LiteralPath $source -Encoding UTF8
    $runtime=Join-Path $env:SystemRoot 'Microsoft.NET\Framework64\v4.0.30319'
    $stub=Join-Path $root 'registry.exe'
    & "$runtime\csc.exe" /nologo /target:exe "/out:$stub" $source
    if($LASTEXITCODE){throw 'Registry fixture compilation failed'}
    foreach($base in $launcher,$separate){
        foreach($dir in 'tools','data\settings','scope','target\release'){
            [void][IO.Directory]::CreateDirectory((Join-Path $base $dir))
        }
        [IO.File]::WriteAllText((Join-Path $base 'fixture.owned'),$tag)
        foreach($f in 'ReflexCore-Mcp.ps1','ReflexCore-Mcp.cs','ReflexCore-Queue.cs','ReflexCore-McpLab.cs','ReflexCore-OracleObservationProtocol.cs'){
            [IO.File]::Copy((Join-Path $tools $f),(Join-Path $base ('tools\'+$f)))
        }
        [IO.File]::Copy($stub,(Join-Path $base 'target\release\reflexcore.exe'))
        [IO.File]::WriteAllText((Join-Path $base 'data\settings\mcp.enabled'),'on')
        $name=if($base -ceq $launcher){'same'}else{'split'}
        $mapping=@{};$mapping[$name]=Join-Path $base 'scope'
        [IO.File]::WriteAllText((Join-Path $base 'data\settings\mcp-projects.json'),($mapping|ConvertTo-Json -Compress))
    }
    Prove-Discovery '' $true 'same'
    Prove-Discovery (Join-Path $launcher '.') $true 'same'
    Prove-Discovery $separate $false 'split'
    'PASS: regular discovery and registry agreement for default, equivalent explicit, and split runtime; split submit rejected without queue or output.'
}finally{
    Close-Client
    $actual=(Resolve-Path -LiteralPath $root).ProviderPath
    if($actual -cne $root -or [IO.File]::ReadAllText($marker) -cne $tag -or
       ((Get-Item -LiteralPath $root).Attributes -band [IO.FileAttributes]::ReparsePoint) -or
       @(Get-ChildItem -LiteralPath $root -Recurse -Force -Attributes ReparsePoint).Count){throw 'Review fixture identity before cleanup'}
    Remove-Item -LiteralPath $actual -Recurse -Force
}
