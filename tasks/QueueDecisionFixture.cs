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
        using(var ready=new ManualResetEvent(false))
        using(var release=new ManualResetEvent(false)){
            Exception error=null;
            var thread=new Thread(delegate(){
                try{
                    using(var mutex=new Mutex(false,@"Local\ReflexCoreQueueDecision-"+id)){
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
}
