using System;
using Study;

public static class CodexUsagePairFixture
{
    const int Width = 580, Height = 398, TileWidth = 500, TileHeight = 268;
    const int Half = TileWidth * TileHeight * 4;
    static readonly (int Left, int Bottom, int Width, int Height, int Target)[] Areas = {
        (33,43,170,42,4), (96,209,482,107,60), (96,390,265,80,182)
    };
    static int checks;
    static void Check(bool value)
    {
        checks++;
        if (!value) throw new Exception("Codex usage pair check " + checks + " failed");
    }

    // Frozen scalar reference: independent indexing/mode decisions.
    static byte[] Reference(byte[] corner, bool highContrast, bool footerOnly)
    {
        bool dark = corner[4*((Height-4)*Width+35)+1] < 128;
        var pair = new byte[Half*2];
        foreach(var r in Areas)
        {
            bool footer = r.Target==4;
            if ((footerOnly&&!footer)||(highContrast&&r.Target==182)) continue;
            for(int j=0;j<r.Height;j++)
            for(int i=0;i<r.Width;i++)
            {
                int s=((Height-r.Bottom+j)*Width+r.Left+i)*4;
                int t=((r.Target+j)*TileWidth+10+i)*4;
                int x=(29*corner[s]+150*corner[s+1]+77*corner[s+2]+128)>>8;
                if(!dark)x=255-x;
                int C(int v,int floor)=>Math.Max(0,Math.Min(255,(v-floor)*2));
                int upper=!highContrast?x:footer?0:C(x,60);
                pair[t]=pair[t+1]=pair[t+2]=(byte)upper;
                pair[t+3]=255;
                if(!highContrast&&!footer)continue;
                t+=Half;
                int lower=!highContrast?C(x,18):footer?0:C(x,64);
                pair[t]=pair[t+1]=pair[t+2]=(byte)lower;
                pair[t+3]=255;
            }
        }
        return pair;
    }

    static byte[] Frame(int type, bool dark)
    {
        var b=new byte[Width*Height*4];uint seed=0x9e3779b9u+(uint)type;
        for(int i=0;i<b.Length;i++)
        {
            seed^=seed<<13;seed^=seed>>17;seed^=seed<<5;
            b[i]=type switch {
                0=>(byte)0,1=>(byte)255,2=>(byte)(i%256),
                3=>(byte)(i%4==0?255:0),4=>(byte)(i%4==1?255:0),
                5=>(byte)(i%4==2?255:0),6=>(byte)(i%4==3?255:0),
                _=>(byte)seed
            };
        }
        b[4*((Height-4)*Width+35)+1]=dark?(byte)127:(byte)128;
        return b;
    }

    static void SetRgb(byte[] b,int x,int y,byte v)
    {
        int i=(y*Width+x)*4;b[i]=b[i+1]=b[i+2]=v;
    }

    public static void Main()
    {
        foreach(bool dark in new[]{false,true})
        for(int type=0;type<16;type++)
        foreach(bool contrast in new[]{false,true})
        foreach(bool footer in new[]{false,true})
        {
            var input=Frame(type,dark);
            var prior=(byte[])input.Clone();
            var want=Reference(input,contrast,footer);
            var got=CodexUsagePairCore.Pair(input,contrast,footer);
            Check(got.Length==1072000);
            Check(got.AsSpan().SequenceEqual(want));
            Check(input.AsSpan().SequenceEqual(prior));
            // Fresh buffers never alias previously returned pixels.
            got[0]=255;
            Check(CodexUsagePairCore.Pair(input,contrast,footer)[0]==want[0]);
        }
        // Contrast-only footer contains black RGB and opacity only, even
        // when all approved source pixels change or the dark marker flips.
        Check(CodexUsagePairCore.Pair(Frame(0,false),true,true).AsSpan()
            .SequenceEqual(CodexUsagePairCore.Pair(Frame(7,true),true,true)));
        var blackFooter=CodexUsagePairCore.Pair(Frame(7,true),true,true);
        int alpha=0;
        for (int i=0;i<blackFooter.Length;i++)
            if (blackFooter[i]!=0) {Check(i%4==3 && blackFooter[i]==255);alpha++;}
        Check(alpha==2*170*42);

        var first=Frame(0,true);
        var last=(byte[])first.Clone();
        SetRgb(last,0,0,255); // outside approved strips and the dark marker
        Check(CodexUsagePairCore.SameRegions(first,last));
        foreach(bool contrast in new[]{false,true})
        foreach(bool footer in new[]{false,true})
            Check(CodexUsagePairCore.Pair(first,contrast,footer).AsSpan().SequenceEqual(
                CodexUsagePairCore.Pair(last,contrast,footer)));
        // A threshold change in the footer remains relevant to SameRegions,
        // even when a particular Pair mode deliberately blacks the footer.
        SetRgb(first,33,355,100);
        SetRgb(last,33,355,112);
        Check(CodexUsagePairCore.SameRegions(first,last));
        SetRgb(last,33,355,113);
        Check(!CodexUsagePairCore.SameRegions(first,last));
        foreach(int length in new[]{0,Width*Height*4-1,Width*Height*4+1})
        foreach(bool contrast in new[]{false,true})
        foreach(bool footer in new[]{false,true})
        {
            try {CodexUsagePairCore.Pair(new byte[length],contrast,footer);throw new Exception("expected invalid length");}
            catch(ArgumentException) {Check(true);}
        }
        try {CodexUsagePairCore.Pair(null,false,false);throw new Exception("expected null refusal");}
        catch(NullReferenceException) {Check(true);}
        Console.WriteLine("PASS Codex usage pair: "+checks+" checks; synthetic pixels only");
    }
}
