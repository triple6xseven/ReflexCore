// Cross-wave contract: durable submission identity, exact retained evidence,
// and split-runtime authority. All records below are synthetic owned fixtures.
// No worker, Studio process, game, desktop input or real report is executed.
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Web.Script.Serialization;
using ReflexCore.Bridge;

static class CombinedMcpEvidenceFixture
{
    static readonly JavaScriptSerializer Json=new JavaScriptSerializer();
    const string Method="submit_saved_handoff", Script="verify-handoff.ps1";
    static string root;
    static int checks;
    static void Check(bool value,string label){ checks++; if(!value)throw new InvalidOperationException(label); }
    static void Equal(object expected,object actual,string label){ Check(System.Object.Equals(expected,actual),label+": expected "+expected+", observed "+actual); }
    static string NewRoot(string name){ string path=Path.Combine(root,name); if(Directory.Exists(path))throw new IOException("Fixture must be new"); Directory.CreateDirectory(path); return path; }
    static string Bridge(string path){return Path.Combine(path,"data","bridge");}
    static string Ledger(string path){return Path.Combine(path,"data","private","mcp-submissions");}
    static string Job(string path,string id){return Path.Combine(Bridge(path),"pending",id+".job");}
    static string History(string path,string id,string state){return Path.Combine(Bridge(path),"queue-history",id+"."+state);}
    static int Count(string path,string pattern){return Directory.Exists(path)?Directory.GetFiles(path,pattern).Length:0;}
    static object Field(Dictionary<string,object> packet,string key){object value;return packet.TryGetValue(key,out value)?value:null;}
    static Dictionary<string,object> Object(object value){return (Dictionary<string,object>)value;}
    static Dictionary<string,object> TaskArgs(string taskId){return new Dictionary<string,object>{{"task_id",taskId}};}

    static object Server(string path,bool split=false)
    {
        var ctor=typeof(McpServer).GetConstructors(BindingFlags.Instance|BindingFlags.NonPublic).Single();
        return ctor.Invoke(new object[]{path,null,false,null,split,null});
    }
    static Dictionary<string,object> Call(object server,string method,Dictionary<string,object> args)
    {
        var invoke=typeof(McpServer).GetMethod("Call",BindingFlags.Instance|BindingFlags.NonPublic);
        var value=invoke.Invoke(server,new object[]{method,args});
        return Object(Json.DeserializeObject(Json.Serialize(value)));
    }
    static void Denied(object server,string method,Dictionary<string,object> args,string label,string expectedMessage=null)
    {
        try{Call(server,method,args);}
        catch(TargetInvocationException ex){
            var cause=ex.GetBaseException();
            Check(cause is ArgumentException,label+": wrong exception");
            if(expectedMessage!=null)Check(cause.Message.Contains(expectedMessage),label+": wrong guard");
            return;
        }
        Check(false,label+": accepted");
    }
    static void Status(object server,Dictionary<string,object> args,string id,string state,string next)
    {
        var value=Call(server,Method,args);
        Equal(3,value.Count,"submission response changed shape");
        Equal(id,Field(value,"task_id"),"reservation changed task ID");
        Equal(state,Field(value,"state"),"reservation state");
        Equal(next,Field(value,"next_action"),"reservation next action");
    }
    static TaskReceipt Receipt(string id,bool ready)
    {
        return new TaskReceipt{schema="reflexcore.task.receipt.v1",task_id=id,run_id=id,stage="handoff",
            outcome="verified",verification="verified",reason="disk_readback",metrics=new HandoffMetrics{model_calls=0},
            handoff=new HandoffSummary{ready=ready,present=1,missing=ready?0:1,report_sha256=new string('b',64)}};
    }
    sealed class Bound
    {
        internal string Path,TaskId,Claim;
        internal byte[] ClaimBytes;
        internal Dictionary<string,object> Args;
    }
    static Bound Bind(string name)
    {
        string path=NewRoot(name);
        Directory.CreateDirectory(Path.Combine(path,"tasks"));
        Directory.CreateDirectory(Path.Combine(path,"folder"));
        File.WriteAllText(Path.Combine(path,"tasks",Script),"throw 'Combined fixture must not run a worker'");
        File.WriteAllText(Path.Combine(path,"checklist.json"),"{}");
        // Deliberately leave project/preset registries absent. The exact
        // fingerprint is reserved via the real durable API before publication.
        // A replay cannot resolve these mutable inputs or dispatch again.
        string requestId=Guid.NewGuid().ToString("N");
        var args=new Dictionary<string,object>{{"project","not-enrolled"},{"preset","not-configured"},{"submission_id",requestId}};
        var fingerprint=typeof(McpServer).GetMethod("SubmissionFingerprint",BindingFlags.Static|BindingFlags.NonPublic);
        var hash=(string)fingerprint.Invoke(null,new object[]{Method,args});
        var queue=new QueueStore(path);
        var link=new FolderResultLink{folder=Path.Combine(path,"folder"),checklist=Path.Combine(path,"checklist.json"),report=Path.Combine(path,"report.json")};
        var result=queue.SubmitMcpOnce(requestId,hash,reserved=>queue.SubmitFolderCheck(link,false,reserved));
        Check(!result.Replayed && QueueStore.ValidId(result.TaskId),"initial synthetic reservation failed");
        Equal(1,Count(Path.Combine(Bridge(path),"pending"),"*.job"),"initial review count");
        Equal("REVIEW",File.ReadAllLines(Job(path,result.TaskId))[0],"review boundary bypassed");
        string claim=Path.Combine(Ledger(path),requestId+".claim");
        Check(File.Exists(claim),"reservation claim missing");
        var bound=new Bound{Path=path,TaskId=result.TaskId,Claim=claim,ClaimBytes=File.ReadAllBytes(claim),Args=args};
        Status(Server(path),args,result.TaskId,"pending_approval","approve_in_studio");
        Equal(1,Count(Path.Combine(Bridge(path),"pending"),"*.job"),"pending replay duplicated review");
        return bound;
    }
    static string Terminal(Bound b,string state,TaskReceipt receipt)
    {
        // Only this fixture's manifest is replaced. This fabricates a retained
        // record to test the parser, not a worker effect or new verification.
        File.Delete(Job(b.Path,b.TaskId));
        string path=History(b.Path,b.TaskId,state);
        Directory.CreateDirectory(Path.GetDirectoryName(path));
        File.WriteAllLines(path,receipt==null?new[]{"REVIEW",Script}:new[]{"REVIEW",Script,Json.Serialize(receipt)});
        return path;
    }
    static void NoNewJob(Bound b,string label)
    {
        Check(b.ClaimBytes.SequenceEqual(File.ReadAllBytes(b.Claim)),label+": claim changed");
        Equal(1,Count(Ledger(b.Path),"*.claim"),label+": extra reservation");
        Equal(0,Count(Ledger(b.Path),"*.stage"),label+": incomplete new stage");
        Equal(0,Count(Path.Combine(Bridge(b.Path),"pending"),"*.job"),label+": review duplicated");
        Equal(0,Count(Path.Combine(Bridge(b.Path),"running"),"*.job"),label+": worker started");
        Equal(0,Count(Path.Combine(Bridge(b.Path),"queue-requests"),"*.*"),label+": approval/cancel marker written");
        Check(!File.Exists(Path.Combine(b.Path,"report.json")),label+": unexpected report effect");
    }
    static void TerminalRead(Bound b,string path,string state,string verdict,string outcome)
    {
        var bytes=File.ReadAllBytes(path);
        var server=Server(b.Path);
        Status(server,b.Args,b.TaskId,state,"review_result");
        var task=Call(server,"get_task_result",TaskArgs(b.TaskId));
        Equal(b.TaskId,Field(task,"task_id"),"exact result identity");
        Equal(state,Field(task,"state"),"exact terminal state");
        Equal(verdict,Field(task,"folder_verdict"),"folder verdict");
        if(outcome==null)Check(Field(task,"receipt")==null,"old two-line record became evidence");
        else{
            var receipt=Object(Field(task,"receipt"));
            Equal(b.TaskId,Field(receipt,"task_id"),"retained receipt task identity");
            Equal(outcome,Field(receipt,"outcome"),"retained receipt outcome");
            Equal("verified",Field(receipt,"verification"),"verified effect lost");
            var summary=Object(Field(receipt,"handoff"));
            Equal(1,Field(summary,"present"),"verified count lost");
            Check(Field(summary,"report_sha256")==null,"private report fingerprint escaped");
        }
        var cancel=Call(server,"cancel_task",TaskArgs(b.TaskId));
        Equal(false,Field(cancel,"cancellation_requested"),"terminal task accepted cancellation");
        Check(bytes.SequenceEqual(File.ReadAllBytes(path)),"MCP changed retained evidence");
        NoNewJob(b,state);
    }
    static void InvalidRead(Bound b,string path,string label)
    {
        var bytes=File.ReadAllBytes(path);
        var server=Server(b.Path);
        Status(server,b.Args,b.TaskId,"unknown","check_in_studio");
        Denied(server,"get_task_result",TaskArgs(b.TaskId),label+": exact-read invalid receipt");
        Denied(server,"cancel_task",TaskArgs(b.TaskId),label+": cancel invalid receipt");
        Check(bytes.SequenceEqual(File.ReadAllBytes(path)),label+": evidence was modified");
        NoNewJob(b,label);
    }
    static void Run()
    {
        var ready=Bind("valid-ready");
        string path=Terminal(ready,"completed",Receipt(ready.TaskId,true));
        TerminalRead(ready,path,"completed","ready","verified");
        // Inconsistent retained counts and foreign run IDs cannot make a
        // live reservation dispatchable again, or imply a verified result.
        var malformed=Receipt(ready.TaskId,true); malformed.handoff.present=0;
        File.WriteAllLines(path,new[]{"REVIEW",Script,Json.Serialize(malformed)});
        InvalidRead(ready,path,"malformed summary");
        var foreign=Receipt(ready.TaskId,true); foreign.run_id=new string('c',32);
        File.WriteAllLines(path,new[]{"REVIEW",Script,Json.Serialize(foreign)});
        InvalidRead(ready,path,"foreign run identity");
        var wrongState=Receipt(ready.TaskId,true);wrongState.outcome="cancelled";wrongState.reason="cancelled_effect_verified";
        File.WriteAllLines(path,new[]{"REVIEW",Script,Json.Serialize(wrongState)});
        InvalidRead(ready,path,"wrong terminal outcome");
        File.Delete(path);
        var missing=Server(ready.Path);
        Status(missing,ready.Args,ready.TaskId,"unknown","check_in_studio");
        Denied(missing,"get_task_result",TaskArgs(ready.TaskId),"pruned receipt read");
        Denied(missing,"cancel_task",TaskArgs(ready.TaskId),"pruned receipt cancel");
        NoNewJob(ready,"pruned receipt");

        var negative=Bind("valid-needs-attention");
        TerminalRead(negative,Terminal(negative,"completed",Receipt(negative.TaskId,false)),"completed","needs_attention","verified");
        var stopped=Bind("cancelled-verified-effect");
        var observed=Receipt(stopped.TaskId,true);observed.outcome="cancelled";observed.reason="cancelled_effect_verified";
        TerminalRead(stopped,Terminal(stopped,"cancelled",observed),"cancelled",null,"cancelled");
        var old=Bind("historical-two-line");
        TerminalRead(old,Terminal(old,"completed",null),"completed",null,null);

        // A split runtime must not claim even an otherwise valid logical
        // composition identity, because the direct tool remains forbidden.
        string split=NewRoot("split-runtime");
        var compose=new Dictionary<string,object>{{"project","demo"},{"goal","editor.derive_copy"},{"editor","notepad"},
            {"destination","copy.txt"},{"suffix","inert"},{"submission_id",Guid.NewGuid().ToString("N")}};
        Denied(Server(split,true),"submit_composition",compose,"split composition identity","matching Studio queue");
        Check(!Directory.Exists(Ledger(split)),"split composition created a reservation ledger");
        Equal(0,Count(Path.Combine(Bridge(split),"pending"),"*.job"),"split composition queued a review");
    }
    static void Main(string[] args)
    {
        if(args.Length!=1)throw new ArgumentException("Use an owned fixture directory");
        root=Path.GetFullPath(args[0]);
        if(!File.Exists(Path.Combine(root,"fixture.owned")))throw new InvalidOperationException("Use an owned fixture directory");
        Run();
        Console.WriteLine("PASS: "+checks+" combined submission/retained-evidence and split-runtime checks. No worker effects.");
    }
}
