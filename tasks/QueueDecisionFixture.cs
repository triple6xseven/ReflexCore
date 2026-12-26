using System;
using System.IO;
using System.Threading;
using ReflexCore.Bridge;

// All jobs and decisions belong to a disposable store. No worker is launched.
public static class QueueDecisionFixture
{
    static void Check(bool value,string label){if(!value)throw new Exception(label);}

    // Hold on a separate thread: a Mutex is reentrant on the caller's thread.
    // The test body runs on the caller so the WinForms tray stays on its owner.
    public static void WhileBusy(string id,Action body)
    {
        if(!QueueStore.ValidId(id))throw new ArgumentException("Expected a fixture ID");
        WhileMutexHeld(@"Local\ReflexCoreQueueDecision-"+id,body);
    }
    static void WhileMutexHeld(string name,Action body)
    {
        using(var ready=new ManualResetEvent(false))
        using(var release=new ManualResetEvent(false)){
            Exception error=null;
            var thread=new Thread(delegate(){
                try{
                    using(var mutex=new Mutex(false,name)){
                        if(!mutex.WaitOne(5000))throw new Exception("Fixture lock unavailable");
                        try{
                            ready.Set();
                            if(!release.WaitOne(10000))throw new Exception("Fixture barrier timed out");
                        }finally{mutex.ReleaseMutex();}
                    }
                }catch(Exception e){error=e;ready.Set();}
            });
            thread.IsBackground=true;
            thread.Start();
            try{
                if(!ready.WaitOne(6000) || error!=null)throw new Exception("Fixture did not own the lock",error);
                body();
            }finally{release.Set();thread.Join();}
            if(error!=null)throw new Exception("Fixture barrier failed",error);
        }
    }

    public static void Run(string root)
    {
        var store=new QueueStore(root);
        var tasks=Path.Combine(root,"tasks");
        Directory.CreateDirectory(tasks);
        File.WriteAllText(Path.Combine(tasks,"noop.ps1"),"");
        File.WriteAllText(Path.Combine(tasks,"verify-handoff.ps1"),"");
        var id=store.Submit("noop",false);
        var other=store.Submit("noop",false);
        WhileBusy(id,delegate{
            Check(store.DecideRequest(id,"cancel")==QueueDecision.Busy,"contended stop labelled as changed");
            Check(store.DecideRequest(id,"approve")==QueueDecision.Busy,"contended approval labelled as changed");
            Check(store.DecideRequest(other,"cancel")==QueueDecision.Applied,"unrelated decision blocked");
        });
        Check(!File.Exists(store.Marker(id,"cancel")) && !File.Exists(store.Marker(id,"approve")),"busy wrote a marker");
        Check(store.DecideRequest(id,"cancel")==QueueDecision.Applied,"explicit same-ID retry failed");
        Check(store.DecideRequest(id,"approve")==QueueDecision.Ineligible && !File.Exists(store.Marker(id,"approve")),
            "a recorded Stop was followed by a fresh generic approval");
        store.CancelPending();
        Check(store.DecideRequest(id,"cancel")==QueueDecision.Ineligible,"retired job classified as busy");
        var source=Path.Combine(root,"owned.txt");
        File.WriteAllText(source,"fixture");
        var handoff=store.SubmitFolderCheck(new FolderResultLink{folder=root,checklist=source,
            report=Path.Combine(root,"report.txt")},false);
        var review=store.ReviewHandoff(handoff);
        Check(review!=null,"missing review");
        WhileBusy(handoff,delegate{
            Check(store.DecideHandoff(handoff,review)==QueueDecision.Busy,"contended reviewed approval misclassified");
        });
        Check(!File.Exists(store.Marker(handoff,"approve")),"approval implicitly retried");
        Check(store.DecideRequest(handoff,"approve")==QueueDecision.Ineligible,"generic approval accepted a handoff");
        Check(store.DecideHandoff(handoff,review)==QueueDecision.Applied,"explicit reviewed approval refused");
        Check(store.DecideHandoff(handoff,review)==QueueDecision.Ineligible,"approval replay accepted");
    }
    public static void Recovery(string root)
    {
        string tasks=Path.Combine(root,"tasks");
        string bridge=Path.Combine(root,"data","bridge");
        string running=Path.Combine(bridge,"running");
        string history=Path.Combine(bridge,"queue-history");
        Directory.CreateDirectory(tasks);
        Directory.CreateDirectory(running);
        Directory.CreateDirectory(history);
        File.WriteAllText(Path.Combine(tasks,"noop.ps1"),"");
        var store=new QueueStore(root);
        var id=store.Submit("noop",true);
        string claim=Path.Combine(running,id+".job"), terminal=Path.Combine(history,id+".interrupted");
        Check(store.Request(id,"approve"),"could not seed running approval");
        File.Move(Path.Combine(bridge,"pending",id+".job"),claim);
        string sidecar=Path.ChangeExtension(claim,"receipt.json");
        File.WriteAllText(sidecar,"fixture worker evidence");
        string oldApproval=store.Submit("noop",false);
        Check(store.Request(oldApproval,"approve"),"could not seed old review");
        WhileMutexHeld(@"Local\ReflexCoreQueuedDesktop",delegate{
            store.Recover();
            Check(File.Exists(claim) && File.Exists(sidecar) && !File.Exists(terminal),"live worker was retired");
            Check(File.Exists(store.Marker(id,"cancel")),"surviving worker got no scoped stop");
            Check(File.Exists(store.Marker(id,"approve")),"in-use review was discarded");
            Check(!File.Exists(store.Marker(oldApproval,"approve")),"obsolete review stayed authorized");
            Check(store.HasDeferredRecovery && !store.RetryDeferredRecovery(null),"scheduler allowed a new claim while the old worker owned the lane");
        });

        var fresh=store.Submit("noop",false);
        Check(store.Request(fresh,"approve"),"fresh review was refused");
        // Force terminal publication failure even after the worker leaves.
        Directory.CreateDirectory(terminal);
        Check(store.RetryDeferredRecovery(null) && store.HasDeferredRecovery,
            "a stopped, publication-blocked claim prevented unrelated jobs");
        Check(File.Exists(claim) && File.Exists(sidecar) && File.Exists(store.Marker(id,"cancel")),
            "failed publication discarded claim/stop/evidence");
        Check(File.Exists(store.Marker(fresh,"approve")),"retry cancelled fresh review");
        Directory.Delete(terminal);
        Check(store.RetryDeferredRecovery(null) && !store.HasDeferredRecovery,"orphan recovery did not retry");
        Check(File.Exists(terminal) && !File.Exists(claim) && !File.Exists(sidecar) &&
            !File.Exists(store.Marker(id,"cancel")) && !File.Exists(store.Marker(id,"approve")),"interrupted publication did not retire claim");
        Check(File.Exists(store.Marker(fresh,"approve")),"successful recovery revoked fresh review");

        // A live decision on a second orphan also defers that one ID, without
        // letting the recovery overwrite a publication boundary in use.
        var second=store.Submit("noop",true);
        string claim2=Path.Combine(running,second+".job");
        File.Move(Path.Combine(bridge,"pending",second+".job"),claim2);
        WhileBusy(second,delegate{
            store.Recover();
            Check(File.Exists(claim2) && store.HasDeferredRecovery,"recovery bypassed the task's decision lock");
        });
        Check(store.RetryDeferredRecovery(null) && !store.HasDeferredRecovery &&
            File.Exists(Path.Combine(history,second+".interrupted")),"decision-blocked orphan was not recovered");
    }

    public static void Unstarted(string root)
    {
        string tasks=Path.Combine(root,"tasks");
        string bridge=Path.Combine(root,"data","bridge");
        string running=Path.Combine(bridge,"running");
        string history=Path.Combine(bridge,"queue-history");
        Directory.CreateDirectory(tasks);
        Directory.CreateDirectory(running);
        Directory.CreateDirectory(history);
        File.WriteAllText(Path.Combine(tasks,"noop.ps1"),"");
        var store=new QueueStore(root);
        var id=store.Submit("noop",true);
        string claim=Path.Combine(running,id+".job"), failure=Path.Combine(history,id+".failed");
        File.Move(Path.Combine(bridge,"pending",id+".job"),claim);
        WhileBusy(id,delegate{
            Check(store.FinishUnstarted(claim)==null && File.Exists(claim),"launch failure bypassed decision lock");
        });
        Directory.CreateDirectory(failure);
        Check(store.FinishUnstarted(claim)==null && File.Exists(claim),"failed publication forgot the unstarted claim");
        Check(store.Request(id,"cancel"),"late Stop to unstarted claim refused");
        Check(store.FinishUnstarted(claim)=="cancelled" && !File.Exists(claim) &&
            File.Exists(Path.Combine(history,id+".cancelled")),"late Stop lost to failure retry");
        Check(store.FinishUnstarted(claim)=="cancelled","retry could not reconcile the published terminal state");
    }

}
