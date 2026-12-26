using System;
using System.IO;
using System.Linq;
using System.Web.Script.Serialization;
using ReflexCore.Bridge;

// Exercise Studio's actual Snapshot/DeleteHistory entry points on owned files;
// no tray, worker, approvals or desktop input.
public static class QueueProjectionFixture
{
    static void Check(bool value,string label){if(!value)throw new Exception(label);}
    static string Id(int n){return "20260101000000000-"+n.ToString("x32");}

    public static void Run(string root)
    {
        string history=Path.Combine(root,"data","bridge","queue-history");
        Directory.CreateDirectory(history);
        var store=new QueueStore(root);
        var id=Id(1);
        var receipt=new TaskReceipt{schema="reflexcore.task.receipt.v1",task_id=id,run_id=id,stage="handoff",
            outcome="verified",verification="verified",reason="disk_readback",
            handoff=new HandoffSummary{ready=true,present=1},metrics=new HandoffMetrics{readback_us=17}};
        var path=Path.Combine(history,id+".completed");
        File.WriteAllLines(path,new[]{"REVIEW","verify-handoff.ps1",new JavaScriptSerializer().Serialize(receipt)});
        var first=store.Snapshot().Single();
        Check(first.SubmissionMode=="REVIEW" && first.Receipt.handoff.ready && first.Verification=="verified","cold history changed");
        first.Receipt.handoff.present=99;
        first.Receipt.metrics.readback_us=99;
        first.Receipt.verification="unknown";
        var warm=store.Snapshot().Single();
        Check(warm.SubmissionMode=="REVIEW" && warm.Receipt.handoff.present==1 &&
            warm.Receipt.metrics.readback_us==17 && warm.Receipt.verification=="verified","borrowed mutable receipt or warm mode");
        // Another process may delete history while this view stays open.
        File.Delete(path);
        string other=Path.Combine(history,id+".failed");
        File.WriteAllLines(other,new[]{"RUN","notepad-save.ps1"});
        var legacy=store.Snapshot().Single();
        Check(legacy.SubmissionMode=="RUN" && legacy.Task=="notepad" && legacy.State=="failed" &&
            legacy.Receipt==null && legacy.Verification=="not_confirmed","old terminal state survived external replacement");
        File.WriteAllText(other,new string('X',2049));
        var oversized=store.Snapshot().Single();
        Check(oversized.Task=="local" && oversized.Receipt==null,"oversized terminal kept old evidence");
        File.WriteAllLines(other,new[]{"REVIEW","verify-handoff.ps1"});
        Check(store.Snapshot().Single().SubmissionMode=="REVIEW","valid header did not recover");
        Check(store.DeleteHistory(id,"failed") && store.Snapshot().Count==0,"explicit retirement failed");
        File.WriteAllLines(path,new[]{"RUN","agent-demo.ps1"});
        Check(store.Snapshot().Single().Task=="uia" && store.Snapshot().Single().Receipt==null,"deleted receipt resurfaced");
        for(int i=2;i<=101;i++)
            File.WriteAllLines(Path.Combine(history,Id(i)+".completed"),new[]{"REVIEW","verify-handoff.ps1"});
        File.SetLastWriteTimeUtc(path,DateTime.UtcNow.AddDays(-2));
        var visible=store.Snapshot();
        Check(visible.Count==100 && !visible.Any(row=>row.Id==id),"history projection exceeded its bound");
        Check(visible.All(row=>row.SubmissionMode=="REVIEW" && row.Receipt==null),"legacy headers were lost");
    }
}
