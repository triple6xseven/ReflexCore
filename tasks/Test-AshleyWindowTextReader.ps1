#Requires -Version 5.1
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Assembly)
# Actual compiled validator, synthetic frames only. Run in a separate process
# for each exact Studio assembly revision. No WindowTextReader constructor,
# worker, WGC, UI, model, input or user data is used.
$ErrorActionPreference = 'Stop'
if ($PSVersionTable.PSEdition -ne 'Desktop') { throw 'Use Windows PowerShell for the .NET Framework Studio assembly.' }
$dll = (Resolve-Path -LiteralPath $Assembly).Path
$hash = (Get-FileHash -LiteralPath $dll -Algorithm SHA256).Hash
Write-Host "Studio assembly SHA256: $hash"
Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Reflection;
using System.Runtime.Serialization;

public static class AshleyOracleLayoutQualification
{
    const BindingFlags Instance = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;
    const BindingFlags Static = BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic;
    static Type readerType, frameType;
    static ConstructorInfo frameConstructor;
    static MethodInfo validate, remember, release, now;
    static int checks, failures;
    static long stamp;
    static readonly object Source = new object();

    sealed class W
    {
        public readonly string Text;
        public readonly int L, T, R, B;
        public readonly long First, Seen;
        public readonly int Ord;
        public readonly bool Number;
        public readonly int? Left;
        public W(string text, int l, int r, long first, int ord, long seen, bool number = false, int? left = null,
                 int top = 5, int bottom = 17)
        { Text=text; L=l; R=r; T=top; B=bottom; First=first; Ord=ord; Seen=seen; Number=number; Left=left; }
    }

    static Type Nested(string name) { return readerType.GetNestedType(name, BindingFlags.NonPublic); }

    static object Make(string name, params object[] pairs)
    {
        Type t = Nested(name);
        object result = Activator.CreateInstance(t, true);
        for (int i=0; i<pairs.Length; i+=2)
            t.GetProperty((string)pairs[i], Instance).SetValue(result, pairs[i+1], null);
        return result;
    }

    static Array ArrayOf(string name, object[] elements)
    {
        Array result = Array.CreateInstance(Nested(name), elements.Length);
        for (int i=0; i<elements.Length; i++) result.SetValue(elements[i], i);
        return result;
    }

    static object Reading(W[] words, string boundary, long? previous = null, int? unmatched = null,
                          bool clipped = false, string cue = null, int[] fieldWords = null, int value = 0, int cueIndex = 1, int rejected = 0)
    {
        object[] labels = new object[words.Length], anchors = new object[words.Length];
        for (int i=0; i<words.Length; i++)
        {
            W w=words[i];
            labels[i]=Make("Word","text",w.Text,"left",w.L,"right",w.R,"top",w.T,"bottom",w.B);
            int cell=(w.L+w.R)*3/(2*128) + 3*((w.T+w.B)*3/(2*96));
            anchors[i]=Make("Anchor","first",w.First,"ordinal",w.Ord,"seen",w.Seen,"cell",cell,
                            "number_like",w.Number,"right_of",w.Left);
        }
        object[] fields=fieldWords==null?new object[0]:new[]{Make("FieldGroup","words",fieldWords,"value",value,"unit","number")};
        object layout=Make("Layout","boundary",boundary,"previous",previous,"unmatched",unmatched,
            "changed_tiles",boundary=="compared"?(int?)0:boundary=="changed"?(int?)48:null,
            "cue",cue,"cue_word",cue==null?(int?)null:cueIndex,"anchors",ArrayOf("Anchor",anchors),
            "fields",ArrayOf("FieldGroup",fields));
        return Make("Reading","labels",ArrayOf("Word",labels),"spatial",layout,"clipped",clipped,"rejected",rejected);
    }

    static object Frame(long sequence, long time, long generation=1, object source=null)
    {
        return frameConstructor.Invoke(new object[]{128,96,sequence,generation,stamp+time,source??Source});
    }

    static object Reader() { return FormatterServices.GetUninitializedObject(readerType); }

    static bool Accept(object reader, object reading, object frame)
    {
        object witness;
        try { witness=validate.Invoke(reader,new[]{reading,frame}); }
        catch(TargetInvocationException ex)
        {
            if (!(ex.InnerException is InvalidDataException)) throw;
            return false;
        }
        // BASE retained only these three fields. Candidate uses the exact
        // production helper called after the pipe reply's full validation.
        if (remember!=null) remember.Invoke(reader,new[]{reading,frame,witness,(object)false});
        else
        {
            readerType.GetField("prior",Instance).SetValue(reader,frame);
            Array labels=(Array)reading.GetType().GetProperty("labels",Instance).GetValue(reading,null);
            readerType.GetField("priorCount",Instance).SetValue(reader,labels.Length);
            readerType.GetField("priorRevised",Instance).SetValue(reader,false);
        }
        return true;
    }

    static void Check(string name, bool actual, bool expected)
    {
        checks++;
        if(actual!=expected) failures++;
        Console.WriteLine("{0}: expected={1}, actual={2}",name,expected?"accept":"refuse",actual?"accept":"refuse");
    }

    static void Pair(string name, object first, object second, bool expected,
                     long firstSequence=10,long secondSequence=11,long secondTime=5000000,
                     long generation=1,object source=null)
    {
        object reader=Reader();
        try
        {
            if(!Accept(reader,first,Frame(firstSequence,0)))throw new InvalidDataException("Invalid positive first fixture: "+name);
            Check(name,Accept(reader,second,Frame(secondSequence,secondTime,generation,source)),expected);
        }
        finally { if(release!=null)release.Invoke(reader,null); }
    }

    static W[] Fresh(long seq, string label="Time")
    { return new[]{new W(label,5,30,seq,1,1),new W("19",36,61,seq,2,1,true,1)}; }
    static W[] Repeat(string label="Time",long first=10,long seen=2)
    { return new[]{new W(label,5,30,first,1,seen),new W("19",36,61,first,2,seen,true,1)}; }
    static object First() { return Reading(Fresh(10),"first"); }
    static object Prompt()
    {
        return Reading(new[]{new W("Time",5,30,10,1,1),new W("19",36,61,10,2,1,true,1),
            new W("Reconnect",5,35,10,3,1,false,null,45,57)},"prompt",cue:"reconnect",cueIndex:3);
    }
    static object Repeated(string text="Time",long first=10,long seen=2)
    { return Reading(Repeat(text,first,seen),"compared",10,0,false,null,new[]{1},2); }

    public static int Run(string assemblyPath)
    {
        Assembly studio=Assembly.LoadFrom(assemblyPath);
        readerType=studio.GetType("ReflexCore.Studio.WindowTextReader",true);
        frameType=studio.GetType("ReflexCore.Vision.VisionFrameInfo",true);
        frameConstructor=frameType.GetConstructor(Instance,null,new[]{typeof(int),typeof(int),typeof(long),
                            typeof(long),typeof(long),typeof(object)},null);
        validate=readerType.GetMethod("ValidateLayout",Instance);
        remember=readerType.GetMethod("RememberLayout",Instance);
        release=readerType.GetMethod("ReleaseLayoutWitness",Instance);
        now=frameType.GetMethod("Now100ns",Static);
        if(frameConstructor==null||validate==null||now==null)throw new InvalidOperationException("Missing validator contract");
        // Captures are synthetic but in the frame clock's past.
        stamp=(long)now.Invoke(null,null)-50000000;
        if(stamp<=0)throw new InvalidOperationException("Monotonic clock not ready");
        checks=failures=0;

        Pair("same witnessed words",First(),Repeated(),true);
        Pair("reordered OCR ordinals",First(),Reading(new[]{new W("19",36,61,10,2,2,true,2),
            new W("Time",5,30,10,1,2)},"compared",10,0,false,null,new[]{2},1),true);
        Pair("changed case/spelling",First(),Repeated("Stage"),false);
        Pair("invented older identity",First(),Repeated("Time",8),false);
        Pair("inflated seen across skipped captures",First(),Repeated("Time",10,5),false,10,15);
        Pair("valid skipped sequence at exact deadline",First(),Repeated(),true,10,15,6500000);
        Pair("gap one tick past deadline",First(),Repeated(),false,10,15,6500001);
        Pair("new generation",First(),Repeated(),false,10,11,5000000,2);
        Pair("new capture identity",First(),Repeated(),false,10,11,5000000,1,new object());
        Pair("compared after incomplete prior",Reading(Fresh(10),"partial",clipped:true),Repeated(),false);
        Pair("compared after prior cue",Prompt(),
             Reading(Repeat(),"compared",10,1,false,null,new[]{1},2),false);
        Pair("current partial cannot compare",First(),Reading(Repeat(),"compared",10,0,true),false);
        Pair("changed tiles with fresh anchors",First(),Reading(Fresh(11),"changed"),true);
        Pair("prior partial cannot report measured change",Reading(Fresh(10),"partial",clipped:true),
             Reading(Fresh(11),"changed"),false);
        Pair("prior rejected labels cannot compare",Reading(Fresh(10),"partial",rejected:1),
             Repeated(),false);
        Pair("exact 75 percent overlap",Reading(new[]{new W("Time",20,34,10,1,1)},"first"),
             Reading(new[]{new W("Time",22,36,10,1,2)},"compared",10,0),true);
        Pair("below 75 percent overlap",Reading(new[]{new W("Time",20,34,10,1,1)},"first"),
             Reading(new[]{new W("Time",23,37,10,1,2)},"compared",10,0),false);
        Pair("below threshold can begin new ID",Reading(new[]{new W("Time",20,34,10,1,1)},"first"),
             Reading(new[]{new W("Time",23,37,11,1,1)},"compared",10,1),true);
        Pair("one prior to two current candidates",Reading(new[]{new W("Time",20,34,10,1,1)},"first"),
             Reading(new[]{new W("Time",20,34,10,1,2),new W("Time",22,36,11,2,1)},"compared",10,0),false);
        Pair("two prior to one current candidate",Reading(new[]{new W("Time",20,34,10,1,1),
             new W("Time",22,36,10,2,1)},"first"),
             Reading(new[]{new W("Time",20,34,10,1,2)},"compared",10,1),false);
        Pair("fresh anchors may conservatively omit matching",First(),Reading(Fresh(11),"compared",10,2),true);

        W[] edgeBefore={new W("Time",5,29,10,1,1),new W("Other",5,28,10,2,1),new W("19",36,61,10,3,1,true,1)};
        W[] edgeAfter={new W("Time",5,28,10,1,2),new W("Other",5,29,10,2,2),new W("19",36,61,10,3,2,true,2)};
        Pair("changed predecessor: ordinary words only",Reading(edgeBefore,"first"),Reading(edgeAfter,"compared",10,0),true);
        Pair("changed predecessor: fabricated semantic field",Reading(edgeBefore,"first"),
             Reading(edgeAfter,"compared",10,0,false,null,new[]{2},3),false);

        foreach(string boundary in new[]{"partial","prompt"})
        {
            object reader=Reader();
            try
            {
                if(!Accept(reader,boundary=="prompt"?Prompt():Reading(Fresh(10),boundary,clipped:true),Frame(10,0)) ||
                   !Accept(reader,Reading(Fresh(11),boundary),Frame(11,5000000)))
                    throw new InvalidDataException("Recovery control was not accepted.");
                Check(boundary+" recovery requires two clean input readings",
                    Accept(reader,Reading(Repeat("Time",11),"compared",11,0),Frame(12,10000000)),true);
            }
            finally{if(release!=null)release.Invoke(reader,null);}
        }
        Console.WriteLine("Passed {0}/{1}; mismatches={2}",checks-failures,checks,failures);
        return failures;
    }
}
'@ -ReferencedAssemblies 'System.dll','System.Core.dll'
$count = [AshleyOracleLayoutQualification]::Run($dll)
if ((Get-FileHash -LiteralPath $dll -Algorithm SHA256).Hash -cne $hash) { throw 'Assembly changed during qualification.' }
if ($count -ne 0) { throw "$count semantic layout contract mismatches." }
