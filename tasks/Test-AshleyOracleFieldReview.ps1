#Requires -Version 5.1
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Assembly,[switch]$BaselinePresentation)
# Pure semantic review of exact compiled Studio assembly. No worker, model,
# WGC, screen, user data or input. One fresh PowerShell process per revision.
$ErrorActionPreference = 'Stop'
if ($PSVersionTable.PSEdition -ne 'Desktop') { throw 'Use Windows PowerShell for the .NET Framework Studio assembly.' }
$dll = (Resolve-Path -LiteralPath $Assembly).Path
$hash = (Get-FileHash -LiteralPath $dll -Algorithm SHA256).Hash
Write-Host "Studio assembly SHA256: $hash"
Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.Serialization;
using System.Security.Cryptography;
using System.Text;

public static class AshleyOracleFieldQualification
{
    const BindingFlags Instance = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;
    const BindingFlags Static = BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic;
    static Type readerType, reviewType, frameType, pairType;
    static MethodInfo collect, same, request, read, now;
    static ConstructorInfo frameConstructor, reviewConstructor;
    static int checks, failures;
    static readonly Guid Source = new Guid("12345678-1234-1234-1234-123456789abc");
    static readonly object Capture = new object();

    static Type Nested(string name) { return readerType.GetNestedType(name, BindingFlags.NonPublic); }

    static object Make(string name, params object[] pairs)
    {
        Type t=Nested(name); object result=Activator.CreateInstance(t,true);
        for(int i=0;i<pairs.Length;i+=2)
            t.GetProperty((string)pairs[i],Instance).SetValue(result,pairs[i+1],null);
        return result;
    }

    static Array ArrayOf(Type type, object[] elements)
    {
        Array result=Array.CreateInstance(type,elements.Length);
        for(int i=0;i<elements.Length;i++) result.SetValue(elements[i],i);
        return result;
    }

    static object Reading(string[] labels,string[] values,string[] units)
    {
        object[] words=new object[2*labels.Length],anchors=new object[words.Length],groups=new object[labels.Length];
        for(int i=0;i<labels.Length;i++)
        {
            words[2*i]=Make("Word","text",labels[i]);
            words[2*i+1]=Make("Word","text",values[i]);
            anchors[2*i]=Make("Anchor","first",10L,"ordinal",2*i+1,"seen",2L);
            anchors[2*i+1]=Make("Anchor","first",10L,"ordinal",2*i+2,"seen",2L,
                "number_like",true,"right_of",2*i+1);
            groups[i]=Make("FieldGroup","words",new[]{2*i+1},"value",2*i+2,"unit",units[i]);
        }
        object spatial=Make("Layout","boundary","compared","anchors",ArrayOf(Nested("Anchor"),anchors),
            "fields",ArrayOf(Nested("FieldGroup"),groups));
        return Make("Reading","labels",ArrayOf(Nested("Word"),words),"spatial",spatial);
    }
    static object One(string label,string value,string unit)
    { return Reading(new[]{label},new[]{value},new[]{unit}); }

    static Array Collect(object reading,Array shown=null)
    {
        if(shown==null) shown=(Array)reading.GetType().GetProperty("labels",Instance).GetValue(reading,null);
        return (Array)collect.Invoke(null,new object[]{reading,shown});
    }

    static object Frame(long sequence)
    {
        long captured=(long)now.Invoke(null,null);
        if(captured<=0)throw new InvalidOperationException("Monotonic clock unavailable");
        return frameConstructor.Invoke(new object[]{128,96,sequence,1L,captured,Capture});
    }

    static object Review(object reader,object frame,Array items)
    { return reviewConstructor.Invoke(new object[]{Source,reader,frame,0,items,"fixture:local"}); }

    static void Check(string name,bool actual,bool expected)
    {
        checks++;
        if(actual!=expected)failures++;
        Console.WriteLine("{0}: expected={1}, actual={2}",name,expected,actual);
    }

    static object MutatePair(object item,string label,string unit)
    {
        object copy=Activator.CreateInstance(pairType,true);
        foreach(string name in new[]{"Identity","Value","Text","Unit"})
            pairType.GetField(name,Instance).SetValue(copy,pairType.GetField(name,Instance).GetValue(item));
        pairType.GetField("Text",Instance).SetValue(copy,label);
        pairType.GetField("Unit",Instance).SetValue(copy,unit);
        return copy;
    }

    static string Binding(string wire)
    {
        using(var sha=SHA256.Create())
            return BitConverter.ToString(sha.ComputeHash(Encoding.UTF8.GetBytes(wire))).Replace("-","").ToLowerInvariant();
    }

    static string Reply(string digest,string status,string field,string provider)
    { return "{\"schema\":\"reflexcore.cognitive.reviewed-fields.v1\",\"binding\":\""+digest+
        "\",\"model\":\"fixture:local\",\"status\":\""+status+"\",\"field\":"+field+
        ",\"elapsed_us\":1,\"provider\":"+provider+"}"; }

    static string Provider(string requested,string submission,string digest,string input,string output)
    { return "{\"generation_requested\":"+requested+",\"generation_submission\":\""+submission+
        "\",\"model_digest\":"+digest+",\"reported_input_tokens\":"+input+
        ",\"reported_output_tokens\":"+output+"}"; }

    static void AssertReply(object reader,Array items,string name,string status,string field,string provider,
                            int expectedChoice,string expectedMessage,bool wrongBinding=false)
    {
        object frame=Frame(20), review=Review(reader,frame,items);
        string line=(string)request.Invoke(review,new[]{frame});
        string binding=wrongBinding?new string('c',64):Binding(line);
        object[] args={Reply(binding,status,field,provider),null};
        int selected=(int)read.Invoke(review,args);
        Check(name,selected==expectedChoice && ((string)args[1]).StartsWith(expectedMessage,StringComparison.Ordinal),true);
        // Every reply consumes the review binding exactly once.
        selected=(int)read.Invoke(review,args);
        Check(name+" replay refused",selected==-1 && (string)args[1]=="Unverified response. No field selected.",true);
    }

    static void SetEvidence(object reader,object frame,byte[] pixels)
    {
        readerType.GetProperty("Evidence",Instance).GetSetMethod(true).Invoke(reader,new[]{frame});
        readerType.GetField("evidencePixels",Instance).SetValue(reader,pixels);
    }

    static object FrameFor(long sequence,long generation,object capture,long age100ns)
    {
        long captured=(long)now.Invoke(null,null)-age100ns;
        if(captured<=0)throw new InvalidOperationException("Monotonic clock unavailable");
        return frameConstructor.Invoke(new object[]{128,96,sequence,generation,captured,capture});
    }

    static void PresentationCases(object reader,bool baseline)
    {
        var original=new byte[128*96*4];
        var changed=(byte[])original.Clone();
        // One changed byte well outside the old caption/value rectangles.
        // This could contain a competing candidate; no OCR truth is invented.
        changed[(80*128+100)*4]=1;
        var caption=Make("Word","left",4,"top",4,"right",20,"bottom",12,"text","Time");
        var number=Make("Word","left",24,"top",4,"right",32,"bottom",12,"text","19");
        var unchanged=readerType.GetMethod("Unchanged",Instance);
        var submitted=Frame(5);
        var items=Collect(One("Time","19","number"));
        var reviewed=Review(reader,submitted,items);
        request.Invoke(reviewed,new[]{submitted});
        var support=Frame(8);var changedFrame=Frame(9);
        SetEvidence(reader,support,original);
        Check("old caption unchanged despite outside-region change",
            (bool)unchanged.Invoke(reader,new object[]{caption,changedFrame,changed}),true);
        Check("old value unchanged despite outside-region change",
            (bool)unchanged.Invoke(reader,new object[]{number,changedFrame,changed}),true);
        Check("old reviewed field list still agrees on post-submit OCR",
            (bool)same.Invoke(reviewed,new object[]{Source,reader,support,0,items})&&
            (long)reviewType.GetProperty("Submitted",Instance).GetValue(reviewed,null)==5L,true);
        // The baseline proves the old inputs actually pass the existing
        // component checks. It does not construct an OracleView or claim
        // to exercise a WPF highlight, provider or display.
        var type=reviewType.GetNestedType("PresentationGate",BindingFlags.NonPublic);
        if(baseline)
        {
            Check("baseline has no full-presentation witness",type==null,true);
            return;
        }
        if(type==null)throw new InvalidOperationException("Missing full-presentation witness");
        var gate=Activator.CreateInstance(type,true);
        var observe=type.GetMethod("Observe",Instance);
        var current=type.GetMethod("Current",Instance);
        var reset=type.GetMethod("Reset",Instance);
        Func<object,object,byte[],bool> seen=(e,d,p)=>(bool)observe.Invoke(gate,new object[]{reader,e,d,p});
        Func<object,object,bool> live=(e,d)=>(bool)current.Invoke(gate,new object[]{reader,e,d});

        support=Frame(20);SetEvidence(reader,support,original);
        Check("exact same accepted frame",live(support,support),true);
        var identical=Frame(21);
        Check("byte-identical newer displayed frame",seen(support,identical,original),true);
        Check("checked displayed identity can be used",live(support,identical),true);
        var different=Frame(22);
        Check("unchecked newer display is not current",live(support,different),false);
        Check("outside-region change withholds semantic presentation",seen(support,different,changed),false);
        Check("changed frame cannot publish old highlight",live(support,different),false);
        var restored=Frame(23);
        Check("restored bytes cannot revive pre-change OCR",seen(support,restored,original),false);
        Check("backward display cannot revive old proof",live(support,support),false);
        var fresh=Frame(24);SetEvidence(reader,fresh,original);
        Check("fresh accepted OCR at later sequence resumes",seen(fresh,fresh,original),true);
        var next=Frame(25);
        Check("stable later frame resumes without extra OCR",seen(fresh,next,original),true);
        var unobserved=Frame(26);
        Check("missing borrowed pixels withheld",seen(fresh,unobserved,null),false);
        Check("new display cannot reuse proof for different display",live(fresh,next),false);
        Check("new capture with equal value refused",seen(fresh,FrameFor(27,1,new object(),0),original),false);
        Check("new generation with equal value refused",seen(fresh,FrameFor(27,2,Capture,0),original),false);
        var foreign=FormatterServices.GetUninitializedObject(readerType);
        SetEvidence(foreign,fresh,original);
        Check("other reader cannot reuse review witness",
            (bool)current.Invoke(gate,new object[]{foreign,fresh,fresh}),false);
        var stale=FrameFor(28,1,Capture,10000000);
        SetEvidence(reader,stale,original);
        Check("expired exact frame refused",live(stale,stale),false);
        var currentFrame=Frame(29);SetEvidence(reader,currentFrame,original);
        reset.Invoke(gate,null);
        Check("new review resets only local presentation witness",live(currentFrame,currentFrame),true);
        var start=Frame(30);
        Check("review begins while displayed frame is unclassified",seen(currentFrame,start,null),false);
        var later=Frame(31);
        Check("identical restoration cannot revive pre-review OCR",seen(currentFrame,later,original),false);
        var afterReview=Frame(32);SetEvidence(reader,afterReview,original);
        Check("accepted OCR after review-start boundary resumes",seen(afterReview,afterReview,original),true);
        var duplicated=Collect(Reading(new[]{"Time","Time"},new[]{"19","19"},new[]{"number","number"}));
        Check("new competing caption withdraws frozen review",
            (bool)same.Invoke(reviewed,new object[]{Source,reader,afterReview,0,duplicated}),false);
    }

    public static int Run(string assemblyPath,bool baselinePresentation)
    {
        Assembly studio=Assembly.LoadFrom(assemblyPath);
        readerType=studio.GetType("ReflexCore.Studio.WindowTextReader",true);
        reviewType=studio.GetType("ReflexCore.Studio.OracleFieldReview",true);
        frameType=studio.GetType("ReflexCore.Vision.VisionFrameInfo",true);
        pairType=reviewType.GetNestedType("Pair",BindingFlags.NonPublic);
        collect=reviewType.GetMethod("Collect",Static); same=reviewType.GetMethod("Same",Instance);
        request=reviewType.GetMethod("Request",Instance); read=reviewType.GetMethod("Read",Instance);
        now=frameType.GetMethod("Now100ns",Static);
        frameConstructor=frameType.GetConstructor(Instance,null,new[]{typeof(int),typeof(int),typeof(long),
                            typeof(long),typeof(long),typeof(object)},null);
        reviewConstructor=reviewType.GetConstructor(Instance,null,new[]{typeof(Guid),readerType,frameType,
                           typeof(int),pairType.MakeArrayType(),typeof(string)},null);
        if(collect==null||same==null||request==null||read==null||now==null||frameConstructor==null||reviewConstructor==null)
            throw new InvalidOperationException("Missing reviewed-field contract");
        // Do not call the WindowTextReader ctor: it starts a native worker.
        object reader=FormatterServices.GetUninitializedObject(readerType);
        checks=failures=0;
        var good=One("Complete","64%","percent");
        Check("valid percent",Collect(good).Length==1,true);
        Check("ordinary OCR quantity including leading zero",Collect(One("Resource","\u00d7007","quantity")).Length==1,true);
        Check("ordinary OCR number including leading zero",Collect(One("Time","0004","number")).Length==1,true);
        Check("ordinary percentage above 100 is a grammar, not a fact",Collect(One("Progress","105%","percent")).Length==1,true);
        Check("40 ASCII letter limit",Collect(One(new string('A',40),"19","number")).Length==1,true);
        Check("three-word label",Collect(One("Time Left Now","19","number")).Length==1,true);
        Check("incorrect unit",Collect(One("Complete","64%","number")).Length==0,true);
        foreach(string value in new[]{"abc","x4%","+4","4h","%","\u00d7","\u0661\u0662"})
            Check("invalid numeric spelling "+value,Collect(One("Time",value,"number")).Length==0,true);
        Check("duplicate name (ASCII case insensitive)",Collect(Reading(new[]{"Time","TIME"},new[]{"6","8"},new[]{"number","number"})).Length==0,true);
        foreach(string label in new[]{"Bad-Label","A B C D","A  B",new string('A',41),"\u00c5"})
            Check("invalid label "+label,Collect(One(label,"6","number")).Length==0,true);
        Check("invalid second field withholds entire list",Collect(Reading(new[]{"Time","Done"},new[]{"19","64%"},new[]{"number","number"})).Length==0,true);
        var all=(Array)good.GetType().GetProperty("labels",Instance).GetValue(good,null);
        Check("missing visible value",Collect(good,ArrayOf(Nested("Word"),new[]{all.GetValue(0)})).Length==0,true);
        var reviewedItems=Collect(good);
        object first=Frame(10),second=Frame(11),reviewed=Review(reader,first,reviewedItems),item=reviewedItems.GetValue(0);
        Func<Array,bool> compatible=items=>(bool)same.Invoke(reviewed,new object[]{Source,reader,second,0,items});
        Check("same frozen review",compatible(reviewedItems),true);
        Check("changed unit despite same identity",compatible(ArrayOf(pairType,new[]{MutatePair(item,"Complete","number")})),false);
        Check("changed name despite same identity",compatible(ArrayOf(pairType,new[]{MutatePair(item,"Different","percent")})),false);

        string digest="\""+new string('b',64)+"\"";
        string complete=Provider("true","completion_reported",digest,"12","2");
        const string unverified="Unverified response. No field selected.";
        AssertReply(reader,reviewedItems,"valid no-match","refused","null",complete,-1,"The model found no clear match.");
        AssertReply(reader,reviewedItems,"unsent no-match","refused","null",Provider("false","not_attempted","null","null","null"),-1,unverified);
        AssertReply(reader,reviewedItems,"incomplete no-match","refused","null",Provider("true","endpoint_responded",digest,"12","2"),-1,unverified);
        AssertReply(reader,reviewedItems,"no-match missing tokens","refused","null",Provider("true","completion_reported",digest,"null","2"),-1,unverified);
        AssertReply(reader,reviewedItems,"no-match bad model digest","refused","null",Provider("true","completion_reported","\"bad\"","12","2"),-1,unverified);
        AssertReply(reader,reviewedItems,"no-match over budget","refused","null",Provider("true","completion_reported",digest,"897","2"),-1,unverified);
        AssertReply(reader,reviewedItems,"unavailable not a model choice","unavailable","null",
            Provider("false","not_attempted","null","null","null"),-1,"Local inference unavailable.");
        AssertReply(reader,reviewedItems,"valid proposal","proposed","1",complete,0,"fixture:local chose Complete");
        AssertReply(reader,reviewedItems,"proposal wrong binding","proposed","1",complete,-1,unverified,true);
        AssertReply(reader,reviewedItems,"proposal outside reviewed list","proposed","2",complete,-1,unverified);

        PresentationCases(reader,baselinePresentation);

        Console.WriteLine("Passed {0}/{1}; mismatches={2}",checks-failures,checks,failures);
        return failures;
    }
}
'@ -ReferencedAssemblies 'System.dll','System.Core.dll','System.Security.dll'
$count = [AshleyOracleFieldQualification]::Run($dll,$BaselinePresentation.IsPresent)
if ((Get-FileHash -LiteralPath $dll -Algorithm SHA256).Hash -cne $hash) { throw 'Assembly changed during qualification.' }
if ($count -ne 0) { throw "$count semantic field contract mismatches." }
