#Requires -Version 5.1
# No process, profile, capture or input. Derive expected points independently
# from client size, the 960-wide capture limit and a known coloured rectangle.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Assembly)
$ErrorActionPreference = 'Stop'
$dll = [IO.Path]::GetFullPath($Assembly)
$null = [Reflection.Assembly]::LoadFrom($dll)
# Exercise only the size decision, without importing any input or window APIs.
$controller = [IO.File]::ReadAllText((Join-Path $PSScriptRoot '../games/strategy/lab/controller.ps1.in'))
$start = $controller.IndexOf('public static bool NeedsFit(', [StringComparison]::Ordinal)
$end = $controller.IndexOf('public static bool Fit(', [StringComparison]::Ordinal)
if ($start -lt 0 -or $end -le $start) { throw 'Missing window sizing rule' }
Add-Type -ReferencedAssemblies $dll,System.Core -TypeDefinition (
    'using System; public static class MenuSizeFixture {' + $controller.Substring($start,$end-$start) + '}')
# Legacy practice can enlarge a tiny client. Never shrink a large one.
if (![MenuSizeFixture]::NeedsFit(400,225)) { throw 'Missing tiny practice fit' }
foreach ($size in @(@(480,269),@(640,360),@(882,496),@(970,546),@(1323,744),@(1920,1080),@(5120,2880))) {
    if ([MenuSizeFixture]::NeedsFit($size[0],$size[1])) { throw 'Unnecessary resize' }
}
Add-Type -ReferencedAssemblies $dll,System.Core -TypeDefinition @'
using System;
using System.IO;
using System.Reflection;
using ReflexCore.Vision;
using ReflexCore.Studio;

public static class ViewportFixture {
    public static void CheckReload() {
        const string option = "REFLEX_GAME_X_MENU_CONTRAST";
        string before = Environment.GetEnvironmentVariable(option);
        var select = typeof(VisionFrameSession).GetMethod("ConfigureCaptureWidth",
            BindingFlags.Static | BindingFlags.NonPublic);
        try {
            foreach (string mode in new string[] { null, "1", "reload" }) {
                bool reload = mode == "reload";
                Environment.SetEnvironmentVariable(option,mode);
                foreach (int cap in new[] {320,640,960,1280}) {
                    object[] args = {cap};
                    select.Invoke(null,args);
                    if ((int)args[0] != (reload && cap == 960 ? 1280 : cap))
                        throw new Exception("Detail leaked outside the reload stream");
                }
                var image = Field(1280,719,0,0,1280,719);
                for(int row=0;row<719;row++)image[4*(1280*row+502)]=200;
                var view = StrategyViewport.Resolve(image,1280,719,null);
                var output = new byte[960*540*4];
                view.Normalize(image,output);
                // Field column 376 falls halfway between 501 and 502.
                if(output[4*(960*309+376)]!=(reload?100:200) ||
                   output[4*(960*150+376)]!=200 || image[4*(1280*412+502)]!=200)
                    throw new Exception("Reload crop or source pixels changed");
                int x,y;
                if (view.TryClientPoint(1323,744,376,309,out x,out y)!=reload ||
                    view.TryClientPoint(1323,744,369,309,out x,out y) ||
                    view.TryClientPoint(1323,745,376,309,out x,out y))
                    throw new Exception("Reconnect must only reach the measured button");
            }
        } finally { Environment.SetEnvironmentVariable(option,before); }
    }

    public static void CheckCaptions() {
        var image = Field(960,540,0,0,960,540);
        var normalized = new byte[image.Length];
        int mark = 4*(366*960+124);
        for(int y=351; y<405; y++) for(int x=35; x<205; x++) {
            int i = 4*(y*960+x);
            image[i+2]=230;
            image[i+4*231+2]=230;
        }
        image[mark]=image[mark+1]=image[mark+2]=140;
        image[mark+3]=255;
        int stock=4*(200*960+460);
        image[stock]=image[stock+1]=image[stock+2]=140;
        string option = "REFLEX_GAME_X_MENU_CONTRAST";
        string before = Environment.GetEnvironmentVariable(option);
        try {
            foreach(bool enabled in new[]{false,true}) {
                Environment.SetEnvironmentVariable(option,enabled?"1":null);
                var view = StrategyViewport.Resolve(image,960,540,null);
                for(int read=1;read<=6;++read) {
                    view.Normalize(image,normalized);
                    if(normalized[mark]!=(enabled && read>4?170:140) || normalized[mark+3]!=255 ||
                       image[mark]!=140 || normalized[stock]!=140) throw new Exception("Caption copy scope");
                }
                var muted = (byte[])image.Clone();
                for(int y=351; y<405; y++) for(int x=266; x<436; x++) {
                    int i=4*(y*960+x);
                    muted[i]=muted[i+1]=muted[i+2]=160;
                }
                int title=4*(332*960+307);
                muted[title]=muted[title+1]=muted[title+2]=140;
                view.Normalize(muted,normalized);
                if(normalized[title]!=(enabled?170:140) || normalized[mark]!=(enabled?170:140))
                    throw new Exception("Ranked title or ordinary action lost on retry");
                for(int y=351; y<405; y++) for(int x=266; x<436; x++) {
                    int i=4*(y*960+x);
                    if(normalized[i]!=160 || normalized[i+1]!=160 || normalized[i+2]!=160)
                        throw new Exception("Disabled Ranked surface altered");
                }
                view.Normalize(new byte[image.Length],normalized);
                view.Normalize(image,normalized);
                if(normalized[mark]!=140) throw new Exception("Retained old menu state");
                var army = new byte[image.Length];
                for(int y=59; y<90; y++) for(int x=865; x<896; x++) army[4*(y*960+x)+2]=230;
                for(int y=428; y<483; y++) for(int x=724; x<898; x++) army[4*(y*960+x)+1]=200;
                int label=4*(78*960+205);
                army[label]=army[label+1]=army[label+2]=140;
                int button=4*(458*960+824);
                army[button]=160; army[button+1]=250; army[button+2]=192; army[button+3]=255;
                for(int c=4;c<8;c++) army[button+c]=255;
                for(int read=0;read<4;++read) view.Normalize(army,normalized);
                if(normalized[button]!=160) throw new Exception("Attack changed before retry");
                view.Normalize(army,normalized);
                if(normalized[label]!=140) throw new Exception("Tab lettering changed with Attack");
                if(normalized[button]!=(enabled?140:160) || normalized[button+3]!=255 ||
                   normalized[button+4]!=255 || army[button]!=160) throw new Exception("Attack ink retry");
                for(int y=428; y<483; ++y) for(int x=724; x<898; ++x) {
                    int i=4*(960*y+x), delta=0;
                    for(int c=i;c<i+3;c++) delta+=Math.Abs(army[c]-normalized[c]);
                    if(delta>65) throw new Exception("Contrast alone can trip army review");
                }
                for(int read=0;read<4;++read) view.Normalize(army,normalized);
                if(normalized[label]!=(enabled?170:140) || normalized[button]!=(enabled?140:160))
                    throw new Exception("Army tab retry lost Attack");
                for(int read=0;read<6;++read) view.Normalize(image,normalized);
                if(normalized[mark]!=140) throw new Exception("Menu correction survived the army panel");
            }
        } finally { Environment.SetEnvironmentVariable(option,before); }
    }

    static VisionFrameInfo Frame(int w, int h, object identity) {
        return (VisionFrameInfo)Activator.CreateInstance(typeof(VisionFrameInfo),
            BindingFlags.NonPublic | BindingFlags.Instance, null, new object[] { w, h, 11L, 3L, 7L, identity }, null);
    }

    static byte[] Field(int w, int h, int left, int top, int width, int height, int rim=0) {
        var pixels = new byte[4*w*h];
        for (int y=top; y<top+height; ++y)
            for (int x=left; x<left+width; ++x)
                pixels[4*(y*w+x)+1] = 170;
        if (rim>0) for(int y=0;y<h;y++)for(int x=0;x<w;x++)
            if(x>=w-rim || y>=h-rim)pixels[4*(y*w+x)+2]=220;
        return pixels;
    }

    public static void Check(int cw, int ch, int left, int top, int width, int height, int rim=0) {
        int w = Math.Min(960,cw), h = ch*w/cw;
        if (width==0) width=w;
        if (height==0) height=h;
        var pixels = Field(w,h,left,top,width,height,rim);
        var view = StrategyViewport.Resolve(pixels,w,h,null);
        if (view==null || view.Left!=left || view.Top!=top || view.Width!=width || view.Height!=height ||
            StrategyViewport.Resolve(pixels,w,h,view)!=view) throw new Exception("Crop "+cw+"x"+ch);
        var image = new byte[4*960*540];
        int px,py;
        int[,] markers = {{0,0},{53,518},{905,518},{480,271},{959,539}};
        for (int i=0; i<markers.GetLength(0); ++i) {
            int x=markers[i,0], y=markers[i,1];
            double sx=left+(x+0.5)*width/960, sy=top+(y+0.5)*height/540;
            pixels[4*((int)sy*w+(int)sx)] = (byte)(100+i);
            if (!view.TryClientPoint(cw,ch,x,y,out px,out py) || px!=(int)(sx*cw/w) || py!=(int)(sy*ch/h))
                throw new Exception("Client point "+cw+"x"+ch);
        }
        view.Normalize(pixels,image);
        for (int i=0; i<markers.GetLength(0); ++i)
            if (image[4*(markers[i,1]*960+markers[i,0])] != 100+i) throw new Exception("Field point");
        if (view.TryClientPoint(cw,ch,-1,0,out px,out py) || view.TryClientPoint(cw,ch,0,540,out px,out py) ||
            view.TryClientPoint(cw,ch+25,31,20,out px,out py)) throw new Exception("Unsafe point");

        var frame=Frame(w,h,new object());
        byte[] text=null;
        var ocr=view.CropForText(frame,pixels,ref text);
        if (ocr.Width!=width || ocr.Height!=height || ocr.Sequence!=11 || ocr.Generation!=3 || ocr.Captured100ns!=7)
            throw new Exception("Text bounds or provenance");
        if (!view.Padded) {
            if (ocr!=frame || text!=null) throw new Exception("Redundant OCR copy");
            return;
        }
        if (text.Length!=4*width*height || text[0]!=100 || text[text.Length-4]!=104)
            throw new Exception("OCR edges");
        try {
            view.CropForText(Frame(w,h,new object()),pixels,ref text);
            throw new Exception("Changed capture identity");
        } catch (InvalidDataException) {}
        if (StrategyViewport.Resolve(Field(w,h,0,0,w,h),w,h,view)!=null) throw new Exception("Stale margins");
    }

    public static void Reject() {
        // Two visible rows, eleven scan lines in total or an obscured edge
        // cannot confirm a crop, even with a clear previous frame.
        foreach (var size in new[] { new[] {912,513,15}, new[] {895,504,5}, new[] {904,509,14} }) {
            int w=size[0], h=size[1];
            var clear=StrategyViewport.Resolve(Field(w,h,0,0,882,496),w,h,null);
            var image=Field(w,h,0,0,882,496,size[2]);
            var first=StrategyViewport.Resolve(image,w,h,null);
            if (clear==null || !clear.Padded || (first!=null && first.Padded) ||
                StrategyViewport.Resolve(image,w,h,clear)!=null) throw new Exception("Insufficient band evidence");
        }
        // A single trailing strip or an unrelated aspect ratio must
        // never cause an otherwise native window to be cropped.
        foreach (var size in new[] { new[] {882,540}, new[] {960,496}, new[] {870,496}, new[] {951,535} }) {
            var view=StrategyViewport.Resolve(Field(960,540,0,0,size[0],size[1]),960,540,null);
            if (view!=null && view.Padded) throw new Exception("Invented guest padding");
        }
        int[,] small = {{479,269},{480,268},{482,269},{640,269}};
        for (int i=0; i<small.GetLength(0); ++i) {
            int w=small[i,0], h=small[i,1];
            if (StrategyViewport.CanContain(w,h) ||
                StrategyViewport.Resolve(Field(w,h,0,0,w,h),w,h,null)!=null)
                throw new Exception("Unsupported small field "+w+"x"+h);
        }
        var dialog=StrategyViewport.Resolve(Field(1280,719,0,0,1280,719),1280,719,null);
        int dx,dy;
        if (dialog==null || !dialog.TryReconnectPoint(1323,744,376,309,out dx,out dy) ||
            dx!=(int)(376.5*1323/960) || dy!=(int)(309.5*744/540) ||
            dialog.TryReconnectPoint(1323,744,369,309,out dx,out dy) ||
            dialog.TryReconnectPoint(1323,744,376,318,out dx,out dy) ||
            dialog.TryReconnectPoint(1323,745,376,309,out dx,out dy) ||
            dialog.TryClientPoint(1323,744,376,309,out dx,out dy)) throw new Exception("Inactivity dialog mapping");
        if (StrategyViewport.Resolve(new byte[4*960*537],960,537,null)!=null ||
            StrategyViewport.Resolve(new byte[4*960*543],960,543,null)!=null ||
            StrategyViewport.Resolve(new byte[4*960*540-1],960,540,null)!=null ||
            StrategyViewport.Resolve(Field(900,600,0,0,900,600),900,600,null)!=null ||
            StrategyViewport.Resolve(Field(900,600,0,30,900,506),900,600,null)!=null ||
            StrategyViewport.Resolve(Field(900,600,0,0,900,506),900,600,null)!=null ||
            StrategyViewport.CanContain(479,270) || StrategyViewport.CanContain(5120,2880))
            throw new Exception("Unsupported, incomplete or uncentred capture");
    }
}
'@
foreach ($size in @(@(480,269),@(481,269),@(480,270),@(639,360),@(640,360),@(704,396),@(882,496),
                    @(960,538),@(960,539),@(960,540),
                    @(960,542),@(960,544),@(970,546),@(1765,993),@(1920,1080),@(3840,2160))) {
    [ViewportFixture]::Check($size[0],$size[1],0,0,0,0)
}
[ViewportFixture]::Check(900,600,0,47,900,506)
[ViewportFixture]::Check(900,601,0,47,900,506)
[ViewportFixture]::Check(960,601,0,30,960,540)
[ViewportFixture]::Check(1280,800,0,30,960,540)
[ViewportFixture]::Check(1024,768,0,90,960,540)
[ViewportFixture]::Check(2560,1080,120,0,720,405)
[ViewportFixture]::Check(960,540,0,0,882,496)
[ViewportFixture]::Check(920,518,0,0,882,496,14)
[ViewportFixture]::Check(894,503,0,0,882,496)
[ViewportFixture]::Check(894,503,0,0,882,496,2)
[ViewportFixture]::Check(898,505,0,0,882,496,6)
[ViewportFixture]::Check(912,513,0,0,882,496,14)
[ViewportFixture]::Check(512,288,0,0,480,270)
[ViewportFixture]::Check(1920,1080,0,0,720,405)
[ViewportFixture]::Reject()
[ViewportFixture]::CheckCaptions()
[ViewportFixture]::CheckReload()
'Shared viewport passed 30 cases including truncated heights, centred padding and top-left guest surfaces.'
