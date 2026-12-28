#Requires -Version 5.1
# Run in a full Git checkout with the released Studio 442 library. Compile
# only the public pixel readers. No worker, user profile or input provider.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Assembly,[Parameter(Mandatory)][string]$Scratch)
$ErrorActionPreference='Stop'
$dll=(Resolve-Path -LiteralPath $Assembly).ProviderPath
$lab=Join-Path $PSScriptRoot '../games/strategy/lab'
$receipt=& (Join-Path $lab 'Export-GameX442Source.ps1') -Destination $Scratch
$path=Join-Path $Scratch 'controller.ps1.in'
if($receipt.enrolled -or (Get-FileHash -LiteralPath $path).Hash -cne $receipt.source){throw 'Source mismatch'}
$text=[IO.File]::ReadAllText($path)
function Slice([string]$from,[string]$until) {
    $a=$text.IndexOf($from,[StringComparison]::Ordinal)
    if($a -lt 0){throw "Missing $from"}
    $b=$text.IndexOf($until,$a,[StringComparison]::Ordinal)
    if($b -lt 0){throw "Missing $until"}
    $text.Substring($a,$b-$a)
}
$pixel=Slice 'public sealed class PracticeHud' 'public class ReadOnlyCapture'
$region=Slice 'public static class RegionReader' ("'"+'@')
$null=[Reflection.Assembly]::LoadFrom($dll)
Add-Type -ReferencedAssemblies $dll,System.Core,System.Drawing -TypeDefinition (
    'using System; using System.Diagnostics; using System.Drawing; using System.Drawing.Imaging;
     using System.IO; using System.Runtime.InteropServices; ' + $pixel + $region + @'
public static class Menu442Fixture {
    public static void Check(int w,int h,int rim=0) {
        var image=new byte[w*h*4];
        if(RegionReader.Painted(image,w,h))throw new Exception("Startup frame");
        for(int y=0;y<496;y++)for(int x=0;x<882;x++)image[4*(y*w+x)+1]=200;
        if(rim>0)for(int y=0;y<h;y++)for(int x=0;x<w;x++)
            if(x>=w-rim || y>=h-rim)image[4*(y*w+x)+2]=220;
        var view=GamePanel442.Resolve(image,w,h,null);
        if(view==null || view.Width!=882 || view.Height!=496 || !view.Padded ||
            GamePanel442.Resolve(image,w,h,view)!=view)throw new Exception("Guest viewport");
        var field=new byte[960*540*4];
        view.Normalize(image,field);
        if(RegionReader.Colors(field,724,428,174,55,true)[4]!=174*55)throw new Exception("Menu bounds");
        if(RegionReader.Gray(field,10,151,215,44,4,RegionReader.SmallInk,480,270).Length!=215*44*16)
            throw new Exception("Small caption grid");
        int x1,y1;
        if(!view.TryClientPoint(w,h,824,457,out x1,out y1) ||
            x1!=(int)(824.5*882/960) || y1!=(int)(457.5*496/540) ||
            view.TryClientPoint(w,h+10,824,457,out x1,out y1))throw new Exception("Projection");
        Array.Clear(image,0,image.Length);
        if(GamePanel442.Resolve(image,w,h,view)!=null)throw new Exception("Stale guest crop");
    }
}
'@
)
[Menu442Fixture]::Check(960,540)
[Menu442Fixture]::Check(920,518)
[Menu442Fixture]::Check(912,513,14)
$receipt
