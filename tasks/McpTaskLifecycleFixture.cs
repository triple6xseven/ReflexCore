// Owned queue manifests and synthetic receipts only. No worker/Studio/input is started.
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Web.Script.Serialization;
using ReflexCore.Bridge;

public static class McpTaskLifecycleFixture
{
    static readonly JavaScriptSerializer Json=new JavaScriptSerializer();
    static readonly string[] LifecycleFields={"workflow_kind","approval_state","cancellation_state","receipt_state"};
    static string root;
    static int checks;
    static void Check(bool value,string label){checks++;if(!value)throw new InvalidOperationException(label);}
    static void Equal(object expected,object actual,string label){Check(Object.Equals(expected,actual),label+": expected "+expected+", observed "+actual);}
    static Dictionary<string,object> Dict(object value){return (Dictionary<string,object>)value;}
    static object Field(Dictionary<string,object> row,string key){object result;return row.TryGetValue(key,out result)?result:null;}
    static bool IsError(Dictionary<string,object> row){return Object.Equals(Field(row,"isError"),true);}
    static Dictionary<string,object> Obj(params object[] entries)
    {
        var row=new Dictionary<string,object>();
        for(int i=0;i<entries.Length;i+=2)row.Add((string)entries[i],entries[i+1]);
        return row;
    }
    static string Id(){return "20260101000000000-"+Guid.NewGuid().ToString("N");}
    static void Begin(string scratch)
    {
        root=Path.GetFullPath(scratch);
        if(!File.Exists(Path.Combine(root,"fixture.owned")))throw new InvalidOperationException("Use an owned fixture");
        checks=0;
    }
    static string NewRoot(string name)
    {
        string p=Path.Combine(root,name);
        foreach(string dir in new[]{"data/settings","data/bridge/pending","data/bridge/running","data/bridge/queue-history","tasks","folder"})
            Directory.CreateDirectory(Path.Combine(p,dir));
        File.WriteAllText(Path.Combine(p,"data","settings","mcp.enabled"),"on");
        File.WriteAllText(Path.Combine(p,"checklist.json"),"{}");
        foreach(string script in new[]{"verify-handoff.ps1","compose-text.ps1","notepad-save.ps1"})
            File.WriteAllText(Path.Combine(p,"tasks",script),"throw 'Inert lifecycle fixture never runs a worker'");
        return p;
    }
    static string Pending(string p,string id){return Path.Combine(p,"data","bridge","pending",id+".job");}
    static string Running(string p,string id){return Path.Combine(p,"data","bridge","running",id+".job");}
    static string History(string p,string id,string state){return Path.Combine(p,"data","bridge","queue-history",id+"."+state);}
    static FolderResultLink Link(string p){return new FolderResultLink{folder=Path.Combine(p,"folder"),checklist=Path.Combine(p,"checklist.json"),report=Path.Combine(p,"report.json")};}
    static string Review(QueueStore q,string p){return q.SubmitFolderCheck(Link(p),false);}
    static bool Marker(QueueStore q,string id,string name){return File.Exists(q.Marker(id,name));}
    static void NoEffects(string p)
    {
        Check(!File.Exists(Path.Combine(p,"report.json")) && !File.Exists(Path.Combine(p,"copy.txt")),
            "Unexpected worker output");
    }

    // Exercise the real exact MCP request parser/envelope, using owned in-memory
    // stdio. This also exercises the normal MCP enable marker and strict arguments.
    static Dictionary<int,Dictionary<string,object>> Run(string p,bool developer,params Dictionary<string,object>[] commands)
    {
        var lines=new List<string>();
        lines.Add(Json.Serialize(Obj("jsonrpc","2.0","id",1,"method","initialize","params",Obj("protocolVersion","2025-06-18"))));
        lines.Add(Json.Serialize(Obj("jsonrpc","2.0","method","notifications/initialized")));
        for(int i=0;i<commands.Length;i++){
            commands[i]["jsonrpc"]="2.0";commands[i]["id"]=i+2;lines.Add(Json.Serialize(commands[i]));
        }
        var previousIn=Console.In;var previousOut=Console.Out;var writer=new StringWriter();
        try{
            Console.SetIn(new StringReader(String.Join("\n",lines)+"\n"));
            Console.SetOut(writer);
            McpServer.Run(p,null,developer,null,false,null);
        }finally{Console.SetIn(previousIn);Console.SetOut(previousOut);}
        var replies=new Dictionary<int,Dictionary<string,object>>();
        using(var reader=new StringReader(writer.ToString()))
            for(string line;(line=reader.ReadLine())!=null;){
                if(line.Length==0)continue;
                var packet=Dict(Json.DeserializeObject(line));
                Check(!packet.ContainsKey("error"),"Unexpected RPC-level error");
                replies.Add((int)packet["id"],Dict(packet["result"]));
            }
        Equal(commands.Length+1,replies.Count,"MCP reply count");
        return replies;
    }
    static Dictionary<string,object> Tool(string name,Dictionary<string,object> args){return Obj("method","tools/call","params",Obj("name",name,"arguments",args));}
    static Dictionary<string,object> Task(string tool,string id){return Tool(tool,Obj("task_id",id));}
    static Dictionary<string,object> Call(string p,string tool,string id){return Run(p,false,Task(tool,id))[2];}
    static Dictionary<string,object> Result(Dictionary<string,object> response)
    {
        Check(!IsError(response),"Unexpected tool error");
        return Dict(response["structuredContent"]);
    }
    static Dictionary<string,object> Lifecycle(string p,string id,string kind,string state,string next,string approval,string cancellation,string receipt)
    {
        var row=Result(Call(p,"get_task_result",id));
        Equal(id,row["task_id"],"Exact task ID");
        Equal(state,row["state"],"MCP task state");
        Equal(next,row["next_action"],"MCP next action");
        Check(row.ContainsKey("receipt"),"Existing receipt field missing");
        var life=Dict(row["lifecycle"]);
        Check(life.Keys.OrderBy(x=>x,StringComparer.Ordinal).SequenceEqual(LifecycleFields.OrderBy(x=>x,StringComparer.Ordinal)),"Lifecycle field set changed");
        Equal(kind,life["workflow_kind"],"Lifecycle workflow");
        Equal(approval,life["approval_state"],"Lifecycle approval");
        Equal(cancellation,life["cancellation_state"],"Lifecycle cancellation");
        Equal(receipt,life["receipt_state"],"Lifecycle independent receipt");
        Equal(receipt=="absent",row["receipt"]==null,"Receipt absence");
        return row;
    }
    static void Project(QueueStore q,string id,string state,bool approved)
    {
        var exact=q.ExactTask(id);
        var snapshot=q.Snapshot().Single(row=>row.Id==id);
        Check(exact!=null,"Missing exact row");
        Equal(state,exact.State,"Exact queue state");
        Equal(state,snapshot.State,"Snapshot queue state");
        Equal(approved,exact.ApprovalRecorded,"Exact approval state");
        Equal(approved,snapshot.ApprovalRecorded,"Snapshot approval state");
    }
    static void RequestCancel(string p,QueueStore q,string id)
    {
        var result=Result(Call(p,"cancel_task",id));
        Equal(id,result["task_id"],"Cancel response identity");
        Equal(true,result["cancellation_requested"],"Cancel request not observed");
        Check(!result.ContainsKey("lifecycle") && Marker(q,id,"cancel"),"Cancel acknowledgement changed shape or lacks marker");
    }

    // Exact baseline reproduction, called only by local qualification harness.
    public static void ReproduceBaseline(string scratch)
    {
        Begin(scratch);string p=NewRoot("baseline");var q=new QueueStore(p);string id=Review(q,p);
        var bad=Run(p,false,Tool("cancel_task",Obj("task_id",id,"unexpected","field")))[2];
        Check(!IsError(bad) && Marker(q,id,"cancel"),"Baseline no longer accepts extra cancellation field");
        var result=Result(Call(p,"get_task_result",id));
        Check(Object.Equals(result["state"],"pending_approval") && Object.Equals(result["next_action"],"approve_in_studio"),
            "Baseline no longer misreports pending cancellation");
        Project(q,id,"pending",false);
        NoEffects(p);
        Console.WriteLine("RED: baseline accepts cancel_task extra fields and still prompts approval after an owned pending cancellation marker.");
    }

    static void PendingAndRunning(string p)
    {
        var q=new QueueStore(p);
        string first=Review(q,p), approved=Review(q,p), running=Review(q,p);
        Project(q,first,"pending",false);
        Lifecycle(p,first,"handoff","pending_approval","approve_in_studio","awaiting_operator","not_observed","absent");

        // Exactly one task_id is required before ANY read/marker write.
        var extra=Run(p,false,Tool("get_task_result",Obj("task_id",first,"unexpected","field")),
            Tool("cancel_task",Obj("task_id",first,"unexpected","field")),Tool("cancel_task",Obj("task_id",1)),Tool("cancel_task",Obj()));
        Check(new[]{2,3,4,5}.All(n=>IsError(extra[n])),"Malformed or extra args accepted");
        Check(!Marker(q,first,"cancel") && !Marker(q,first,"approve"),"Invalid request wrote decision marker");
        RequestCancel(p,q,first);
        Project(q,first,"stopping",false);
        Lifecycle(p,first,"handoff","stopping","wait_for_status","not_pending","requested","absent");
        Check(!q.ApproveHandoff(first,q.ReviewHandoff(first)),"Cancelled REVIEW accepted approval");

        Check(q.ApproveHandoff(approved,q.ReviewHandoff(approved)),"Synthetic explicit approval failed");
        Project(q,approved,"pending",true);
        Lifecycle(p,approved,"handoff","queued","wait_for_status","recorded","not_observed","absent");
        RequestCancel(p,q,approved);
        Check(Marker(q,approved,"approve"),"Projection changed existing approval marker");
        Project(q,approved,"stopping",false);
        Lifecycle(p,approved,"handoff","stopping","wait_for_status","not_pending","requested","absent");
        Check(!q.ApproveHandoff(approved,q.ReviewHandoff(approved)),"Cancelled approved row accepted another approval");

        Check(q.ApproveHandoff(running,q.ReviewHandoff(running)),"Running fixture approval failed");
        File.Move(Pending(p,running),Running(p,running)); // simulate persisted claim only; no worker
        Project(q,running,"running",false);
        Lifecycle(p,running,"handoff","running","wait_for_status","not_pending","not_observed","absent");
        RequestCancel(p,q,running);
        Project(q,running,"stopping",false);
        Lifecycle(p,running,"handoff","stopping","wait_for_status","not_pending","requested","absent");
        q.Finish(Pending(p,first),"cancelled");
        q.Finish(Pending(p,approved),"cancelled");
        q.Finish(Running(p,running),"cancelled");
        foreach(string id in new[]{first,approved,running}){
            Project(q,id,"cancelled",false);
            var row=Lifecycle(p,id,"handoff","cancelled","review_result","not_pending","confirmed","not_verified");
            Check(Field(row,"folder_verdict")==null,"Queue cancellation fabricated folder verdict");
            Equal(false,Result(Call(p,"cancel_task",id))["cancellation_requested"],"Terminal cancel accepted");
        }

        // A genuine RUN handoff has the existing exact digest publication.
        // RUN text alone or a corrupted digest must not be presented as approved.
        string run=q.SubmitFolderCheck(Link(p),true);
        Project(q,run,"pending",true);
        Lifecycle(p,run,"handoff","queued","wait_for_status","recorded","not_observed","absent");
        string approve=q.Marker(run,"approve");
        string digest=File.ReadAllText(approve);
        File.WriteAllText(approve,new string(digest[0]=='a'?'b':'a',64));
        Project(q,run,"pending",false);
        Lifecycle(p,run,"handoff","pending_approval","approve_in_studio","awaiting_operator","not_observed","absent");
        File.Delete(approve);
        Project(q,run,"pending",false);
        Lifecycle(p,run,"handoff","pending_approval","approve_in_studio","awaiting_operator","not_observed","absent");
        RequestCancel(p,q,run);
        Project(q,run,"stopping",false);
        Lifecycle(p,run,"handoff","stopping","wait_for_status","not_pending","requested","absent");

        // Synthetic composition manifest in the same inert store; exact type
        // classification must be independent of platform-specific editor paths.
        string compose;
        if(Path.DirectorySeparatorChar=='\\'){
            var input=new CompositionInput{version=1,goal="editor.derive_copy",editor="notepad",
                destination=Path.Combine(p,"copy.txt"),suffix=" fixture"};
            compose=q.SubmitComposition(input);
        }else{
            compose=Id();File.WriteAllLines(Pending(p,compose),new[]{"REVIEW","compose-text.ps1"});
        }
        Lifecycle(p,compose,"composition","pending_approval","approve_in_studio","awaiting_operator","not_observed","absent");
        if(Path.DirectorySeparatorChar=='\\'){
            Check(q.ApproveComposition(compose,q.ReviewComposition(compose)),"Composition fixture approval failed");
            Lifecycle(p,compose,"composition","queued","wait_for_status","recorded","not_observed","absent");
        }
        RequestCancel(p,q,compose);
        Project(q,compose,"stopping",false);
        Lifecycle(p,compose,"composition","stopping","wait_for_status","not_pending","requested","absent");
        q.Finish(Pending(p,compose),"cancelled");
        Lifecycle(p,compose,"composition","cancelled","review_result","not_pending","confirmed","not_verified");
        NoEffects(p);
    }

    static void BoundReplay(string p)
    {
        var q=new QueueStore(p);
        var args=Obj("submission_id",Guid.NewGuid().ToString("N"),"project","fixture","folder","folder","checklist","checklist.json","report","report.json");
        // Seed the real typed reservation using the exact logical-request
        // fingerprint. No path resolution or editor action is substituted.
        var fingerprint=typeof(McpServer).GetMethod("SubmissionFingerprint",BindingFlags.Static|BindingFlags.NonPublic);
        string digest=(string)fingerprint.Invoke(null,new object[]{"submit_handoff_check",args});
        var first=q.SubmitMcpOnce((string)args["submission_id"],digest,reserved=>q.SubmitFolderCheck(Link(p),false,reserved));
        RequestCancel(p,q,first.TaskId);
        var replay=Result(Run(p,false,Tool("submit_handoff_check",args))[2]);
        Equal(first.TaskId,replay["task_id"],"Bound replay task ID changed");
        Equal("stopping",replay["state"],"Bound replay offered approval despite cancel marker");
        Equal("wait_for_status",replay["next_action"],"Bound replay stop acknowledgement");
        Check(replay.Count==3 && !replay.ContainsKey("lifecycle"),"Submission result shape changed");
        Equal(1,Directory.GetFiles(Path.Combine(p,"data","bridge","pending"),"*.job").Length,"Bound replay added a job");
        NoEffects(p);
    }

    static TaskReceipt Handoff(string id,bool cancelled)
    {
        return new TaskReceipt{
            schema="reflexcore.task.receipt.v1",task_id=id,run_id=id,stage="handoff",
            outcome=cancelled?"cancelled":"verified",verification="verified",reason=cancelled?"cancelled_effect_verified":"disk_readback",
            metrics=new HandoffMetrics{model_calls=0},handoff=new HandoffSummary{ready=true,present=1}};
    }
    static void TerminalAndScope(string p)
    {
        var q=new QueueStore(p);
        string completed=Review(q,p);q.Finish(Pending(p,completed),"completed",Handoff(completed,false));
        var verified=Lifecycle(p,completed,"handoff","completed","review_result","not_pending","not_observed","verified");
        Equal("ready",verified["folder_verdict"],"Independent verified handoff verdict lost");
        string cancelled=Review(q,p);q.Finish(Pending(p,cancelled),"cancelled",Handoff(cancelled,true));
        var cancelledEffect=Lifecycle(p,cancelled,"handoff","cancelled","review_result","not_pending","confirmed","verified");
        Check(Field(cancelledEffect,"folder_verdict")==null,"Cancelled with verified effect became workflow success");
        Equal("cancelled_effect_verified",Dict(cancelledEffect["receipt"])["reason"],"Accepted cancelled effect evidence lost");
        foreach(string state in new[]{"failed","interrupted"}) {
            string id=Review(q,p);q.Finish(Pending(p,id),state);
            Lifecycle(p,id,"handoff",state,"review_result","not_pending","not_observed","not_verified");
        }
        string legacy=Id();File.WriteAllLines(History(p,legacy,"completed"),new[]{"REVIEW","verify-handoff.ps1"});
        Lifecycle(p,legacy,"handoff","completed","review_result","not_pending","not_observed","absent");
        string malformed=Id();
        File.WriteAllLines(History(p,malformed,"completed"),new[]{"REVIEW","verify-handoff.ps1","{broken}"});
        Check(IsError(Call(p,"get_task_result",malformed)),"Malformed history acquired lifecycle");

        // Retained editor result remains read-only and does not gain lifecycle.
        string editor=Id(),attempt=Guid.NewGuid().ToString("N");
        var proof=new TaskReceipt{schema="reflexcore.task.receipt.v1",task_id=editor,run_id=attempt,stage="notepad",
            outcome="verified",verification="verified",reason="disk_readback",
            skill=new SkillEvidence{schema="reflexcore.skill.evidence.v1",skill_id="artifact.verify_saved_text",skill_version=1,
            run_id=attempt,adapter="notepad",adapter_version=1,verifier_version=1,outcome="verified",readback_us=5}};
        File.WriteAllLines(History(p,editor,"completed"),new[]{"RUN","notepad-save.ps1",Json.Serialize(proof)});
        var editorPacket=Result(Call(p,"get_task_result",editor));
        Check(!editorPacket.ContainsKey("lifecycle") && Field(editorPacket,"receipt")!=null,"Editor read-only receipt changed shape");
        Check(IsError(Call(p,"cancel_task",editor)) && !Marker(q,editor,"cancel"),"Read-only editor gained cancellation authority");
        Check(IsError(Run(p,false,Tool("get_task_result",Obj("task_id",editor,"extra","no")))[2]),"Editor read ignored extra field");

        string foreign=Id(),foreignRoot=NewRoot("foreign");
        File.WriteAllLines(Pending(foreignRoot,foreign),new[]{"REVIEW","verify-handoff.ps1"});
        string ambiguous=Id();File.WriteAllLines(Pending(p,ambiguous),new[]{"REVIEW","verify-handoff.ps1"});
        File.Copy(Pending(p,ambiguous),Running(p,ambiguous));
        foreach(string id in new[]{foreign,ambiguous,"../other",Id()}){
            Check(IsError(Call(p,"get_task_result",id)) && IsError(Call(p,"cancel_task",id)),"Foreign/ambiguous/invalid task gained lifecycle or cancel authority");
            if(QueueStore.ValidId(id))Check(!Marker(q,id,"cancel"),"Foreign/ambiguous cancel marker");
        }
        string practice="practice-"+Guid.NewGuid().ToString("N");
        var response=Run(p,true,Task("get_task_result",practice),
            Tool("get_task_result",Obj("task_id",practice,"extra","no")),Tool("cancel_task",Obj("task_id",practice,"extra","no")));
        var read=Result(response[2]);
        Check(!read.ContainsKey("lifecycle"),"Practice path gained typed queue lifecycle");
        Equal("unavailable",read["state"],"Practice has no Studio owner");
        Check(IsError(response[3]) && IsError(response[4]),"Practice extra arguments accepted");
        NoEffects(p);
    }

    static void Schema(string p)
    {
        var list=Run(p,false,Obj("method","tools/list","params",Obj()))[2];
        var tool=((object[])list["tools"]).Select(Dict).Single(row=>Object.Equals(row["name"],"get_task_result"));
        var schema=Dict(tool["outputSchema"]);
        var required=((object[])schema["required"]).Cast<string>().OrderBy(x=>x,StringComparer.Ordinal);
        Check(required.SequenceEqual(new[]{"next_action","receipt","state","task_id"}),"Existing required fields changed");
        var lifecycle=Dict(Dict(schema["properties"])["lifecycle"]);
        Check(Object.Equals(lifecycle["additionalProperties"],false),"Lifecycle not closed");
        Check(Dict(lifecycle["properties"]).Keys.OrderBy(x=>x,StringComparer.Ordinal)
            .SequenceEqual(LifecycleFields.OrderBy(x=>x,StringComparer.Ordinal)),"Lifecycle schema field mismatch");
        Check(((object[])lifecycle["required"]).Cast<string>().OrderBy(x=>x,StringComparer.Ordinal)
            .SequenceEqual(LifecycleFields.OrderBy(x=>x,StringComparer.Ordinal)),"Lifecycle required fields mismatch");
        var properties=Dict(lifecycle["properties"]);
        var enums=new Dictionary<string,string[]>{
            {"workflow_kind",new[]{"handoff","composition"}},
            {"approval_state",new[]{"awaiting_operator","recorded","not_pending","unknown"}},
            {"cancellation_state",new[]{"requested","confirmed","not_observed","unknown"}},
            {"receipt_state",new[]{"absent","not_verified","verified"}}
        };
        foreach(var entry in enums)
            Check(((object[])Dict(properties[entry.Key])["enum"]).Cast<string>().OrderBy(x=>x,StringComparer.Ordinal)
                .SequenceEqual(entry.Value.OrderBy(x=>x,StringComparer.Ordinal)),"Lifecycle enum changed: "+entry.Key);
        // Unknown is an explicit advisory state, not permission to approve.
        // Exact missing/ambiguous rows still error in the public path above.
        var classify=typeof(McpServer).GetMethod("QueueLifecycle",BindingFlags.Static|BindingFlags.NonPublic);
        var unknown=Dict(Json.DeserializeObject(Json.Serialize(classify.Invoke(null,new object[]{new QueueEntry{Task="handoff",State="unknown"},"unknown"}))));
        Equal("unknown",unknown["approval_state"],"Unknown task implied approval");
        Equal("unknown",unknown["cancellation_state"],"Unknown task implied cancellation");
        Equal("absent",unknown["receipt_state"],"Unknown absent receipt misreported");
    }

    public static void Execute(string scratch)
    {
        Begin(scratch);
        PendingAndRunning(NewRoot("pending-and-running"));
        BoundReplay(NewRoot("bound-replay"));
        TerminalAndScope(NewRoot("terminal-and-scope"));
        Schema(NewRoot("schema"));
        Console.WriteLine("PASS: "+checks+" exact typed task-lifecycle and cancellation boundary checks. No worker effects.");
    }
    static int Main(string[] args){Execute(args[0]);return 0;}
}
