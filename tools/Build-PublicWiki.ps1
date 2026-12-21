#Requires -Version 5.1
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateSet('DryRun','Preview','Sync')][string]$Action,
    [Parameter(Mandatory)][ValidatePattern('^[0-9a-f]{40}$')][string]$Revision,
    [string]$OutputDirectory,
    [string]$WikiCheckout,
    [string]$DraftFeatures,
    [switch]$AdoptInitialHome
)

$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$repo='https://github.com/triple6xseven/ReflexCore'
$featurePath='docs/FEATURES.md'
$utf8=New-Object System.Text.UTF8Encoding($false,$true)
$previousEncoding=[Console]::OutputEncoding
try {
    [Console]::OutputEncoding=$utf8
    $commit=& git -C $root rev-parse --verify "${Revision}^{commit}"
    if($LASTEXITCODE -or $commit -cne $Revision){throw 'Select an exact source commit.'}
    if($DraftFeatures -and ($Action -eq 'Sync' -or $WikiCheckout)){
        throw 'A local draft may be used for preview only.'
    }
    if($AdoptInitialHome -and !$WikiCheckout){throw 'Initial Home adoption requires a Wiki checkout.'}
    if(($Action -eq 'Preview') -ne [bool]$OutputDirectory -or
       ($Action -eq 'Preview' -and $WikiCheckout) -or ($Action -eq 'Sync' -and !$WikiCheckout)){
        throw 'Preview needs OutputDirectory. Sync needs WikiCheckout.'
    }
    if($WikiCheckout){
        & git -C $root merge-base --is-ancestor $Revision refs/remotes/origin/main 2>$null
        if($LASTEXITCODE){throw 'Wiki synchronization requires a revision reachable from the fetched public main.'}
    }

    function Read-Source([string]$Path) {
        $lines=@(& git -C $root show "${Revision}:$Path" 2>$null)
        if($LASTEXITCODE){throw "Missing source at $Revision - $Path"}
        $lines -join "`n"
    }

    function Source-Url([string]$Reference) {
        if($Reference -cnotmatch '^(?:[A-Za-z0-9_.-]+/)*[A-Za-z0-9_.-]+(?:#[a-z0-9-]+)?$' -or
           $Reference -match '(^|/)\.\.?(/|#|$)'){
            throw "Invalid source reference: $Reference"
        }
        $parts=$Reference.Split('#')
        $path=$parts[0]
        if($DraftFeatures -and $path -ceq $featurePath){return $null}
        $kind=& git -C $root cat-file -t "${Revision}:$path" 2>$null
        if($LASTEXITCODE -or $kind -cne 'blob'){throw "Missing source at $Revision - $path"}
        if($parts.Count -eq 2){
            $headings=[regex]::Matches((Read-Source $path),'(?m)^#{1,6}\s+([^\r\n]+)')
            $anchors=@(foreach($heading in $headings){
                ($heading.Groups[1].Value.Trim().ToLowerInvariant() -replace '[^a-z0-9 -]','') -replace ' ','-'
            })
            if($anchors -cnotcontains $parts[1]){throw "Unknown revision-bound anchor: $Reference"}
        }
        "$repo/blob/$Revision/$Reference"
    }

    function Digest([string]$Body) {
        $algorithm=[Security.Cryptography.SHA256]::Create()
        try {
            [BitConverter]::ToString($algorithm.ComputeHash($utf8.GetBytes($Body))).Replace('-','').ToLowerInvariant()
        } finally {$algorithm.Dispose()}
    }

    function Managed-Page([string]$Body) {
        '<!-- reflexcore-public-wiki-v1:'+(Digest $Body)+" -->`n"+$Body
    }

    function Test-Managed([string]$Value) {
        $match=[regex]::Match($Value,'\A<!-- reflexcore-public-wiki-v1:([a-f0-9]{64}) -->\n([\s\S]*)\z')
        $match.Success -and (Digest $match.Groups[2].Value) -ceq $match.Groups[1].Value
    }

    $metaText=if($DraftFeatures){[IO.File]::ReadAllText((Join-Path $root 'docs/wiki-pages.json'),$utf8)}
              else{Read-Source 'docs/wiki-pages.json'}
    $meta=$metaText|ConvertFrom-Json
    if($meta.schema -ne 1 -or !$meta.groups){throw 'Unsupported Wiki page metadata.'}

    $features=if($DraftFeatures){[IO.File]::ReadAllText((Resolve-Path -LiteralPath $DraftFeatures).Path,$utf8)}
              else{Read-Source $featurePath}
    $rows=[regex]::Matches($features,'(?m)^\| `([a-z][a-z0-9-]*\.[a-z][a-z0-9-]*)` ([A-Za-z0-9 ,/.-]+) \|[^|\r\n]*\|([^|\r\n]*)\|')
    if(!$rows.Count){throw 'No capability rows in the canonical catalogue.'}
    if($rows.Count -ne [regex]::Matches($features,'(?m)^\|[ \t]*`').Count){
        throw 'A capability row could not be rendered.'
    }
    $allowedLabels='^(Main|Beta [1-9][0-9]*|Preview [0-9]+|Bridge [0-9]+\.[0-9]+\.[0-9]+|fixture|live-qualified|experimental|branch-only|planned)$'
    $featureRows=@('| Capability | Catalogue status |','|---|---|')
    $seen=@{}
    foreach($row in $rows){
        $id=$row.Groups[1].Value
        if($seen.ContainsKey($id)){throw "Duplicate capability ID: $id"}
        $seen[$id]=$true
        $labels=@([regex]::Matches($row.Groups[3].Value,'\*\*([^*]+)\*\*')|
            ForEach-Object {$_.Groups[1].Value}|Where-Object {$_ -cmatch $allowedLabels})
        if(!$labels.Count){throw "Missing or unknown capability status: $id"}
        $featureRows+=('| `{0}` {1} | {2} |' -f $id,$row.Groups[2].Value,($labels -join ', '))
    }

    $sidebar=@('# ReflexCore Wiki')
    $pages=[ordered]@{}
    $origin="Technical source snapshot: [$Revision]($repo/tree/$Revision)."
    if($DraftFeatures){$origin+=' Local catalogue draft included. Preview only.'}
    foreach($group in $meta.groups){
        if($group.title -cnotmatch '^[A-Za-z0-9 ]+$'){throw 'Invalid navigation group title.'}
        $sidebar+=@('',"## $($group.title)",'')
        foreach($page in $group.pages){
            if($page.slug -cnotmatch '^[A-Z][A-Za-z0-9-]{0,48}$' -or $pages.Contains($page.slug+'.md') -or
               $page.title -cnotmatch '^[A-Za-z0-9 .&-]+$' -or !$page.summary -or !$page.sources){
                throw 'Invalid or duplicate Wiki page declaration.'
            }
            $sidebar+=("- [$($page.title)]($repo/wiki/$($page.slug))")
            $body=@("# $($page.title)",'',$page.summary,'',$origin)
            if($page.slug -eq 'Home'){
                $body+=@('',"[Getting Started]($repo/wiki/Getting-Started) | [Implemented Features]($repo/wiki/Implemented-Features) | [Architecture]($repo/wiki/Architecture)")
            }
            if($page.slug -eq 'Architecture'){
                $body+=@('','```mermaid','flowchart LR','  Studio --> Queue','  MCP --> Queue',
                    '  Queue --> Approval','  Approval --> NativeRuntime','  NativeRuntime --> IndependentReadback',
                    '  Codex --> Bridge','  Bridge --> Checkpoints','```')
            }
            if($page.slug -eq 'Implemented-Features'){$body+=@('')+$featureRows}
            if($page.slug -eq 'Studio-and-Customization'){
                $image=Source-Url 'docs/screenshots/studio-current-overview.png'
                $image=$image -replace '/blob/','/raw/'
                $body+=@('',"![Reference Studio overview]($image)",'Reference screenshot. See the gallery for capture provenance.')
            }
            $body+=@('','## Canonical sources','')
            foreach($reference in $page.sources){
                $url=Source-Url $reference
                if($url){$body+=("- [$reference]($url)")}
                else{$body+='- Capability catalogue draft used for this local preview.'}
            }
            $body+=@('',"[Wiki home]($repo/wiki/Home)",'')
            $pages.Add($page.slug+'.md',(Managed-Page ($body -join "`n")))
        }
    }
    foreach($slug in 'Home','Getting-Started','Implemented-Features','Architecture'){
        if(!$pages.Contains($slug+'.md')){throw "Required Wiki page missing: $slug"}
    }
    $pages.Add('_Sidebar.md',(Managed-Page (($sidebar+@('','',$origin,'')) -join "`n")))

    $destination=$null
    if($WikiCheckout){
        $folder=Get-Item -LiteralPath $WikiCheckout
        if(!$folder.PSIsContainer -or ($folder.Attributes -band [IO.FileAttributes]::ReparsePoint)){
            throw 'Select an existing, separate Wiki checkout.'
        }
        $destination=$folder.FullName
        $top=& git -C $destination rev-parse --show-toplevel
        if($LASTEXITCODE -or [IO.Path]::GetFullPath($top) -ne $destination -or $destination -eq $root){
            throw 'Select a separate Wiki repository root.'
        }
        $remote=@(& git -C $destination remote get-url origin)
        if($LASTEXITCODE -or $remote.Count -ne 1 -or $remote[0] -cne "$repo.wiki.git"){
            throw 'Wiki origin does not match the public Wiki repository.'
        }
        $dirty=@(& git -C $destination status --short --untracked-files=all)
        if($LASTEXITCODE -or $dirty.Count){throw 'The Wiki checkout must be clean before synchronization.'}
    }
    if($OutputDirectory){
        $destination=[IO.Path]::GetFullPath($OutputDirectory)
        if(Test-Path -LiteralPath $destination){throw 'Choose a new preview output directory.'}
    }

    $previous=@{}
    $plan=foreach($name in $pages.Keys){
        $state='create'
        if($destination){
            $target=Join-Path $destination $name
            if(Test-Path -LiteralPath $target){
                $file=Get-Item -LiteralPath $target
                if($file.PSIsContainer -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)){
                    throw "Protected Wiki path: $name"
                }
                $old=[IO.File]::ReadAllText($file.FullName,$utf8) -replace '\r\n',"`n"
                if($old -ceq $pages[$name]){$state='unchanged'}
                elseif((Test-Managed $old) -or ($AdoptInitialHome -and $name -ceq 'Home.md' -and
                    $old.TrimEnd([char]10) -ceq 'Welcome to the ReflexCore wiki!')){
                    $state='update';$previous[$name]=$old
                }
                else{throw "Existing Wiki content requires manual reconciliation: $name"}
            }
        }
        [pscustomobject]@{file=$name;state=$state;sha256=(Digest $pages[$name])}
    }
    if($Action -eq 'Preview'){[void][IO.Directory]::CreateDirectory($destination)}
    if($Action -ne 'DryRun'){
        foreach($entry in $plan){
            if($entry.state -eq 'unchanged'){continue}
            $target=Join-Path $destination $entry.file
            $temp=Join-Path $destination ('wiki-'+[Guid]::NewGuid().ToString('N')+'.tmp')
            try{
                [IO.File]::WriteAllText($temp,$pages[$entry.file],$utf8)
                if($entry.state -eq 'create'){[IO.File]::Move($temp,$target)}
                else{
                    $current=Get-Item -LiteralPath $target
                    if($current.Attributes -band [IO.FileAttributes]::ReparsePoint -or
                       ([IO.File]::ReadAllText($target,$utf8) -replace '\r\n',"`n") -cne $previous[$entry.file]){
                        throw "Wiki page changed after validation: $($entry.file)"
                    }
                    [IO.File]::Replace($temp,$target,[NullString]::Value)
                }
            }finally{
                if([IO.File]::Exists($temp)){[IO.File]::Delete($temp)}
            }
        }
    }
    [pscustomobject]@{schema=1;revision=$Revision;action=$Action;draft=[bool]$DraftFeatures;files=@($plan)}|
        ConvertTo-Json -Depth 4
} finally {
    [Console]::OutputEncoding=$previousEncoding
}
