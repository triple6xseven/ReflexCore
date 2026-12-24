#Requires -Version 5.1
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Assembly)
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

    public static int Run(string assemblyPath)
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

        Console.WriteLine("Passed {0}/{1}; mismatches={2}",checks-failures,checks,failures);
        return failures;
    }
}
'@ -ReferencedAssemblies 'System.dll','System.Core.dll','System.Security.dll'
$count = [AshleyOracleFieldQualification]::Run($dll)
if ((Get-FileHash -LiteralPath $dll -Algorithm SHA256).Hash -cne $hash) { throw 'Assembly changed during qualification.' }
if ($count -ne 0) { throw "$count semantic field contract mismatches." }
