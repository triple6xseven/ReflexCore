# Extract the exact platform-free production helper; do not instantiate hooks, windows or timers.
$ErrorActionPreference='Stop'
$root=Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$source=[IO.File]::ReadAllText((Join-Path $root 'tools/ReflexCore-CompanionHost.cs'))
$start=$source.IndexOf('    internal static class CompanionGeometry',[StringComparison]::Ordinal)
if($start -lt 0){throw 'Companion geometry source boundary missing'}
$end=$source.IndexOf('    // Same visible / non-cloaked filter as the existing Rust observer.',$start,[StringComparison]::Ordinal)
if($end -le $start){throw 'Companion geometry source boundary missing'}
$helper='using System; using System.Collections.Generic; namespace ReflexCore.Bridge {'+$source.Substring($start,$end-$start)+'}'
$fixture=[IO.File]::ReadAllText((Join-Path $PSScriptRoot 'Fixture.cs'))
$work=Join-Path ([IO.Path]::GetTempPath()) ('reflex-companion-geometry-'+[Guid]::NewGuid().ToString('N'))
try {
    [void][IO.Directory]::CreateDirectory($work)
    [IO.File]::WriteAllText((Join-Path $work 'Helper.cs'),$helper)
    [IO.File]::WriteAllText((Join-Path $work 'Fixture.cs'),$fixture)
    Add-Type -Path @((Join-Path $work 'Helper.cs'),(Join-Path $work 'Fixture.cs')) -ReferencedAssemblies System.Drawing.dll,System.Core.dll,System.Web.Extensions.dll
    [CompanionGeometryFixture]::Run()
    $before=[Threading.Thread]::CurrentThread.CurrentCulture
    try {
        # A compiler reference alone does not load the serializer in a fresh PowerShell process.
        Add-Type -AssemblyName System.Web.Extensions
        $serializer=New-Object System.Web.Script.Serialization.JavaScriptSerializer
        $custom=([Globalization.CultureInfo]::GetCultureInfo('fr-FR')).Clone()
        $custom.NumberFormat.NegativeSign='minus'
        foreach($culture in @([Globalization.CultureInfo]::GetCultureInfo('en-US'),[Globalization.CultureInfo]::GetCultureInfo('fr-FR'),$custom)) {
            [Threading.Thread]::CurrentThread.CurrentCulture=$culture
            $actual=$serializer.Serialize([CompanionGeometryFixture]::WireForCultureTest())
            if($actual -cne '{"edges":[[-900,50,94,100,7,-910,40,1]]}'){throw 'Companion geometry wire changed'}
        }
    } finally { [Threading.Thread]::CurrentThread.CurrentCulture=$before }
} finally { if([IO.Directory]::Exists($work)){[IO.Directory]::Delete($work,$true)} }
