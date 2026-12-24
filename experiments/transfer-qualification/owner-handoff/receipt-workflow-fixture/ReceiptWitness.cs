using System;
using System.IO;
using System.Linq;
using System.Web.Script.Serialization;
using ReflexCore.Bridge;

static class ReceiptWitness {
    static int sequence=0;
    static int passed=0, failed=0;
    static string id(){return "20261224000000000-"+(++sequence).ToString("x32");}
    static void Check(bool condition,string label){
        if(!condition)throw new Exception(label);
    }
    static void Test(string label,Action action){
        try{action();++passed;Console.WriteLine("PASS "+label);}
        catch(Exception ex){++failed;Console.WriteLine("FAIL "+label+": "+ex.Message);}
    }
    static TaskReceipt Handoff(string id,int present,int missing,int mismatched,int unreadable,int changed,bool verified){
        int total=present+missing+mismatched+unreadable+changed;
        return new TaskReceipt{
            schema="reflexcore.task.receipt.v1",task_id=id,run_id=id,stage="handoff",
            outcome=verified?"verified":"unverified",verification=verified?"verified":"unknown",
            reason=verified?"disk_readback":"effect_unknown",
            metrics=new HandoffMetrics{model_calls=0},
            handoff=new HandoffSummary{ready=present==total,present=present,missing=missing,mismatched=mismatched,
              unreadable=unreadable,changed=changed}
        };
    }
    static TaskReceipt Notepad(string id){
        string run="11111111111111111111111111111111";
        return new TaskReceipt{
          schema="reflexcore.task.receipt.v1",task_id=id,run_id=run,stage="notepad",
          outcome="verified",verification="verified",reason="disk_readback",
          skill=new SkillEvidence{schema="reflexcore.skill.evidence.v1",run_id=run,skill_id="artifact.verify_saved_text",
           skill_version=1,adapter="notepad",adapter_version=1,verifier_version=1,outcome="verified",readback_us=5}
        };
    }
    static TaskReceipt ReadTerminal(QueueStore store,string id){
        var row=store.ExactTask(id);
        return row==null?null:row.Receipt;
    }
    static string Claim(string root,string id,string script,TaskReceipt receipt){
        string path=Path.Combine(root,"data","bridge","running",id+".job");
        File.WriteAllText(path,"RUN\n"+script);
        File.WriteAllText(Path.ChangeExtension(path,"receipt.json"),new JavaScriptSerializer().Serialize(receipt));
        return path;
    }
    static void History(string root,string id,string script,string terminal,TaskReceipt receipt){
        string path=Path.Combine(root,"data","bridge","queue-history",id+"."+terminal);
        File.WriteAllText(path,"RUN\n"+script+(receipt==null?"":"\n"+new JavaScriptSerializer().Serialize(receipt)));
    }
    static QueueEntry Row(QueueStore store,string id){return store.Snapshot().Single(r=>r.Id==id);}
    static void WorkerCase(QueueStore store,string root,string label,Func<string,TaskReceipt> evidence,int exit,bool stopping,bool expectVerified,
                           string expectedState,string expectedOutcome,string expectedVerification){
        Test(label,()=>{
          string task=id();var path=Claim(root,task,"verify-handoff.ps1",evidence(task));bool verified;
          string state=store.FinishWorker(path,null,exit,stopping,false,out verified);
          var receipt=ReadTerminal(store,task);
          Console.WriteLine("  state="+state+" confirmed="+verified+" outcome="+(receipt==null?"<null>":receipt.outcome)
              +" verification="+(receipt==null?"<null>":receipt.verification));
          Check(verified==expectVerified,"unexpected supervisor verification");
          Check(state==expectedState,"unexpected terminal state");
          Check(receipt!=null && receipt.outcome==expectedOutcome && receipt.verification==expectedVerification,
              "unexpected terminal receipt");
        });
    }
    static int Main(string[] args){
       string root=args[0];
       foreach(var name in new[]{"running","pending","queue-history","queue-requests"})
          Directory.CreateDirectory(Path.Combine(root,"data","bridge",name));
       var store=new QueueStore(root);
       WorkerCase(store,root,"verified receipt must not include unreadable finding",i=>Handoff(i,1,0,0,1,0,true),0,false,false,"completed","unverified","not_confirmed");
       WorkerCase(store,root,"verified receipt must not include changed finding",i=>Handoff(i,1,0,0,0,1,true),0,false,false,"completed","unverified","not_confirmed");
       WorkerCase(store,root,"verified missing finding retained as negative result",i=>Handoff(i,0,1,0,0,0,true),0,false,true,"completed","verified","verified");
       WorkerCase(store,root,"verified mismatch retained as negative result",i=>Handoff(i,1,0,1,0,0,true),0,false,true,"completed","verified","verified");
       WorkerCase(store,root,"unverified incomplete report remains unknown",i=>Handoff(i,1,0,0,1,0,false),1,false,false,"completed","unverified","unknown");
       WorkerCase(store,root,"verified ready retained",i=>Handoff(i,2,0,0,0,0,true),0,false,true,"completed","verified","verified");
       WorkerCase(store,root,"cancelled but verified effect retained",i=>Handoff(i,2,0,0,0,0,true),0,true,false,"cancelled","cancelled","verified");
       Test("handoff history must not import a Notepad receipt",()=>{
          string task=id();History(root,task,"verify-handoff.ps1","completed",Notepad(task));
          var exact=store.ExactTask(task);var row=Row(store,task);
          Console.WriteLine("  exact="+(exact==null?"unavailable":exact.Task+"/"+exact.Receipt.stage)+" snapshot-skill="+(row.Receipt==null?"<none>":row.Receipt.skill.adapter));
          Check(exact==null && row.Receipt==null,"foreign skill counted as verified handoff");
       });
       Test("Notepad matching retained receipt remains readable",()=>{
          string task=id();History(root,task,"notepad-save.ps1","completed",Notepad(task));
          Check(store.ExactTask(task).Receipt.skill.adapter=="notepad" && Row(store,task).Receipt.skill.adapter=="notepad","valid saved-text evidence lost");
       });
       Test("retained verified Handoff must not claim unknown changed findings",()=>{
          string task=id();History(root,task,"verify-handoff.ps1","completed",Handoff(task,1,0,0,0,1,true));
          Check(store.ExactTask(task)==null && Row(store,task).Receipt==null,"inconsistent retained summary trusted");
       });
       Test("legacy two-line terminal remains readable without verification",()=>{
          string task=id();History(root,task,"verify-handoff.ps1","completed",null);
          Check(store.ExactTask(task)!=null && store.ExactTask(task).Receipt==null && Row(store,task).Receipt==null,"legacy row not preserved");
       });
       Test("verified receipt in failed terminal is not a successful skill",()=>{
          string task=id();History(root,task,"notepad-save.ps1","failed",Notepad(task));
          Check(store.ExactTask(task)==null && Row(store,task).Receipt==null,"contradictory terminal state trusted");
       });
       Test("missing unreadable count cannot be coerced to zero",()=>{
          string task=id();var raw=new JavaScriptSerializer().DeserializeObject(new JavaScriptSerializer().Serialize(Handoff(task,1,0,0,0,0,true))) as System.Collections.Generic.IDictionary<string,object>;
          (raw["handoff"] as System.Collections.Generic.IDictionary<string,object>).Remove("unreadable");
          string path=Path.Combine(root,"data","bridge","running",task+".job");
          File.WriteAllText(path,"RUN\nverify-handoff.ps1");
          File.WriteAllText(Path.ChangeExtension(path,"receipt.json"),new JavaScriptSerializer().Serialize(raw));
          bool verified;
          store.FinishWorker(path,null,0,false,false,out verified);
          Check(!verified,"omitted unknown counter was treated as confirmed zero");
       });
       Test("numeric-string handoff counts cannot enter exact history",()=>{
          string task=id();var raw=new JavaScriptSerializer().DeserializeObject(new JavaScriptSerializer().Serialize(Handoff(task,1,0,0,0,0,true))) as System.Collections.Generic.IDictionary<string,object>;
          (raw["handoff"] as System.Collections.Generic.IDictionary<string,object>)["present"]="1";
          string path=Path.Combine(root,"data","bridge","queue-history",task+".completed");
          File.WriteAllText(path,"RUN\nverify-handoff.ps1\n"+new JavaScriptSerializer().Serialize(raw));
          Check(store.ExactTask(task)==null && Row(store,task).Receipt==null,"coerced receipt accepted");
       });
       Test("missing model_calls is not a trusted zero",()=>{
          string task=id();var raw=new JavaScriptSerializer().DeserializeObject(new JavaScriptSerializer().Serialize(Handoff(task,1,0,0,0,0,true))) as System.Collections.Generic.IDictionary<string,object>;
          (raw["metrics"] as System.Collections.Generic.IDictionary<string,object>).Remove("model_calls");
          string path=Path.Combine(root,"data","bridge","running",task+".job");
          File.WriteAllText(path,"RUN\nverify-handoff.ps1");
          File.WriteAllText(Path.ChangeExtension(path,"receipt.json"),new JavaScriptSerializer().Serialize(raw));
          bool verified;
          store.FinishWorker(path,null,0,false,false,out verified);
          Check(!verified,"missing model count was trusted as zero");
       });
       Test("historical ready handoff with no digest remains readable",()=>{
          string task=id();History(root,task,"verify-handoff.ps1","completed",Handoff(task,1,0,0,0,0,true));
          Check(store.ExactTask(task).Receipt.handoff.ready && Row(store,task).Receipt.handoff.ready,"legacy summary lost");
       });
       Console.WriteLine("SUMMARY passed="+passed+" failed="+failed);return failed==0?0:1;
    }
}
