// Exercises only an owned temporary queue history. No workers, UI or real data.
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Web.Script.Serialization;
using ReflexCore.Bridge;

static class RetainedReceiptFixture
{
    static readonly JavaScriptSerializer Json = new JavaScriptSerializer();
    const string HandoffScript = "verify-handoff.ps1";
    const string CompositionScript = "compose-text.ps1";
    static string root;
    static int checks, cases;

    static void Check(bool value, string detail)
    {
        checks++;
        if (!value) throw new InvalidOperationException(detail);
    }

    static TaskReceipt Handoff(string id, bool ready)
    {
        return new TaskReceipt
        {
            schema="reflexcore.task.receipt.v1",task_id=id,run_id=id,stage="handoff",
            outcome="verified",verification="verified",reason="disk_readback",
            metrics=new HandoffMetrics { model_calls=0 },
            handoff=new HandoffSummary { ready=ready,present=1,missing=ready?0:1 }
        };
    }

    static TaskReceipt Composition(string id, bool chain, string editor)
    {
        return new TaskReceipt
        {
            schema="reflexcore.task.receipt.v1",task_id=id,
            run_id=new string('a',editor=="notepad"?32:56),stage="composition",
            outcome="verified",verification="verified",reason="verified_goal",
            version=1,goal=chain?"editor.derive_chain":"editor.derive_copy",editor=editor,
            completed_steps=chain?6:4,published_outputs=chain?2:1
        };
    }

    static TaskReceipt Queue(string id, string outcome, string verification, string reason)
    {
        return new TaskReceipt { schema="reflexcore.task.receipt.v1",task_id=id,run_id=id,
            stage="queue",outcome=outcome,verification=verification,reason=reason };
    }

    // Invoke the existing typed MCP read path; no listening transport or editor.
    static Dictionary<string,object> ReadMcp(string folder,string id)
    {
        var ctor=typeof(McpServer).GetConstructors(BindingFlags.Instance|BindingFlags.NonPublic).Single();
        var server=ctor.Invoke(new object[]{folder,null,false,null,false,null});
        var read=typeof(McpServer).GetMethod("Call",BindingFlags.Instance|BindingFlags.NonPublic);
        try {
            var value=read.Invoke(server,new object[]{"get_task_result",new Dictionary<string,object>{{"task_id",id}}});
            return (Dictionary<string,object>)Json.DeserializeObject(Json.Serialize(value));
        } catch(TargetInvocationException ex) {
            if(ex.GetBaseException() is ArgumentException)return null;
            throw;
        }
    }

    static object Field(Dictionary<string,object> packet,string key)
    {
        object value;
        return packet.TryGetValue(key,out value)?value:null;
    }

    // A genuinely invalid receipt must not be readable by exact ID or be
    // exposed as verified by the bounded Studio projection. The original
    // history manifest remains untouched and its terminal label is preserved.
    static void Case(string name,string script,string terminal,Func<string,TaskReceipt> build,
        bool accepted,string verdict=null)
    {
        cases++;
        string folder=Path.Combine(root,name);
        string history=Path.Combine(folder,"data","bridge","queue-history");
        Directory.CreateDirectory(history);
        string id="20260101000000000-"+Guid.NewGuid().ToString("N");
        string path=Path.Combine(history,id+"."+terminal);
        var receipt=build==null?null:build(id);
        var lines=receipt==null?new[]{"REVIEW",script}:new[]{"REVIEW",script,Json.Serialize(receipt)};
        File.WriteAllLines(path,lines);
        var bytes=File.ReadAllBytes(path);
        var store=new QueueStore(folder);
        var exact=store.ExactTask(id);
        var projected=store.Snapshot().Single(row=>row.Id==id);
        Check(projected.State==terminal,name+": projection lost terminal label");
        Check(accepted?(exact!=null && exact.State==terminal):exact==null,name+": invalid exact-ID result");
        if(accepted && receipt!=null){
            Check(exact.Receipt!=null && exact.Receipt.task_id==id && exact.Receipt.run_id==receipt.run_id,
                name+": matching retained receipt lost");
            Check(projected.Receipt!=null && projected.Verification==receipt.verification,
                name+": matching projected receipt lost");
        }else{
            Check(projected.Receipt==null && projected.Verification=="not_confirmed",name+": bad or absent evidence became confirmed");
        }
        var packet=ReadMcp(folder,id);
        Check(accepted?packet!=null:packet==null,name+": MCP exposed invalid history or rejected valid history");
        if(accepted){
            Check(Object.Equals(Field(packet,"state"),terminal),name+": MCP terminal state changed");
            Check((Field(packet,"receipt")!=null)==(receipt!=null),name+": MCP receipt presence changed");
            Check(Object.Equals(Field(packet,"folder_verdict"),verdict),name+": MCP overstated or lost folder verdict");
        }
        Check(bytes.SequenceEqual(File.ReadAllBytes(path)),name+": reading history changed original evidence");
        Check(!Directory.Exists(Path.Combine(folder,"data","bridge","queue-requests")),name+": read wrote a decision marker");
    }

    static void CacheCase()
    {
        cases++;
        string folder=Path.Combine(root,"changed-history");
        string history=Path.Combine(folder,"data","bridge","queue-history");
        Directory.CreateDirectory(history);
        string id="20260101000000000-"+Guid.NewGuid().ToString("N");
        string path=Path.Combine(history,id+".completed");
        var receipt=Handoff(id,true);
        File.WriteAllLines(path,new[]{"REVIEW",HandoffScript,Json.Serialize(receipt)});
        var store=new QueueStore(folder);
        var original=store.Snapshot().Single(row=>row.Id==id);
        Check(original.Receipt!=null && original.Verification=="verified","cache: baseline valid receipt unavailable");
        DateTime before=File.GetLastWriteTimeUtc(path);
        receipt.run_id=new string('f',32);
        File.WriteAllLines(path,new[]{"REVIEW",HandoffScript,Json.Serialize(receipt)});
        File.SetLastWriteTimeUtc(path,before.AddSeconds(3));
        var after=store.Snapshot().Single(row=>row.Id==id);
        Check(after.State=="completed" && after.Receipt==null && after.Verification=="not_confirmed",
            "cache: changed retained receipt remained verified");
        Check(store.ExactTask(id)==null,"cache: changed exact-ID receipt was accepted");
        Check(ReadMcp(folder,id)==null,"cache: changed receipt remained available through MCP");
    }

    static void Main(string[] args)
    {
        root=Path.GetFullPath(args[0]);
        if(!File.Exists(Path.Combine(root,"fixture.owned")))throw new InvalidOperationException("Use an owned fixture directory");
        if(args.Length==2 && args[1]=="cache-only"){
            CacheCase();
            Console.WriteLine("PASS: "+checks+" changed retained cache assertions.");
            return;
        }
        Case("wrong-handoff-run",HandoffScript,"completed",id=>{var a=Handoff(id,true);a.run_id=new string('f',32);return a;},false);
        Case("empty-ready-summary",HandoffScript,"completed",id=>{var a=Handoff(id,true);a.handoff.present=0;return a;},false);
        Case("wrong-ready-summary",HandoffScript,"completed",id=>{var a=Handoff(id,true);a.handoff.ready=false;return a;},false);
        Case("wrong-handoff-stage",HandoffScript,"completed",id=>{var a=Handoff(id,true);a.stage="goal";return a;},false);
        Case("nonzero-model-calls",HandoffScript,"completed",id=>{var a=Handoff(id,true);a.metrics.model_calls=1;return a;},false);
        Case("wrong-terminal-outcome",HandoffScript,"failed",id=>Handoff(id,true),false);
        Case("negative-unverified-count",HandoffScript,"completed",id=>{var a=Handoff(id,true);a.outcome="unverified";a.verification="unknown";a.reason="effect_unknown";a.handoff.present=-1;return a;},false);
        Case("wrong-handoff-reason",HandoffScript,"completed",id=>{var a=Handoff(id,true);a.reason="verified_goal";return a;},false);
        Case("wrong-manifest-skill",HandoffScript,"completed",id=>{
            var a=Handoff(id,true);a.stage="notepad";a.run_id=new string('f',32);a.handoff=null;a.metrics=null;
            a.skill=new SkillEvidence{schema="reflexcore.skill.evidence.v1",run_id=a.run_id,skill_id="artifact.verify_saved_text",skill_version=1,
                adapter="notepad",adapter_version=1,verifier_version=1,outcome="verified",readback_us=5};
            return a;
        },false);
        Case("wrong-composition-goal",CompositionScript,"completed",id=>{var a=Composition(id,false,"notepad");a.goal="unknown";return a;},false);
        Case("wrong-composition-version",CompositionScript,"completed",id=>{var a=Composition(id,false,"notepad");a.version=2;return a;},false);
        Case("wrong-composition-editor",CompositionScript,"completed",id=>{var a=Composition(id,false,"notepad");a.editor="unsupported";return a;},false);
        Case("wrong-composition-count",CompositionScript,"completed",id=>{var a=Composition(id,false,"notepad");a.published_outputs=2;return a;},false);
        Case("wrong-composition-steps",CompositionScript,"completed",id=>{var a=Composition(id,true,"winforms-background");a.completed_steps=4;return a;},false);
        Case("wrong-composition-run",CompositionScript,"completed",id=>{var a=Composition(id,false,"notepad");a.run_id=new string('c',56);return a;},false);
        Case("queue-false-verification",HandoffScript,"completed",id=>Queue(id,"verified","verified","disk_readback"),false);
        Case("handoff-ready",HandoffScript,"completed",id=>Handoff(id,true),true,"ready");
        Case("handoff-needs-attention",HandoffScript,"completed",id=>Handoff(id,false),true,"needs_attention");
        Case("handoff-cancelled-verified",HandoffScript,"cancelled",id=>{var a=Handoff(id,true);a.outcome="cancelled";a.reason="cancelled_effect_verified";return a;},true);
        Case("unknown-ready-invalid",HandoffScript,"completed",id=>{var a=Handoff(id,true);a.outcome="unverified";a.verification="unknown";a.reason="effect_unknown";return a;},false);
        // Native incomplete scans publish counts but cannot claim a Ready verdict.
        Case("handoff-effect-unknown",HandoffScript,"completed",id=>{var a=Handoff(id,false);a.outcome="unverified";a.verification="unknown";a.reason="effect_unknown";a.handoff.missing=0;a.handoff.unreadable=1;return a;},true);
        Case("handoff-verified-unreadable",HandoffScript,"completed",id=>{var a=Handoff(id,false);a.handoff.missing=0;a.handoff.unreadable=1;return a;},false);
        Case("handoff-verified-changed",HandoffScript,"completed",id=>{var a=Handoff(id,false);a.handoff.missing=0;a.handoff.changed=1;return a;},false);
        Case("handoff-current-digest",HandoffScript,"completed",id=>{var a=Handoff(id,true);a.handoff.report_sha256=new string('a',64);return a;},true,"ready");
        Case("handoff-cancelled-unknown",HandoffScript,"cancelled",id=>Queue(id,"cancelled","unknown","cancelled_effect_unknown"),true);
        Case("composition-copy",CompositionScript,"completed",id=>Composition(id,false,"notepad"),true);
        Case("composition-chain",CompositionScript,"completed",id=>Composition(id,true,"winforms-background"),true);
        Case("composition-interrupted",CompositionScript,"interrupted",id=>Queue(id,"interrupted","unknown","interrupted"),true);
        Case("queue-unverified-legacy-receipt",HandoffScript,"completed",id=>Queue(id,"unverified","not_confirmed","process_exited"),true);
        Case("legacy-two-line",HandoffScript,"completed",null,true);
        CacheCase();
        Console.WriteLine("PASS: "+checks+" retained receipt assertions in "+cases+" owned inert history cases.");
    }
}
