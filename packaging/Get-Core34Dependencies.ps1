#Requires -Version 5.1
# Optional local component build for the Windows 34 native ABI. This lists
# source origins only. It never writes files, reads an enrollment or grants
# access. The ordinary installer continues to build all binaries from HEAD.
[CmdletBinding()]
param([Parameter(Mandatory)][ValidatePattern('^[0-9a-f]{40}$')][string]$Revision)
$ErrorActionPreference = 'Stop'
$repository = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).ProviderPath
$core = '1d2f94875026dfdc02208f431debcbda9ba8118b'
# From dc57559c to this revision the only native input change is the
# cfg(test) survey case for a changed spell strip in lab/wing.rs.
$reviewed = 'e98303775589fab8c61d7be9b8af4da00f7e0d2d'
function Check-Ancestor([string]$Parent, [string]$Child) {
    & git -C $repository --no-replace-objects merge-base --is-ancestor $Parent $Child
    if ($LASTEXITCODE) { throw 'Full protected component history required.' }
}
Check-Ancestor $core $reviewed
Check-Ancestor $reviewed $Revision

# These are the only native changes reviewed for this combination. The
# standalone field reader uses the new planner. The core retains the older
# frame extraction and floor scan. Neither change alters the wire format.
$inputs = @('.cargo','Cargo.lock','Cargo.toml','rust-toolchain*','build.rs','src','games/strategy/*.rs',
    'games/strategy/*.rs.in','examples','docs/dev-context-dependencies.json','docs/skill-sdk.schema.json',
    'tools/ReflexCore-Fixture.ps1','tools/ReflexCore-WpfVisualFixture.ps1','tests/fixtures','ui/StudioVersion.props')
$changed = @(& git -C $repository --no-replace-objects diff --no-renames --name-only $core $reviewed -- @inputs)
if ($LASTEXITCODE -or ($changed -join ',') -cne ('games/strategy/lab/assault.rs,games/strategy/lab/field.rs,' +
    'games/strategy/lab/wing.rs,games/strategy/sensor.rs,games/strategy/silhouette.rs')) {
    throw 'Unexpected native baseline.'
}
& git -C $repository --no-replace-objects diff --quiet --no-ext-diff $reviewed $Revision -- @inputs
if ($LASTEXITCODE) { throw 'Native inputs changed. Review compatibility before selecting the stable components.' }
[ordered]@{
    schema = 'reflexcore.windows.core34.v1'
    revision = $Revision
    components = [ordered]@{
        'reflexcore.exe' = $core
        'reflex-vision-capture.exe' = $core
        'reflex-strategy-field.exe' = $Revision
        'reflex-strategy-contour.exe' = $Revision
        'reflex-observer.exe' = $Revision
    }
}
