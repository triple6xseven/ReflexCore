using System;
using System.Collections.Generic;
using System.Drawing;
using System.IO;
using ReflexCore.Bridge;

public static class CompanionGeometryFixture
{
    static void Check(bool ok,string reason) { if(!ok) throw new InvalidOperationException(reason); }
    static List<int[]> Reference(int left,int right,int y,List<Rectangle> covers)
    {
        var segments=new List<int[]>{new[]{left,right}};
        foreach(var other in covers)
        {
            if(other.Top>y+10||other.Bottom<=y-65)continue;
            for(int i=segments.Count-1;i>=0;i--)
            {
                var range=segments[i];
                if(other.Right<=range[0]||other.Left>=range[1])continue;
                segments.RemoveAt(i);
                if(other.Left-range[0]>=94)segments.Add(new[]{range[0],other.Left});
                if(range[1]-other.Right>=94)segments.Add(new[]{other.Right,range[1]});
            }
        }
        return segments;
    }
    static void VerifySegments()
    {
        foreach(int width in new[]{93,94,95})
            foreach(int top in new[]{-65,-64,10,11}) {
                var boundary=new List<Rectangle>{new Rectangle(width,top,70,100)};
                var expected=Reference(0,500,0,boundary);var actual=CompanionGeometry.Exposed(0,500,0,boundary);
                Check(expected.Count==actual.Count,"clearance count");
                for(int i=0;i<actual.Count;i++)Check(expected[i][0]==actual[i].Left&&expected[i][1]==actual[i].Right,"clearance boundary");
            }
        foreach(int bottom in new[]{-65,-64}) {
            var boundary=new List<Rectangle>{new Rectangle(94,bottom-100,70,100)};
            var expected=Reference(0,500,0,boundary);var actual=CompanionGeometry.Exposed(0,500,0,boundary);
            Check(expected.Count==actual.Count,"bottom clearance count");
            for(int i=0;i<actual.Count;i++)Check(expected[i][0]==actual[i].Left&&expected[i][1]==actual[i].Right,"bottom clearance boundary");
        }
        var random=new Random(8675309);
        for(int variant=0;variant<5000;variant++)
        {
            int left=random.Next(-2000,2000),right=left+random.Next(94,5000),y=random.Next(-500,500);
            var covers=new List<Rectangle>();
            for(int i=0,n=random.Next(0,100);i<n;i++)
                covers.Add(new Rectangle(random.Next(-2000,4000),random.Next(-700,700),random.Next(1,500),random.Next(1,500)));
            var expected=Reference(left,right,y,covers);
            var actual=CompanionGeometry.Exposed(left,right,y,covers);
            Check(expected.Count==actual.Count,"segment count");
            for(int i=0;i<actual.Count;i++)Check(expected[i][0]==actual[i].Left&&expected[i][1]==actual[i].Right,"segment order/coordinates");
        }
    }
    static CompanionGeometry.Edge Edge(int[] values)
    { return new CompanionGeometry.Edge(values[0],values[1],values[2],values[3],values[4],values[5],values[6],values[7]); }
    static List<int[]> Wire(object value)
    { return (List<int[]>)value.GetType().GetProperty("edges").GetValue(value,null); }
    static void VerifyPublication()
    {
        CompanionGeometry.Edge[] previous=null; int publications=0;
        var empty=new List<CompanionGeometry.Edge>();
        Action<object> onEmpty=value=>{Check(Wire(value).Count==0,"empty wire");++publications;};
        Check(CompanionGeometry.PublishIfChanged(ref previous,empty,onEmpty)&&publications==1,"first empty");
        Check(!CompanionGeometry.PublishIfChanged(ref previous,empty,onEmpty)&&publications==1,"repeat empty");
        int[] values={-900,50,94,100,7,-910,40,1};
        var edges=new List<CompanionGeometry.Edge>{Edge(values)};
        Action<object> receive=value=>{var wire=Wire(value);Check(wire.Count==1&&wire[0].Length==8,"wire shape");for(int i=0;i<8;i++)Check(wire[0][i]==values[i],"wire field/order");++publications;wire[0][0]=42;};
        Check(CompanionGeometry.PublishIfChanged(ref previous,edges,receive),"nonempty");
        Check(!CompanionGeometry.PublishIfChanged(ref previous,edges,receive),"publisher alias cannot change snapshot");
        edges.Clear(); edges.Add(Edge(values));
        Check(!CompanionGeometry.PublishIfChanged(ref previous,edges,receive),"input list alias cannot change snapshot");
        for(int i=0;i<8;i++)
        {
            var changed=(int[])values.Clone();changed[i]++;
            var next=new List<CompanionGeometry.Edge>{Edge(changed)};
            bool failed=false;
            try{CompanionGeometry.PublishIfChanged(ref previous,next,value=>{throw new IOException("synthetic publish failure");});}
            catch(IOException){failed=true;}
            Check(failed,"failure propagated");
            failed=false;
            try{CompanionGeometry.PublishIfChanged(ref previous,next,value=>{throw new UnauthorizedAccessException("synthetic publish failure");});}
            catch(UnauthorizedAccessException){failed=true;}
            Check(failed,"access failure propagated");
            Check(!CompanionGeometry.PublishIfChanged(ref previous,edges,receive),"failure preserves prior snapshot");
            Check(CompanionGeometry.PublishIfChanged(ref previous,next,value=>{}),"retry changed field");
            Check(!CompanionGeometry.PublishIfChanged(ref previous,next,value=>{}),"same changed field suppressed");
            Check(CompanionGeometry.PublishIfChanged(ref previous,edges,receive),"reset snapshot");
        }
        var reversed=new List<CompanionGeometry.Edge>{Edge(new[]{1,2,3,4,5,6,7,0}),Edge(values)};
        Check(CompanionGeometry.PublishIfChanged(ref previous,reversed,value=>Check(Wire(value).Count==2,"two edges")),"added edge");
        reversed.Reverse();Check(CompanionGeometry.PublishIfChanged(ref previous,reversed,value=>Check(Wire(value)[0][0]==values[0],"reversed order")),"reordering publishes");
        Check(CompanionGeometry.PublishIfChanged(ref previous,empty,onEmpty),"clearing publishes");
    }
    public static object WireForCultureTest()
    {
        CompanionGeometry.Edge[] previous=null;object result=null;
        var edges=new List<CompanionGeometry.Edge>{Edge(new[]{-900,50,94,100,7,-910,40,1})};
        CompanionGeometry.PublishIfChanged(ref previous,edges,value=>result=value);
        return result;
    }
    public static void Run(){VerifySegments();VerifyPublication();Console.WriteLine("CompanionGeometryFixture: PASS (5,000 ordered rectangle layouts; wire, first empty, failed publish, alias and all edge fields)");}
}
