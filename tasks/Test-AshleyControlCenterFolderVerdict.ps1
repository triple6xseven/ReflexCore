#Requires -Version 5.1
[CmdletBinding()]
param([Parameter(Mandatory)][string]$HostAssembly,[switch]$Baseline)
# Exercise actual compiled StudioHost queue projection, never construct a Form,
# read user history, start a worker, open a report or grant continuation.
$ErrorActionPreference='Stop'
if($PSVersionTable.PSEdition -ne 'Desktop'){throw 'Use Windows PowerShell for the .NET Framework StudioHost assembly.'}
$hostPath=(Resolve-Path -LiteralPath $HostAssembly).Path
$studioPath=Join-Path (Split-Path -Parent $hostPath) 'ReflexCore.Studio.dll'
if(!(Test-Path -LiteralPath $studioPath -PathType Leaf)){throw 'Missing companion Studio assembly'}
$hostHash=(Get-FileHash -LiteralPath $hostPath -Algorithm SHA256).Hash
$studioHash=(Get-FileHash -LiteralPath $studioPath -Algorithm SHA256).Hash
Write-Host "StudioHost SHA256: $hostHash"
Write-Host "Studio SHA256: $studioHash"
$root=Join-Path ([IO.Path]::GetTempPath()) ('ashley-verdict-'+[guid]::NewGuid().ToString('N'))
if(Test-Path -LiteralPath $root){throw 'Use a fresh scratch directory'}
[void][IO.Directory]::CreateDirectory($root)
$tag=[guid]::NewGuid().ToString('N')
$marker=Join-Path $root 'fixture.owned'
[IO.File]::WriteAllText($marker,$tag)
try{
Add-Type -TypeDefinition @'
using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Web.Script.Serialization;

public static class AshleyHandoffVerdictFixture
{
    const BindingFlags Instance=BindingFlags.Instance|BindingFlags.Public|BindingFlags.NonPublic;
    const BindingFlags Static=BindingFlags.Static|BindingFlags.Public|BindingFlags.NonPublic;
    static readonly JavaScriptSerializer Json=new JavaScriptSerializer();
    static Type queueType,receiptType,summaryType,metricsType,linkType;
    static MethodInfo map,detail,continueGate;
    static int checks;
    static readonly List<string> failures=new List<string>();

    static object Make(Type type,params object[] pairs)
    {
        object value=Activator.CreateInstance(type,true);
        for(int i=0;i<pairs.Length;i+=2)
            type.GetProperty((string)pairs[i],Instance).SetValue(value,pairs[i+1],null);
        return value;
    }
    static object Get(object value,string name){return value.GetType().GetProperty(name,Instance).GetValue(value,null);}
    static void Check(string name,bool value)
    {
        checks++;if(!value)failures.Add(name);
        Console.WriteLine("{0}: {1}",name,value?"pass":"FAIL");
    }

    static object Handoff(string id,string outcome,string verification,string reason,int present,int missing,int unreadable,int changed)
    {
        object summary=Make(summaryType,"ready",present>0 && missing==0 && unreadable==0 && changed==0,
            "present",present,"missing",missing,"unreadable",unreadable,"changed",changed,"mismatched",0);
        return Make(receiptType,"schema","reflexcore.task.receipt.v1","task_id",id,"run_id",id,"stage","handoff",
            "outcome",outcome,"verification",verification,"reason",reason,"metrics",Make(metricsType,"model_calls",0),"handoff",summary);
    }

    static object Queue(string id,string outcome,string verification,string reason)
    {
        return Make(receiptType,"schema","reflexcore.task.receipt.v1","task_id",id,"run_id",id,"stage","queue",
            "outcome",outcome,"verification",verification,"reason",reason);
    }

    // Frozen typed receipt cases match the existing RetainedReceiptFixture
    // producer/queue contract. Expected presentation is not derived from
    // MapStudioRow or the new helper.
    static void Case(string root,string name,string terminal,Func<string,object> build,bool accepted,
        string expectedStatus,string expectedPrefix,string expectedDetail,string counts,string detailCounts,bool canContinue)
    {
        string folder=Path.Combine(root,name);
        string history=Path.Combine(folder,"data","bridge","queue-history");
        Directory.CreateDirectory(history);
        string id="20260101000000000-"+Guid.NewGuid().ToString("N");
        string path=Path.Combine(history,id+"."+terminal);
        object receipt=build==null?null:build(id);
        File.WriteAllLines(path,receipt==null?new[]{"REVIEW","verify-handoff.ps1"}:
            new[]{"REVIEW","verify-handoff.ps1",Json.Serialize(receipt)});
        byte[] before=File.ReadAllBytes(path);
        object store=Activator.CreateInstance(queueType,new object[]{folder});
        object exact=queueType.GetMethod("ExactTask",Instance).Invoke(store,new object[]{id});
        object row=((IEnumerable)queueType.GetMethod("Snapshot",Instance).Invoke(store,null))
            .Cast<object>().Single(r=>(string)Get(r,"Id")==id);
        Check(name+" retained validity",(exact!=null)==accepted &&
            ((Get(row,"Receipt")!=null)==(accepted&&receipt!=null)));
        object projected=map.Invoke(null,new[]{row});
        Check(name+" terminal status",(string)Get(projected,"Status")==expectedStatus &&
            (string)Get(projected,"State")==terminal);
        string evidence=(string)Get(projected,"Evidence");
        Check(name+" verdict boundary",evidence!=null && evidence.StartsWith(expectedPrefix,StringComparison.Ordinal) &&
            (expectedPrefix.StartsWith("Folder verdict:",StringComparison.Ordinal) ||
             evidence.IndexOf("Folder verdict:",StringComparison.Ordinal)<0));
        Check(name+" recorded counts",counts==null || evidence.Contains(counts));
        object link=Make(linkType,"new_extension",".png");
        // True is a synthetic *validReport argument*, not actual permission
        // or a disk report. It exercises only the preexisting gate.
        bool continuation=(bool)continueGate.Invoke(null,new[]{Get(row,"Receipt"),link,(object)true});
        Check(name+" continuation independent",continuation==canContinue &&
            !(bool)Get(projected,"Approve") && !(bool)Get(projected,"Cancel") && !(bool)Get(projected,"Continue"));
        Check(name+" history unchanged",before.SequenceEqual(File.ReadAllBytes(path)) &&
            !Directory.Exists(Path.Combine(folder,"data","bridge","queue-requests")));
        if(detail!=null && expectedDetail!=null)
        {
            string legacy=(string)detail.Invoke(null,new[]{row,(object)true});
            Check(name+" legacy detail uses same boundary",legacy!=null &&
                legacy.StartsWith(expectedDetail,StringComparison.Ordinal) && legacy.Contains(detailCounts));
        }
    }

    public static int Run(string hostPath,string studioPath,string root,bool baseline)
    {
        if(!File.Exists(Path.Combine(root,"fixture.owned")))throw new InvalidOperationException("Use an owned fixture directory");
        Assembly.LoadFrom(studioPath);
        var host=Assembly.LoadFrom(hostPath);
        queueType=host.GetType("ReflexCore.Bridge.QueueStore",true);
        receiptType=host.GetType("ReflexCore.Bridge.TaskReceipt",true);
        summaryType=host.GetType("ReflexCore.Bridge.HandoffSummary",true);
        metricsType=host.GetType("ReflexCore.Bridge.HandoffMetrics",true);
        linkType=host.GetType("ReflexCore.Bridge.FolderResultLink",true);
        Type dashboard=host.GetType("ReflexCore.Control.Dashboard",true);
        map=dashboard.GetMethod("MapStudioRow",Static);
        detail=dashboard.GetMethod("HandoffEvidence",Static);
        continueGate=host.GetType("ReflexCore.Control.FolderWorkflow",true).GetMethod("CanContinue",Static);
        if(map==null || continueGate==null || (detail==null)!=baseline)throw new InvalidOperationException("Wrong fixture revision or methods");
        checks=0;failures.Clear();
        const string historical="Recorded folder counts \u00b7 no completed verdict";
        const string none="No independent result available.";
        string readyCounts="1 present \u00b7 0 missing \u00b7 0 checksums mismatched \u00b7 0 unreadable \u00b7 0 changed";
        string missingCounts="1 present \u00b7 1 missing \u00b7 0 checksums mismatched \u00b7 0 unreadable \u00b7 0 changed";
        string unknownCounts="1 present \u00b7 0 missing \u00b7 0 checksums mismatched \u00b7 1 unreadable \u00b7 0 changed";
        string changedCounts="1 present \u00b7 0 missing \u00b7 0 checksums mismatched \u00b7 0 unreadable \u00b7 1 changed";
        string readyDetail="1 found \u00b7 0 missing \u00b7 0 checksum mismatches \u00b7 0 unreadable \u00b7 0 changed";
        string missingDetail="1 found \u00b7 1 missing \u00b7 0 checksum mismatches \u00b7 0 unreadable \u00b7 0 changed";
        string unknownDetail="1 found \u00b7 0 missing \u00b7 0 checksum mismatches \u00b7 1 unreadable \u00b7 0 changed";
        string changedDetail="1 found \u00b7 0 missing \u00b7 0 checksum mismatches \u00b7 0 unreadable \u00b7 1 changed";
        Case(root,"completed-ready","completed",id=>Handoff(id,"verified","verified","disk_readback",1,0,0,0),true,
            "Verified","Folder verdict: Ready","Ready \u00b7 ",readyCounts,readyDetail,true);
        Case(root,"completed-needs-attention","completed",id=>Handoff(id,"verified","verified","disk_readback",1,1,0,0),true,
            "Verified","Folder verdict: Needs attention","Needs attention \u00b7 ",missingCounts,missingDetail,false);
        Case(root,"cancelled-verified-ready","cancelled",id=>Handoff(id,"cancelled","verified","cancelled_effect_verified",1,0,0,0),true,
            "Cancelled \u00b7 effect verified",historical,historical,readyCounts,readyDetail,false);
        Case(root,"cancelled-verified-needs-attention","cancelled",id=>Handoff(id,"cancelled","verified","cancelled_effect_verified",1,1,0,0),true,
            "Cancelled \u00b7 effect verified",historical,historical,missingCounts,missingDetail,false);
        Case(root,"unknown-unreadable","completed",id=>Handoff(id,"unverified","unknown","effect_unknown",1,0,1,0),true,
            "Completed without verification \u00b7 effect unknown",historical,historical,unknownCounts,unknownDetail,false);
        Case(root,"unknown-changed","completed",id=>Handoff(id,"unverified","unknown","effect_unknown",1,0,0,1),true,
            "Completed without verification \u00b7 effect unknown",historical,historical,changedCounts,changedDetail,false);
        Case(root,"cancelled-effect-unknown","cancelled",id=>Queue(id,"cancelled","unknown","cancelled_effect_unknown"),true,
            "Cancelled \u00b7 effect unknown",none,null,null,null,false);
        Case(root,"forged-unknown-ready","completed",id=>Handoff(id,"unverified","unknown","effect_unknown",1,0,0,0),false,
            "Completed without verification",none,null,null,null,false);
        Case(root,"legacy-two-line","completed",null,true,"Completed without verification",none,null,null,null,false);
        Console.WriteLine("Passed {0}/{1}; mismatches={2}",checks-failures.Count,checks,failures.Count);
        if(!baseline)return failures.Count;
        var predicted=new[]{"cancelled-verified-ready verdict boundary","cancelled-verified-needs-attention verdict boundary",
            "unknown-unreadable verdict boundary","unknown-changed verdict boundary"};
        if(!failures.SequenceEqual(predicted))return 1;
        Console.WriteLine("Baseline: exactly four expected misleading verdicts; all retained status/count/continuation controls pass.");
        return 0;
    }
}
'@ -ReferencedAssemblies 'System.dll','System.Core.dll','System.Web.Extensions.dll'
    $count=[AshleyHandoffVerdictFixture]::Run($hostPath,$studioPath,$root,$Baseline.IsPresent)
    if((Get-FileHash -LiteralPath $hostPath -Algorithm SHA256).Hash -cne $hostHash -or
       (Get-FileHash -LiteralPath $studioPath -Algorithm SHA256).Hash -cne $studioHash){throw 'Assembly changed during test'}
    if($count -ne 0){throw 'Unexpected handoff presentation qualification outcome'}
}finally{
    $actual=(Resolve-Path -LiteralPath $root).ProviderPath
    if($actual -cne $root -or [IO.File]::ReadAllText($marker) -cne $tag -or
       ((Get-Item -LiteralPath $root).Attributes -band [IO.FileAttributes]::ReparsePoint) -or
       @(Get-ChildItem -LiteralPath $root -Recurse -Force -Attributes ReparsePoint).Count){throw 'Review scratch identity before cleanup'}
    Remove-Item -LiteralPath $actual -Recurse -Force
}
