// A real stdio client loses the first reply. Only owned scratch data and an inert REVIEW job.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Threading;
using System.Web.Script.Serialization;
using ReflexCore.Bridge;

public static class McpReconnectRecoveryFixture
{
    static readonly JavaScriptSerializer Json=new JavaScriptSerializer();
    static readonly string Revision=new string('b',40);
    static int checks;
    static void Check(bool ok,string message){checks++;if(!ok)throw new InvalidOperationException(message);}
    static Dictionary<string,object> Row(params object[] entries)
    {
        var row=new Dictionary<string,object>();
        for(int i=0;i<entries.Length;i+=2)row.Add((string)entries[i],entries[i+1]);
        return row;
    }
    static Dictionary<string,object> Dict(object value){return (Dictionary<string,object>)value;}
    static bool Is(Dictionary<string,object> d,string key,object value){return d.ContainsKey(key)&&Object.Equals(d[key],value);}
    static string[] Files(string dir,string glob){return Directory.Exists(dir)?Directory.GetFiles(dir,glob):new string[0];}
    static string Setup(string scratch,string name,string source)
    {
        string p=Path.Combine(scratch,name);
        if(Directory.Exists(p))throw new IOException("Fixture root already exists");
        string settings=Path.Combine(p,"data","settings");
        foreach(string path in new[]{settings,Path.Combine(p,"folder"),Path.Combine(p,"tasks"),Path.Combine(p,"tools"),Path.Combine(p,"codex-home")})
            Directory.CreateDirectory(path);
        foreach(string f in new[]{"ReflexCore-Mcp.ps1","ReflexCore-Mcp.cs","ReflexCore-McpLab.cs","ReflexCore-OracleObservationProtocol.cs","ReflexCore-Queue.cs"})
            File.Copy(Path.Combine(source,f),Path.Combine(p,"tools",f));
        File.WriteAllText(Path.Combine(settings,"mcp.enabled"),"on");
        File.WriteAllText(Path.Combine(settings,"mcp-scope.txt"),p);
        File.WriteAllText(Path.Combine(p,"SOURCE-REVISION.txt"),Revision);
        File.WriteAllText(Path.Combine(p,"checklist.json"),"{}");
        File.WriteAllText(Path.Combine(p,"tasks","verify-handoff.ps1"),"throw 'Owned fixture must not run a worker'");
        return p;
    }
    sealed class Client:IDisposable
    {
        Process child;
        int serial=0;
        internal readonly string Instance;
        internal Client(string root)
        {
            string windowsShell=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Windows),"System32","WindowsPowerShell","v1.0","powershell.exe");
            string launcher=Path.Combine(root,"tools","ReflexCore-Mcp.ps1");
            var start=new ProcessStartInfo(windowsShell,"-NoLogo -NoProfile -NonInteractive -File \""+launcher+"\"");
            start.WorkingDirectory=root;start.UseShellExecute=false;start.CreateNoWindow=true;
            start.EnvironmentVariables["CODEX_HOME"]=Path.Combine(root,"codex-home");
            start.RedirectStandardInput=start.RedirectStandardOutput=start.RedirectStandardError=true;
            child=Process.Start(start);
            try{
                child.BeginErrorReadLine();
                var init=Call("initialize",Row("protocolVersion","2025-06-18"));
                Check(Is(init,"protocolVersion","2025-06-18"),"Invalid MCP handshake");
                Send(Row("jsonrpc","2.0","method","notifications/initialized"));
                var names=((object[])Call("tools/list",Row())["tools"]).Select(x=>(string)Dict(x)["name"]).ToArray();
                foreach(string n in new[]{"get_connection_evidence","submit_handoff_check","get_submission_status","get_task_result","cancel_task"})
                    Check(names.Contains(n),"Missing discovered tool "+n);
                foreach(string developerTool in new[]{"press_control","get_shared_controls","press_shared_button","get_window_observation"})
                    Check(!names.Contains(developerTool),"Unexpected developer capability in standard fixture: "+developerTool);
                var packet=Dict(Typed("get_connection_evidence",Row())["packet"]);
                Guid instance;
                Check(Is(packet,"schema","reflexcore.connection.evidence.v1")&&Is(packet,"runtime_composition","same_installation")&&
                    Is(packet,"runtime_revision_state","declared")&&Is(packet,"runtime_revision",Revision)&&
                    Is(packet,"mcp_source_state","matching_loaded_source")&&Is(packet,"developer_tools",false),
                    "Unexpected fixture connection evidence");
                Instance=(string)packet["connection_instance"];
                Check(Guid.TryParseExact(Instance,"N",out instance)&&instance!=Guid.Empty,"Invalid connection instance");
            }catch{Dispose();throw;}
        }
        void Send(Dictionary<string,object> packet){child.StandardInput.WriteLine(Json.Serialize(packet));child.StandardInput.Flush();}
        void Request(string method,Dictionary<string,object> args){Send(Row("jsonrpc","2.0","id",++serial,"method",method,"params",args));}
        Dictionary<string,object> Call(string method,Dictionary<string,object> args)
        {
            Request(method,args);
            var line=child.StandardOutput.ReadLineAsync();
            if(!line.Wait(30000)||line.Result==null)throw new IOException("No MCP reply to "+method);
            var packet=Dict(Json.DeserializeObject(line.Result));
            Check(Is(packet,"jsonrpc","2.0")&&Is(packet,"id",serial)&&!packet.ContainsKey("error"),"Invalid MCP envelope");
            return Dict(packet["result"]);
        }
        internal Dictionary<string,object> Tool(string name,Dictionary<string,object> args){return Call("tools/call",Row("name",name,"arguments",args));}
        internal Dictionary<string,object> Typed(string name,Dictionary<string,object> args)
        {
            var result=Tool(name,args);
            Check(!Is(result,"isError",true)&&result.ContainsKey("structuredContent"),"Typed MCP call failed: "+name);
            return Dict(result["structuredContent"]);
        }
        // Never start a stdout read for this message. The independent queue observer signals
        // publication, then the fixture closes this entire process including its unread pipe.
        internal void SendOneProposal(Dictionary<string,object> fields){Request("tools/call",Row("name","submit_handoff_check","arguments",fields));}
        internal bool HasExited {get{return child.HasExited;}}
        public void Dispose()
        {
            if(child==null)return;
            try{
                if(!child.HasExited){child.Kill();if(!child.WaitForExit(5000))throw new TimeoutException("Owned MCP process did not exit");}
            }finally{child.Dispose();child=null;}
        }
    }

    static string JobDir(string p){return Path.Combine(p,"data","bridge","pending");}
    static string Ledger(string p){return Path.Combine(p,"data","private","mcp-submissions");}
    static string Marker(string p,string task,string kind){return Path.Combine(p,"data","bridge","queue-requests",task+"."+kind);}
    static string Look(Dictionary<string,object> status,string key,string task,string state,string next,string reservation)
    {
        Check(Is(status,"submission_id",key)&&Is(status,"reservation_state",reservation)&&Is(status,"task_id",task)&&
            Is(status,"state",state)&&Is(status,"next_action",next),"Incorrect read-only reservation or queue observation");
        return status["task_id"] as string;
    }
    static void NoEffects(string p)
    {
        string bridge=Path.Combine(p,"data","bridge");
        Check(Files(Path.Combine(bridge,"running"),"*.job").Length==0&&
            Files(Path.Combine(bridge,"queue-requests"),"*.approve").Length==0&&
            !File.Exists(Path.Combine(p,"report.json"))&&!File.Exists(Path.Combine(p,"different.json")),"Workflow ran, was approved, or published output");
    }
    static void Run(string scratch,string source)
    {
        if(!File.Exists(Path.Combine(scratch,"fixture.owned")))throw new IOException("Use a fresh owned fixture");
        string p=Setup(scratch,"local A",source),other=Setup(scratch,"local B",source);
        // File.Exists on the .NET Framework verifier can silently return false
        // above MAX_PATH even if PowerShell successfully created the marker.
        // Budget for the terminal job and its same-directory GUID staging file.
        if (Path.Combine(JobDir(p), new string('0', 50) + ".job." + Guid.Empty.ToString("N") + ".tmp").Length >= 260)
            throw new PathTooLongException("Choose a shorter isolated TEMP for the reconnect fixture.");
        string key=Guid.NewGuid().ToString("N"),initial,expected;
        string claim=Path.Combine(Ledger(p),key+".claim");
        byte[] retained;DateTime written;
        var request=Row("submission_id",key,"project","default","folder","folder","checklist","checklist.json","report","report.json");
        var lookup=new Dictionary<string,object>(request){{"method","submit_handoff_check"}};
        using(var first=new Client(p)){
            initial=first.Instance;
            first.SendOneProposal(request);
            var watch=Stopwatch.StartNew();
            while(!File.Exists(claim)||Files(JobDir(p),"*.job").Length!=1){
                if(first.HasExited||watch.ElapsedMilliseconds>15000)throw new IOException("No owned pending review published before disconnect");
                Thread.Sleep(20);
            }
            // Independent oracle, never an input to the reconnect client's lookup/cancellation.
            string job=Files(JobDir(p),"*.job").Single();
            expected=Path.GetFileNameWithoutExtension(job);
            Check(QueueStore.ValidId(expected)&&File.ReadAllLines(job).First()=="REVIEW","Not exactly one inert REVIEW job");
            retained=File.ReadAllBytes(claim);written=File.GetLastWriteTimeUtc(claim);
        }

        // Even identical source markers in another installation are not ledger continuity.
        using(var foreign=new Client(other)){
            Check(foreign.Instance!=initial,"Foreign connection reused instance");
            Look(foreign.Typed("get_submission_status",lookup),key,null,"unknown","check_in_studio","not_observed");
            Check(!Directory.Exists(Ledger(other))&&Files(JobDir(other),"*.job").Length==0,"Missing ledger lookup created state");
            NoEffects(other);
        }
        using(var fresh=new Client(p)){
            Check(fresh.Instance!=initial,"Reconnect reused connection instance");
            var changed=new Dictionary<string,object>(lookup);changed["report"]="different.json";
            var mismatch=fresh.Tool("get_submission_status",changed);
            Check(Is(mismatch,"isError",true)&&!mismatch.ContainsKey("structuredContent")&&!Json.Serialize(mismatch).Contains(expected),
                "Changed arguments exposed another reservation");
            string recovered=Look(fresh.Typed("get_submission_status",lookup),key,expected,"pending_approval","approve_in_studio","claimed");
            var identity=Row("task_id",recovered);
            var pending=fresh.Typed("get_task_result",identity);
            Check(Is(pending,"task_id",recovered)&&Is(pending,"state","pending_approval")&&Is(pending,"receipt",null)&&
                Is(Dict(pending["lifecycle"]),"approval_state","awaiting_operator"),"Unexpected pending task lifecycle");
            Check(Files(JobDir(p),"*.job").Length==1&&Files(Ledger(p),"*.claim").Length==1&&Files(Ledger(p),"*.stage").Length==0,
                "Reconnect duplicated the task or reservation");
            NoEffects(p);
            var stop=fresh.Typed("cancel_task",identity);
            Check(Is(stop,"task_id",recovered)&&Is(stop,"cancellation_requested",true)&&File.Exists(Marker(p,recovered,"cancel")),
                "Stop request not independently visible");
            var stopping=fresh.Typed("get_task_result",identity);
            Check(Is(stopping,"state","stopping")&&Is(stopping,"next_action","wait_for_status")&&Is(stopping,"receipt",null)&&
                Is(Dict(stopping["lifecycle"]),"cancellation_state","requested"),"Stop request confused with terminal result");
            // Only the existing cancellation-only queue operation used by the tray. No poller,
            // approval, worker or Studio; do not fabricate a terminal manifest or call Finish.
            new QueueStore(p).CancelPending();
            var terminal=fresh.Typed("get_task_result",identity);
            Check(Is(terminal,"state","cancelled")&&Is(terminal,"next_action","review_result")&&
                Is(Dict(terminal["lifecycle"]),"cancellation_state","confirmed"),"No terminal cancellation after owner tick");
            var receipt=Dict(terminal["receipt"]);
            Check(Is(receipt,"task_id",recovered)&&Is(receipt,"outcome","cancelled")&&Is(receipt,"stage","queue")&&
                Is(receipt,"reason","operator_cancelled")&&Is(receipt,"verification","not_confirmed"),"Terminal cancellation confused with a verified effect");
            var history=Files(Path.Combine(p,"data","bridge","queue-history"),"*.cancelled");
            Check(history.Length==1&&Path.GetFileNameWithoutExtension(history[0])==recovered&&Files(JobDir(p),"*.job").Length==0&&
                !File.Exists(Marker(p,recovered,"cancel")),"Wrong terminal row, pending task or leftover marker");
            Look(fresh.Typed("get_submission_status",lookup),key,recovered,"cancelled","review_result","claimed");
            Check(Files(Ledger(p),"*.claim").Length==1&&File.ReadAllBytes(claim).SequenceEqual(retained)&&
                File.GetLastWriteTimeUtc(claim)==written,"Retained reservation changed");
            NoEffects(p);
        }
    }
    public static void Execute(string scratch,string source)
    {
        Run(Path.GetFullPath(scratch),Path.GetFullPath(source));
        Console.WriteLine("PASS: "+checks+" checks; unread submission reply, fresh MCP process, exact recovery, foreign ledger unknown, pending Stop then cancelled. No worker effects.");
    }
    public static int Main(string[] args){Execute(args[0],args[1]);return 0;}
}
