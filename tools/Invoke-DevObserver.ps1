#Requires -Version 5.1
param([ValidateSet('Install','Run')][string]$Action='Run',[string[]]$ObserverArgs,[string]$Worktree,[switch]$RequireGuard,[switch]$Packaged)
$ErrorActionPreference='Stop'
if($Packaged -and ($Action -ne 'Install' -or !$Worktree)){throw 'Use Packaged only with Install and a release worktree'}
$installation=(Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$root=if($Worktree){(Resolve-Path -LiteralPath $Worktree).Path}else{$installation}
Push-Location $root
try {
    $private=& git rev-parse --absolute-git-dir
    if($LASTEXITCODE){throw 'Worktree unavailable'}
    $dir=Join-Path $private 'reflex-observer'
    $pointer=Join-Path $dir 'active-v2'
    if($Action -eq 'Install'){
        if($Packaged){
            # Only the release checkout at the packaged revision can receive this binary.
            $version=[IO.File]::ReadAllText((Join-Path $installation 'VERSION.txt')).Trim()
            $sha=[IO.File]::ReadAllText((Join-Path $installation 'SOURCE-REVISION.txt')).Trim()
            if($version -cnotmatch '^\d+\.\d+\.\d+-(alpha|beta)\.\d+-windows\.[1-9]\d*$' -or
                $sha -cnotmatch '^[0-9a-f]{40}$'){throw 'Windows package identity unavailable'}
            $at=@(& git rev-parse --show-toplevel HEAD)
            if($LASTEXITCODE -or $at.Count -ne 2 -or [IO.Path]::GetFullPath($at[0]) -ine $root -or $at[1] -cne $sha){
                throw 'Expected the release checkout root and revision'
            }
            $source=Join-Path $installation 'target/release/reflex-observer.exe'
        }else{
            Push-Location $installation
            try { & cargo build --locked --release --bin reflex-observer } finally { Pop-Location }
            if($LASTEXITCODE){throw 'Observer build failed'}
            $source=Join-Path $installation 'target/release/reflex-observer.exe'
        }
        $hash=(Get-FileHash $source).Hash
        [void][IO.Directory]::CreateDirectory($dir)
        $dest=Join-Path $dir ($hash+'.exe')
        if(!(Test-Path -LiteralPath $dest)){[IO.File]::Copy($source,$dest,$false)}
    } else {
        if(!(Test-Path -LiteralPath $pointer)){throw 'Observer not installed'}
        $hash=[IO.File]::ReadAllText($pointer)
        if($hash -cnotmatch '^[A-F0-9]{64}$'){throw 'Observer pointer invalid'}
        $dest=Join-Path $dir ($hash+'.exe')
    }
    $pin=[IO.File]::Open($dest,'Open','Read','Read')
    try {
        if((Get-FileHash $dest).Hash -cne $hash){throw 'Observer hash mismatch'}
        if($Action -eq 'Install'){
            if((& $dest protocol) -cne 'reflex.observer.2' -or $LASTEXITCODE){throw 'Incompatible observer'}
            if($Packaged -and ((& $dest guard-protocol) -cne 'reflex.guard.1' -or $LASTEXITCODE)){throw 'Incompatible packaged guard'}
            $tmp=$pointer+'.'+[guid]::NewGuid().ToString('N')
            [IO.File]::WriteAllText($tmp,$hash)
            if([IO.File]::Exists($pointer)){[IO.File]::Replace($tmp,$pointer,($pointer+'.previous'))}
            else{[IO.File]::Move($tmp,$pointer)}
        } else {
            if($RequireGuard -and ((& $dest guard-protocol 2>$null) -cne 'reflex.guard.1' -or $LASTEXITCODE)){throw 'Installed observer predates the worktree guard'}
            & $dest @ObserverArgs
            if($LASTEXITCODE){throw 'Recovery observer unavailable'}
        }
    } finally {$pin.Dispose()}
} finally {Pop-Location}
