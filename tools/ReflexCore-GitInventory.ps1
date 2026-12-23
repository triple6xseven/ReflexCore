#Requires -Version 5.1
function Get-ReflexTrackedPaths([string]$Root) {
    $previousEncoding=[Console]::OutputEncoding
    try {
        # Git uses slash-separated UTF-8 paths, NUL-delimited without quoting.
        [Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
        $inventory=(& git -C $Root ls-files -z) -join "`n"
        if($LASTEXITCODE){throw 'Tracked file inventory unavailable'}
        $inventory.Split([char]0,[StringSplitOptions]::RemoveEmptyEntries)
    } finally {[Console]::OutputEncoding=$previousEncoding}
}
