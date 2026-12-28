#Requires -Version 5.1
# Reproduce public source for the 442 interface. No private files, credentials
# or signing capability are used. This command never starts the controller.
[CmdletBinding()]
param([string]$Destination)
$ErrorActionPreference='Stop'
$root=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../../..')).Path
$lf=[string][char]10
$utf8=[Text.UTF8Encoding]::new($false,$true)
function Read-ReviewedTemplate([string]$revision,[string]$blob) {
    $id=& git -C $root --no-replace-objects rev-parse --verify ($revision+':games/strategy/lab/controller.ps1.in')
    if($LASTEXITCODE -or $id -cne $blob){throw "Full source history required for $revision"}
    $body=& git -C $root --no-replace-objects cat-file blob $blob
    if($LASTEXITCODE -or !$body){throw 'Reviewed template unavailable'}
    ($body -join $lf)+$lf
}
function Read-Section([string]$body,[string]$begin,[string]$end) {
    $a=$body.IndexOf($begin,[StringComparison]::Ordinal)
    if($a -lt 0){throw "Missing section $begin"}
    $b=$body.IndexOf($end,$a+$begin.Length,[StringComparison]::Ordinal)
    if($b -lt 0){throw "Missing section end $end"}
    $body.Substring($a,$b-$a)
}
function Replace-Once([string]$body,[string]$from,[string]$to) {
    $a=$body.IndexOf($from,[StringComparison]::Ordinal)
    if($a -lt 0 -or $a -ne $body.LastIndexOf($from,[StringComparison]::Ordinal)){throw 'Non-unique source block'}
    $body.Remove($a,$from.Length).Insert($a,$to)
}
# 443 consolidates the C# compilation units without changing the 442 wire
# contract. Import only menu readers and window handling. Do not copy
# training, transport extensions or the newer survey protocol to the old host.
$base=Read-ReviewedTemplate '1c522cfa469cebebbc235557e275193f3c8d10a9' '32115c843bc609fe0a08d5d66691fa640185741e'
$menu=Read-ReviewedTemplate '37827466c35c3c9505b6b400482ca2f963d6fa8f' '1efd8ce43b3ac70ab31590fdad0fb019805a23ef'
$result=$base
foreach($bounds in @(
    @(' bool CheckSource(', ' void CopyFrame('),
    @(' public static byte[] Gray(', ($lf+"'@")),
    @('function Read-LocalRegion(', 'function Measure-Shape('),
    @('function Reset-ResultCapture(', 'function Resolve-HomeBar('),
    @('function Read-OrdinaryBattle(', 'function Wait-ArmyFrame('),
    @('function Enter-PrivateArmy ', 'function Open-Survey '),
    @('if($action -ceq ''Check'' -and !$inputGranted -and (Read-ArmyPanel', 'if($action -cin @(''Random'',''Here'',''Goblins'')){'),
    @('function Fit-Window', ($lf+'Fit-Window'+$lf))
)){
    if($bounds.Count -ne 2){throw 'Expected one source range'}
    $from=Read-Section $base $bounds[0] $bounds[1]
    $result=Replace-Once $result $from (Read-Section $menu $bounds[0] $bounds[1])
}
$end='  public static bool RestoreFit('
$result=Replace-Once $result (Read-Section $base '  // Keep the user' $end) (Read-Section $menu '  // Only legacy practice' $end)
$end=' static int SmallAmount('
$result=Replace-Once $result (Read-Section $base ' public static int ArmyStock(' $end) (Read-Section $menu ' public static bool Compact(' $end)
# Preserve the original check/search phase on 442. Only newer hosts understand
# the five more specific failure numbers within a two-frame stock reading.
$end='   Confirm-VillageInput ([ReflexCore.SharedControl.Solo]::Ordinary('
$review=Read-Section $menu 'function Confirm-ArmyReview(' $end
$review=$review -creplace '(?m)^ +\$phase\.state=4[4-8]\n|\$phase\.state=4[4-8];', ''
$result=Replace-Once $result (Read-Section $base 'function Open-NewField {' $end) $review

# Keep the application's OCR capture and its identity. Project word boxes in
# the same coordinates as the newly measured field, ignoring trailing bands.
$result=$result.Replace('ReflexCore.Studio.StrategyViewport','GamePanel442')
$result=Replace-Once $result 'View.Padded?textPixels:pixels' 'View.TextPadded?textPixels:pixels'
$old=Read-Section $base ' static object[] Bounds(' ' bool CheckSource('
$updated=$old.Replace(' static object[] Bounds(object word,VisionFrameInfo f)', ' object[] Bounds(object word)').Replace('f.Width','View.Width').Replace('f.Height','View.Height')
$result=Replace-Once $result $old $updated
$result=Replace-Once $result 'box=Bounds(word,textFrame)' 'box=Bounds(word)'
$word='        bool stable=(bool)type.GetMethod("Unchanged",flags)'
$guard='        if(Convert.ToInt32(Get(word,"right"))>View.Width || Convert.ToInt32(Get(word,"bottom"))>View.Height)continue;'
$result=Replace-Once $result $word ($guard+$lf+$word)
$geometry=$utf8.GetString([IO.File]::ReadAllBytes((Join-Path $root 'ui/StrategyGeometry.cs'))).Replace([string][char]13,'')
$adapter=$utf8.GetString([IO.File]::ReadAllBytes((Join-Path $PSScriptRoot 'compat/GamePanel442.cs'))).Replace([string][char]13,'')
$anchor='public class ReadOnlyCapture {'
$result=Replace-Once $result $anchor ($geometry+$lf+$adapter+$lf+$anchor)
$tokens=$null
$errors=$null
# Unquoted package and numeric arguments are not valid PowerShell tokens.
# Only the parser sees inert values. The exported source stays unbound.
$parseOnly=$result.Replace('@@peerPort@@','0').Replace('@@package@@','unbound')
$null=[Management.Automation.Language.Parser]::ParseInput($parseOnly,[ref]$tokens,[ref]$errors)
if($errors.Count){throw "Controller source parse failure on line $($errors[0].Extent.StartLineNumber)"}
function Get-Markers([string]$text) {
    ([regex]::Matches($text,'@@[A-Za-z0-9_]+@@')|ForEach-Object {$_.Value}|Sort-Object) -join ','
}
if((Get-Markers $result) -cne (Get-Markers $base) -or $result.Contains('# GX1 Training/') -or
   $result.Contains('Fit-Window -Retry') -or $result -cmatch '\$phase\.state=4[4-8]\b' -or
   !$result.Contains('int[] Colors(byte[] bgra,int x,int y,int width,int height,bool caption)') -or
   !$result.Contains('if($action -cnotin @(''Random'',''Here'',''Goblins'',''Reload'')')){
    throw 'Controller source contract changed'
}
$bytes=$utf8.GetBytes($result)
if($bytes.Length -ge 327680 -or $result -cmatch '[^\x00-\x7F]'){throw 'Controller source size or encoding is invalid'}
$sha=[Security.Cryptography.SHA256]::Create()
try{$digest=[BitConverter]::ToString($sha.ComputeHash($bytes)).Replace('-','')}finally{$sha.Dispose()}
if($Destination){
    $directory=Get-Item -LiteralPath $Destination
    if($directory -isnot [IO.DirectoryInfo] -or ($directory.Attributes -band [IO.FileAttributes]::ReparsePoint)){throw 'Expected an existing output directory'}
    $out=Join-Path $directory.FullName 'controller.ps1.in'
    $file=[IO.File]::Open($out,'CreateNew','Write','None')
    try{$file.Write($bytes,0,$bytes.Length)}finally{$file.Dispose()}
    if((Get-FileHash -LiteralPath $out).Hash -cne $digest){throw 'Source readback mismatch'}
}
[pscustomobject]@{studio='1d2f94875026dfdc02208f431debcbda9ba8118b';source=$digest;bytes=$bytes.Length;enrolled=$false}
