// Owned inert queue fixtures only. No worker, Studio, desktop input or real job runs.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Threading;
using System.Web.Script.Serialization;
using ReflexCore.Bridge;

static class McpSubmissionFixture
{
    static readonly JavaScriptSerializer Json=new JavaScriptSerializer();
    static readonly string Fingerprint=new string('a',64);
    static string root, tools;
    static int checks;
    static void Check(bool value,string label){checks++;if(!value)throw new InvalidOperationException(label);}
    static void Equal(object expected,object actual,string label){Check(Object.Equals(expected,actual),label+": expected "+expected+", observed "+actual);}
    static string Id(){return Guid.NewGuid().ToString("N");}
    static void Own(string path){ Directory.CreateDirectory(path); File.WriteAllText(Path.Combine(path,"fixture.owned"),"inert"); }
    static void RequireOwned(string path){if(!File.Exists(Path.Combine(path,"fixture.owned")))throw new InvalidOperationException("Use an owned fixture");}
    static string NewRoot(string name){string path=Path.Combine(root,name); Own(path); return path;}
    static string Pending(string p){return Path.Combine(p,"data","bridge","pending");}
    static int Jobs(string p){return Directory.Exists(Pending(p))?Directory.GetFiles(Pending(p),"*.job").Length:0;}
    static string Job(string p,string id){return Path.Combine(Pending(p),id+".job");}
    static FolderResultLink Link(string p){return new FolderResultLink{folder=Path.Combine(p,"folder"),checklist=Path.Combine(p,"checklist.json"),report=Path.Combine(p,"report.json")};}
    static void Setup(string p)
    {
        RequireOwned(p);
        Directory.CreateDirectory(Path.Combine(p,"tasks"));
        Directory.CreateDirectory(Path.Combine(p,"folder"));
        File.WriteAllText(Path.Combine(p,"checklist.json"),"{}");
        foreach(string name in new[]{"verify-handoff.ps1","compose-text.ps1"})
            File.WriteAllText(Path.Combine(p,"tasks",name),"throw 'Inert fixture must not run a worker'");
    }
    static string Handoff(QueueStore q,string p,string reserved){return q.SubmitFolderCheck(Link(p),false,reserved);}
    static void NoEffects(string p)
    {
        Check(!File.Exists(Path.Combine(p,"report.json")) && !File.Exists(Path.Combine(p,"copy.txt")),"unexpected output effect");
        string bridge=Path.Combine(p,"data","bridge");
        string running=Path.Combine(bridge,"running"),markers=Path.Combine(bridge,"queue-requests");
        Check(!Directory.Exists(running) || Directory.GetFiles(running,"*.job").Length==0,"unexpected running job");
        Check(!Directory.Exists(markers) || Directory.GetFiles(markers,"*.approve").Length==0,"unexpected approval");
        if(Directory.Exists(Pending(p)))foreach(string file in Directory.GetFiles(Pending(p),"*.job"))
            Equal("REVIEW",File.ReadAllLines(file)[0],"queued without review");
    }
    static void Reject(Action action,string label)
    {
        bool denied=false;
        try{action();}catch(ArgumentException){denied=true;}catch(IOException){denied=true;}catch(InvalidOperationException){denied=true;}
        Check(denied,label);
    }

    static void RepeatAndConflict()
    {
        string p=NewRoot("repeat"); Setup(p); string id=Id();
        int calls=0;
        var q=new QueueStore(p);
        var first=q.SubmitMcpOnce(id,Fingerprint,reserved=>{calls++;return Handoff(q,p,reserved);});
        Check(!first.Replayed && QueueStore.ValidId(first.TaskId),"first reservation not new");
        var fresh=new QueueStore(p);
        var repeat=fresh.SubmitMcpOnce(id,Fingerprint,reserved=>{calls++;return Handoff(fresh,p,reserved);});
        Equal(first.TaskId,repeat.TaskId,"lost-reply replay task ID");
        Check(repeat.Replayed && calls==1 && Jobs(p)==1,"repeat queued again");
        Reject(()=>fresh.SubmitMcpOnce(id,new string('b',64),reserved=>{calls++;return Handoff(fresh,p,reserved);}),"modified fingerprint accepted");
        foreach(string invalid in new[]{null,"",new string('0',32),new string('A',32),"../foreign"})
            Reject(()=>fresh.SubmitMcpOnce(invalid,Fingerprint,reserved=>{calls++;return null;}),"invalid submission ID accepted");
        foreach(string invalid in new[]{null,"",new string('A',64),new string('a',63)})
            Reject(()=>fresh.SubmitMcpOnce(Id(),invalid,reserved=>{calls++;return null;}),"invalid fingerprint accepted");
        Check(calls==1 && Jobs(p)==1,"invalid or conflicting request dispatched");
        fresh.Finish(Job(p,first.TaskId),"cancelled");
        var afterCancel=new QueueStore(p);
        var cancelled=afterCancel.SubmitMcpOnce(id,Fingerprint,reserved=>{calls++;return null;});
        Equal(first.TaskId,cancelled.TaskId,"cancelled task replay changed ID");
        Check(cancelled.Replayed && calls==1 && Jobs(p)==0,"cancelled task replay requeued");
        Equal("cancelled",afterCancel.ExactTask(first.TaskId).State,"cancelled terminal not retained");
        // Exercise real bounded history retention. The old review ID's claim
        // lives independently of the 100 visible terminal manifests.
        string history=Path.Combine(p,"data","bridge","queue-history");
        string oldTerminal=Path.Combine(history,first.TaskId+".cancelled");
        File.SetLastWriteTimeUtc(oldTerminal,DateTime.UtcNow.AddDays(-2));
        for(int i=0;i<100;i++)
            File.WriteAllLines(Path.Combine(history,"20260101000000000-"+Id()+".completed"),new[]{"REVIEW","verify-handoff.ps1"});
        string newJob=afterCancel.SubmitFolderCheck(Link(p),false);
        afterCancel.Finish(Job(p,newJob),"cancelled");
        Check(!File.Exists(oldTerminal),"fixture did not exercise history pruning");
        var pruned=new QueueStore(p);
        var retained=pruned.SubmitMcpOnce(id,Fingerprint,reserved=>{calls++;return null;});
        Check(retained.Replayed && retained.TaskId==first.TaskId && pruned.ExactTask(first.TaskId)==null &&
            calls==1 && Jobs(p)==0,"history prune permitted replay");
        NoEffects(p);

        string other=NewRoot("other-runtime"); Setup(other); var otherQ=new QueueStore(other);
        var isolated=otherQ.SubmitMcpOnce(id,Fingerprint,reserved=>Handoff(otherQ,other,reserved));
        Check(!isolated.Replayed && isolated.TaskId!=first.TaskId && Jobs(other)==1,"submission ledger crossed runtime roots");
        NoEffects(other);

        string legacy=NewRoot("legacy"); Setup(legacy);
        var old=new QueueStore(legacy);
        string a=old.SubmitFolderCheck(Link(legacy),false), b=old.SubmitFolderCheck(Link(legacy),false);
        Check(a!=b && Jobs(legacy)==2,"legacy submission semantics changed");
        NoEffects(legacy);
    }

    static void ApprovalRecovery()
    {
        string p=NewRoot("approval-recovery");Setup(p);string id=Id();
        int calls=0;var q=new QueueStore(p);
        var first=q.SubmitMcpOnce(id,Fingerprint,reserved=>{calls++;return Handoff(q,p,reserved);});
        Reject(()=>Handoff(q,p,first.TaskId),"reserved ID escaped winning callback");
        Check(q.ApproveHandoff(first.TaskId,q.ReviewHandoff(first.TaskId)),"fixture approval failed");
        Check(q.ExactTask(first.TaskId).ApprovalRecorded,"fixture approval not recorded");
        var recovered=new QueueStore(p);
        recovered.Recover();
        var replay=recovered.SubmitMcpOnce(id,Fingerprint,reserved=>{calls++;return Handoff(recovered,p,reserved);});
        Check(replay.Replayed && replay.TaskId==first.TaskId && calls==1 && Jobs(p)==1,"recovery reopened reservation");
        var current=recovered.ExactTask(first.TaskId);
        Check(current!=null && current.State=="pending" && !current.ApprovalRecorded,"replay restored an obsolete approval");
        NoEffects(p);
    }

    static string Quote(string s){return "\""+s+"\"";} // all argument paths are owned GUID paths
    static Process StartSelf(string p,string mode,string id,string extra)
    {
        string self=Assembly.GetExecutingAssembly().Location;
        var exe=Path.GetExtension(self).Equals(".exe",StringComparison.OrdinalIgnoreCase);
        var start=new ProcessStartInfo(exe?self:Process.GetCurrentProcess().MainModule.FileName,
            (exe?"":Quote(self)+" ")+Quote(p)+" "+mode+" "+id+" "+extra);
        start.UseShellExecute=false;start.CreateNoWindow=true;
        start.RedirectStandardOutput=true;start.RedirectStandardError=true;
        return Process.Start(start);
    }
    static int WaitChild(Process child)
    {
        if(!child.WaitForExit(15000)){
            if(!child.HasExited)child.Kill();child.WaitForExit();
            throw new TimeoutException("Owned child timed out");
        }
        string output=child.StandardOutput.ReadToEnd()+child.StandardError.ReadToEnd();
        if(child.ExitCode!=0 && child.ExitCode!=73 && output.Length>0)Console.WriteLine(output);
        return child.ExitCode;
    }
    static void WaitFile(string path)
    {
        var clock=Stopwatch.StartNew();
        while(!File.Exists(path)){
            if(clock.ElapsedMilliseconds>10000)throw new TimeoutException("Owned child barrier unavailable");
            Thread.Sleep(20);
        }
    }
    static void StopChild(Process child)
    {
        if(child==null)return;
        if(!child.HasExited){child.Kill();child.WaitForExit();}
        child.Dispose();
    }
    static void RaceChild(string p,string id,string who)
    {
        RequireOwned(p);
        File.WriteAllText(Path.Combine(p,"ready-"+who),"ready");
        WaitFile(Path.Combine(p,"go"));
        var q=new QueueStore(p);
        try{
            var result=q.SubmitMcpOnce(id,Fingerprint,reserved=>{
                File.WriteAllText(Path.Combine(p,"called-"+who),reserved);
                Thread.Sleep(180);
                return Handoff(q,p,reserved);
            });
            File.WriteAllText(Path.Combine(p,"reply-"+who),result.TaskId+" "+(result.Replayed?"replay":"new"));
        }catch(IOException){
            // Bounded lock contention can refuse one caller. Parent verifies
            // that a subsequent exact replay reconciles, never dispatches.
            File.WriteAllText(Path.Combine(p,"reply-"+who),"busy");
        }
    }
    static void Race()
    {
        string p=NewRoot("race");Setup(p);string id=Id();
        Process a=null,b=null;
        try{
            a=StartSelf(p,"race-child",id,"a");b=StartSelf(p,"race-child",id,"b");
            WaitFile(Path.Combine(p,"ready-a"));WaitFile(Path.Combine(p,"ready-b"));
            File.WriteAllText(Path.Combine(p,"go"),"go");
            Equal(0,WaitChild(a),"first writer process");Equal(0,WaitChild(b),"second writer process");
        }finally{StopChild(a);StopChild(b);}
        var files=Directory.GetFiles(p,"called-*");
        Check(files.Length==1 && Jobs(p)==1,"concurrent writers dispatched more or less than once");
        string task=File.ReadAllText(files[0]);
        var q=new QueueStore(p);
        var reconciled=q.SubmitMcpOnce(id,Fingerprint,reserved=>{throw new InvalidOperationException("race replay dispatched");});
        Check(reconciled.Replayed && reconciled.TaskId==task,"concurrent request did not reconcile");
        foreach(string who in new[]{"a","b"}){
            string reply=File.ReadAllText(Path.Combine(p,"reply-"+who));
            Check(reply=="busy" || reply==task+" new" || reply==task+" replay","race returned another task ID");
        }
        NoEffects(p);
    }
    static void CrashChild(string p,string id,bool publish)
    {
        RequireOwned(p); var q=new QueueStore(p);
        q.SubmitMcpOnce(id,Fingerprint,reserved=>{
            File.WriteAllText(Path.Combine(p,"callback-entered"),reserved);
            if(publish)Handoff(q,p,reserved);
            // Deliberately terminate the disposable test process inside the
            // callback without unwinding its scope or reporting a result.
            Environment.Exit(73);
            return reserved;
        });
        throw new InvalidOperationException("Exit did not terminate fixture");
    }
    static void Crash(bool publish)
    {
        string p=NewRoot(publish?"lost-after-publication":"lost-before-publication");
        Setup(p);string id=Id();
        Process child=null;
        try{child=StartSelf(p,"crash-child",id,publish?"yes":"no");Equal(73,WaitChild(child),"owned abrupt exit");}
        finally{StopChild(child);}
        string reserved=File.ReadAllText(Path.Combine(p,"callback-entered"));
        Check(QueueStore.ValidId(reserved),"lost process did not reserve task ID");
        var q=new QueueStore(p);
        var replay=q.SubmitMcpOnce(id,Fingerprint,ignored=>{throw new InvalidOperationException("crash replay dispatched");});
        Check(replay.Replayed && replay.TaskId==reserved,"lost callback not reconciled to original ID");
        Equal(publish?1:0,Jobs(p),"lost callback repeated work or forgot job");
        var exact=q.ExactTask(reserved);
        Check(publish?exact!=null && exact.State=="pending":exact==null,"missing result treated as a job or published job forgotten");
        NoEffects(p);
    }
    static void ThrowingCallback()
    {
        string p=NewRoot("callback-throws");Setup(p);string id=Id();string reserved=null;
        var q=new QueueStore(p);
        Reject(()=>q.SubmitMcpOnce(id,Fingerprint,r=>{reserved=r;throw new IOException("synthetic failure");}),"callback failure swallowed");
        var replay=new QueueStore(p).SubmitMcpOnce(id,Fingerprint,r=>{throw new InvalidOperationException("failed callback replayed");});
        Check(replay.Replayed && replay.TaskId==reserved && Jobs(p)==0,"failed callback did not retain reservation");
        NoEffects(p);
    }

    static void CapacityAndInterruptedStage()
    {
        string p=NewRoot("capacity");Setup(p);string saved=Id();
        var q=new QueueStore(p);
        var first=q.SubmitMcpOnce(saved,Fingerprint,reserved=>Handoff(q,p,reserved));
        string ledger=Path.Combine(p,"data","private","mcp-submissions");
        // Use valid-shaped owned history claims to exercise the exact capacity
        // without invoking 4,095 extra callbacks or creating queue jobs.
        for(int i=1;i<4096;i++){
            string key=Id();
            File.WriteAllText(Path.Combine(ledger,key+".claim"),"RCMCP1 "+key+" "+Fingerprint+" 20260101000000000-"+Id(),System.Text.Encoding.ASCII);
        }
        var fresh=new QueueStore(p);
        var replay=fresh.SubmitMcpOnce(saved,Fingerprint,reserved=>{throw new InvalidOperationException("capacity replay dispatched");});
        Check(replay.Replayed && replay.TaskId==first.TaskId && Jobs(p)==1,"full ledger blocked exact reconciliation");
        bool called=false;
        Reject(()=>fresh.SubmitMcpOnce(Id(),Fingerprint,reserved=>{called=true;return Handoff(fresh,p,reserved);}),"ledger accepted a new request past capacity");
        Check(!called && Jobs(p)==1 && Directory.GetFileSystemEntries(ledger).Count(path=>Path.GetFileName(path)!="ledger.lock")==4096,
            "capacity rejection dispatched or grew ledger");
        NoEffects(p);

        p=NewRoot("stages");Setup(p);q=new QueueStore(p);
        ledger=Path.Combine(p,"data","private","mcp-submissions");
        Directory.CreateDirectory(ledger);
        string partial=Id(), complete=Id(), invalid=Id(), reservedId="20260101000000000-"+Id();
        File.WriteAllText(Path.Combine(ledger,partial+".stage"),"RCMCP1 "+partial);
        File.WriteAllText(Path.Combine(ledger,complete+".stage"),"RCMCP1 "+complete+" "+Fingerprint+" "+reservedId);
        File.WriteAllText(Path.Combine(ledger,invalid+".claim"),"not a record");
        called=false;
        Reject(()=>q.SubmitMcpOnce(partial,Fingerprint,r=>{called=true;return null;}),"partial durable stage was reopened");
        Reject(()=>q.SubmitMcpOnce(invalid,Fingerprint,r=>{called=true;return null;}),"malformed claim was reopened");
        var stageReplay=q.SubmitMcpOnce(complete,Fingerprint,r=>{called=true;return null;});
        Check(stageReplay.Replayed && stageReplay.TaskId==reservedId && !called && Jobs(p)==0,
            "complete orphan stage dispatched or lost reserved ID");
        NoEffects(p);
    }

    // Standard installed MCP launches from our copied sources, not user's runtime.
    sealed class Client:IDisposable
    {
        Process process;
        int serial;
        internal Client(string p)
        {
            string pw=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Windows),"System32","WindowsPowerShell","v1.0","powershell.exe");
            var start=new ProcessStartInfo(pw,"-NoLogo -NoProfile -NonInteractive -File "+Quote(Path.Combine(p,"tools","ReflexCore-Mcp.ps1")));
            start.WorkingDirectory=p;start.CreateNoWindow=true;start.UseShellExecute=false;
            start.RedirectStandardInput=true;start.RedirectStandardOutput=true;start.RedirectStandardError=true;
            process=Process.Start(start);
            try{
                Method("initialize",new Dictionary<string,object>{{"protocolVersion","2025-06-18"}},false);
                Method("notifications/initialized",new Dictionary<string,object>(),true);
            }catch{Dispose();throw;}
        }
        internal Dictionary<string,object> Method(string method,Dictionary<string,object> parameters,bool notification)
        {
            var body=new Dictionary<string,object>{{"jsonrpc","2.0"},{"method",method},{"params",parameters}};
            if(!notification)body["id"]=++serial;
            process.StandardInput.WriteLine(Json.Serialize(body));process.StandardInput.Flush();
            if(notification)return null;
            var read=process.StandardOutput.ReadLineAsync();
            if(!read.Wait(12000) || read.Result==null)throw new IOException("No MCP reply: "+method);
            var packet=(Dictionary<string,object>)Json.DeserializeObject(read.Result);
            Check(Object.Equals(packet["id"],serial) && !packet.ContainsKey("error"),"Invalid MCP envelope");
            return (Dictionary<string,object>)packet["result"];
        }
        internal Dictionary<string,object> Tool(string name,Dictionary<string,object> fields)
        {return Method("tools/call",new Dictionary<string,object>{{"name",name},{"arguments",fields}},false);}
        public void Dispose()
        {
            if(process==null)return;
            if(!process.HasExited){
                process.StandardInput.Close();
                if(!process.WaitForExit(3000)){process.Kill();process.WaitForExit();}
            }
            process.Dispose();process=null;
        }
    }
    static Dictionary<string,object> Fields(params string[] values)
    {
        var result=new Dictionary<string,object>();
        for(int i=0;i<values.Length;i+=2)result.Add(values[i],values[i+1]);
        return result;
    }
    static object Field(Dictionary<string,object> row,string key){object value;return row.TryGetValue(key,out value)?value:null;}
    static bool IsError(Dictionary<string,object> row){return Object.Equals(Field(row,"isError"),true);}
    static Dictionary<string,object> Reply(Dictionary<string,object> result,string state,string next)
    {
        Check(!IsError(result),"MCP typed submission was rejected");
        var row=(Dictionary<string,object>)Field(result,"structuredContent");
        Check(row!=null && row.Count==3 && QueueStore.ValidId(Field(row,"task_id") as string),"Invalid typed submission response");
        Equal(state,Field(row,"state"),"typed state");Equal(next,Field(row,"next_action"),"typed next action");
        return row;
    }
    static string TaskId(Dictionary<string,object> result,string state="pending_approval",string next="approve_in_studio")
    {return (string)Reply(result,state,next)["task_id"];}
    static Dictionary<string,object> Direct(string p,string name,Dictionary<string,object> args)
    {
        var ctor=typeof(McpServer).GetConstructors(BindingFlags.Instance|BindingFlags.NonPublic).Single();
        var server=ctor.Invoke(new object[]{p,null,false,null,false,null});
        var call=typeof(McpServer).GetMethod("Call",BindingFlags.Instance|BindingFlags.NonPublic);
        var row=call.Invoke(server,new object[]{name,args});
        return new Dictionary<string,object>{{"structuredContent",Json.DeserializeObject(Json.Serialize(row))}};
    }
    static void SetupMcp(string p)
    {
        Setup(p);string t=Path.Combine(p,"tools"),settings=Path.Combine(p,"data","settings");
        Directory.CreateDirectory(t);Directory.CreateDirectory(settings);
        foreach(string f in new[]{"ReflexCore-Mcp.ps1","ReflexCore-Mcp.cs","ReflexCore-Queue.cs","ReflexCore-McpLab.cs","ReflexCore-OracleObservationProtocol.cs"})
            File.Copy(Path.Combine(tools,f),Path.Combine(t,f));
        File.WriteAllText(Path.Combine(settings,"mcp.enabled"),"on");
        File.WriteAllText(Path.Combine(settings,"mcp-projects.json"),Json.Serialize(new Dictionary<string,string>{{"fixture",p}}));
        File.WriteAllText(Path.Combine(settings,"mcp-handoff-presets.json"),"{\"fixture\":{\"release\":\"folder\"}}");
        string privateDir=Path.Combine(p,"data","private","mcp-checklists");
        Directory.CreateDirectory(privateDir);
        File.WriteAllText(Path.Combine(privateDir,"fixture.release.json"),"{}");
    }
    static void CheckSubmissionCatalog(object[] catalog)
    {
        var seen=new HashSet<string>(StringComparer.Ordinal);
        foreach(var tool in catalog.Cast<Dictionary<string,object>>()){
            var schema=(Dictionary<string,object>)tool["inputSchema"];
            var props=(Dictionary<string,object>)schema["properties"];
            string name=(string)tool["name"];
            bool submit=name=="submit_handoff_check" || name=="submit_saved_handoff" || name=="submit_composition";
            bool lookup=name=="get_submission_status";
            Equal(submit || lookup,props.ContainsKey("submission_id"),"wrong submission_id exposure: "+name);
            Equal(lookup,((object[])schema["required"]).Contains((object)"submission_id"),"wrong submission_id requirement: "+name);
            if(submit || lookup)Check(seen.Add(name),"duplicate submission tool: "+name);
        }
        Equal(4,seen.Count,"missing submission or lookup tool");
    }
    static void NativeMcp()
    {
        string p=NewRoot("native-mcp");SetupMcp(p);
        string handoffId=Id(),savedId=Id(),composeId=Id();
        var handoff=Fields("submission_id",handoffId,"project","fixture","folder","folder","checklist","checklist.json","report","report.json");
        var saved=Fields("submission_id",savedId,"project","fixture","preset","release");
        var composition=Fields("submission_id",composeId,"project","fixture","goal","editor.derive_copy","editor","winforms-background","destination","copy.txt","suffix"," fixture");
        string h,s,c;
        using(var client=new Client(p)){
            var catalog=(object[])client.Method("tools/list",new Dictionary<string,object>(),false)["tools"];
            CheckSubmissionCatalog(catalog);
            h=TaskId(client.Tool("submit_handoff_check",handoff));
            s=TaskId(client.Tool("submit_saved_handoff",saved));
            c=TaskId(client.Tool("submit_composition",composition));
        }
        Check(Jobs(p)==3 && new[]{h,s,c}.Distinct().Count()==3,"first typed proposals did not create three reviewed jobs");
        // Fresh MCP process and different JSON field insertion order.
        var reorder=Fields("report","report.json","checklist","checklist.json","folder","folder","project","fixture","submission_id",handoffId);
        using(var client=new Client(p)){
            Equal(h,TaskId(client.Tool("submit_handoff_check",reorder)),"lost handoff response replay");
            Equal(s,TaskId(client.Tool("submit_saved_handoff",saved)),"lost saved preset response replay");
            Equal(c,TaskId(client.Tool("submit_composition",composition)),"lost composition response replay");
            var changed=Fields("submission_id",handoffId,"project","fixture","folder","folder","checklist","checklist.json","report","other.json");
            Check(IsError(client.Tool("submit_handoff_check",changed)),"changed typed fields did not conflict");
            var cross=Fields("submission_id",handoffId,"project","fixture","goal","editor.derive_copy","editor","winforms-background","destination","copy.txt","suffix"," fixture");
            Check(IsError(client.Tool("submit_composition",cross)),"cross-tool ID accepted");
            foreach(string malformed in new[]{"",new string('0',32),new string('A',32),"bad"}){
                var invalid=new Dictionary<string,object>(handoff);invalid["submission_id"]=malformed;
                Check(IsError(client.Tool("submit_handoff_check",invalid)),"malformed MCP submission ID accepted");
            }
            var number=new Dictionary<string,object>(handoff);number["submission_id"]=1;
            Check(IsError(client.Tool("submit_handoff_check",number)),"non-string ID accepted");
        }
        Check(Jobs(p)==3,"conflict/replay changed job count");
        // The exact fingerprint must match before mutable preset or path lookup.
        File.Delete(Path.Combine(p,"data","settings","mcp-handoff-presets.json"));
        File.Delete(Path.Combine(p,"data","private","mcp-checklists","fixture.release.json"));
        File.Delete(Path.Combine(p,"checklist.json"));
        Equal(s,TaskId(Direct(p,"submit_saved_handoff",saved)),"deleted preset replay resolved mutable inputs");
        Equal(h,TaskId(Direct(p,"submit_handoff_check",handoff)),"deleted checklist replay resolved mutable inputs");
        File.WriteAllText(Path.Combine(p,"data","settings","mcp-handoff-presets.json"),"{\"fixture\":{\"release\":\"missing-folder\"}}");
        using(var client=new Client(p)){
            Equal(s,TaskId(client.Tool("submit_saved_handoff",saved)),"changed preset replay resolved mutable inputs");
            var changed=Fields("submission_id",savedId,"project","fixture","preset","other");
            Check(IsError(client.Tool("submit_saved_handoff",changed)),"changed saved preset key accepted");
        }
        Check(Jobs(p)==3,"mutable lookup retry added a job");

        // A terminal cancellation and absent manifest reconcile to the original
        // task ID; neither implies execution or opens a new review.
        var q=new QueueStore(p);q.Finish(Job(p,h),"cancelled");
        File.WriteAllLines(Job(p,c),new[]{"REVIEW","verify-handoff.ps1"});
        using(var client=new Client(p)){
            Equal(c,TaskId(client.Tool("submit_composition",composition),"unknown","check_in_studio"),"wrong-kind row replay fabricated state");
        }
        File.Delete(Job(p,c));
        using(var client=new Client(p)){
            Equal(h,TaskId(client.Tool("submit_handoff_check",handoff),"cancelled","review_result"),"cancelled typed replay");
            Equal(c,TaskId(client.Tool("submit_composition",composition),"unknown","check_in_studio"),"missing manifest replay fabricated state");
        }
        Check(Jobs(p)==1,"cancelled or unknown outcome requeued");
        // Legacy no-ID calls remain independent and gated by local review.
        File.WriteAllText(Path.Combine(p,"checklist.json"),"{}");
        var legacy=Fields("project","fixture","folder","folder","checklist","checklist.json","report","legacy.json");
        using(var client=new Client(p)){
            string first=TaskId(client.Tool("submit_handoff_check",legacy)), second=TaskId(client.Tool("submit_handoff_check",legacy));
            Check(first!=second,"legacy no-ID requests became unexpectedly deduplicated");
        }
        Equal(3,Jobs(p),"legacy job count");
        NoEffects(p);
    }

    static int Main(string[] args)
    {
        root=Path.GetFullPath(args[0]);RequireOwned(root);
        if(args.Length>=4 && args[1]=="race-child"){RaceChild(root,args[2],args[3]);return 0;}
        if(args.Length>=4 && args[1]=="crash-child"){CrashChild(root,args[2],args[3]=="yes");return 2;}
        RepeatAndConflict();ApprovalRecovery();Race();Crash(false);Crash(true);ThrowingCallback();CapacityAndInterruptedStage();
        if(args.Length>1 && args[1]!="portable"){tools=Path.GetFullPath(args[1]);NativeMcp();}
        Console.WriteLine("PASS: "+checks+" one-shot typed submission checks"+(args.Length>1&&args[1]=="portable"?" (portable queue only)":" including Windows MCP stdio")+".");
        return 0;
    }
}
