// Read-only submission recovery against owned inert queue fixtures only. No worker/Studio/input is started.
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;
using ReflexCore.Bridge;

public static class McpSubmissionLookupFixture
{
    static readonly JavaScriptSerializer Json=new JavaScriptSerializer();
    static readonly string[] StatusFields={"submission_id","reservation_state","task_id","state","next_action"};
    const string LookupName="get_submission_status";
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
            File.WriteAllText(Path.Combine(p,"tasks",script),"throw 'Inert lookup fixture never runs a worker'");
        File.WriteAllText(Path.Combine(p,"data","settings","mcp-scope.txt"),p);
        File.WriteAllText(Path.Combine(p,"data","settings","mcp-handoff-presets.json"),"{\"default\":{\"release\":\"folder\"}}");
        Directory.CreateDirectory(Path.Combine(p,"data","private","mcp-checklists"));
        File.WriteAllText(Path.Combine(p,"data","private","mcp-checklists","default.release.json"),"{}");
        return p;
    }
    static string Pending(string p,string id){return Path.Combine(p,"data","bridge","pending",id+".job");}
    static string Running(string p,string id){return Path.Combine(p,"data","bridge","running",id+".job");}
    static string History(string p,string id,string state){return Path.Combine(p,"data","bridge","queue-history",id+"."+state);}
    static FolderResultLink Link(string p){return new FolderResultLink{folder=Path.Combine(p,"folder"),checklist=Path.Combine(p,"checklist.json"),report=Path.Combine(p,"report.json")};}
    static void NoEffects(string p)
    {
        Check(!File.Exists(Path.Combine(p,"report.json")) && !File.Exists(Path.Combine(p,"copy.txt")),
            "Unexpected worker output");
        string requests=Path.Combine(p,"data","bridge","queue-requests"), reports=Path.Combine(p,"data","private","mcp-reports");
        Check(!Directory.Exists(requests) || Directory.GetFiles(requests,"*.approve").Length==0,"Unexpected operator approval");
        Check(!Directory.Exists(reports) || Directory.GetFiles(reports).Length==0,"Unexpected worker report");
    }

    // Exercise the real exact MCP request parser/envelope, using owned in-memory
    // stdio. This also exercises the normal MCP enable marker and strict arguments.
    static Dictionary<int,Dictionary<string,object>> Run(string p,bool developer,bool split,params Dictionary<string,object>[] commands)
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
            McpServer.Run(p,null,developer,null,split,null);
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
    static Dictionary<string,object> Result(Dictionary<string,object> response)
    {
        Check(!IsError(response),"Unexpected tool error: "+Json.Serialize(response));
        return Dict(response["structuredContent"]);
    }
    static string RequestId(){return Guid.NewGuid().ToString("N");}
    static string Ledger(string p){return Path.Combine(p,"data","private","mcp-submissions");}
    static string Claim(string p,string key){return Path.Combine(Ledger(p),key+".claim");}
    static string Stage(string p,string key){return Path.Combine(Ledger(p),key+".stage");}
    static Dictionary<string,object> Handoff(string key){return Obj("method","submit_handoff_check","submission_id",key,"folder","folder","checklist","checklist.json","report","report.json");}
    static Dictionary<string,object> Saved(string key){return Obj("method","submit_saved_handoff","submission_id",key,"project","default","preset","release");}
    static Dictionary<string,object> Composition(string key){return Obj("method","submit_composition","submission_id",key,"project","default","goal","editor.derive_copy","editor","winforms-background","destination","copy.txt","suffix"," fixture");}
    static Dictionary<string,object> With(Dictionary<string,object> args,string key,object value){var copy=new Dictionary<string,object>(args);copy[key]=value;return copy;}
    static Dictionary<string,object> Without(Dictionary<string,object> args,string key){var copy=new Dictionary<string,object>(args);copy.Remove(key);return copy;}
    static string Method(Dictionary<string,object> args){return (string)args["method"];}
    static string Key(Dictionary<string,object> args){return (string)args["submission_id"];}
    // Independently encode the documented v1 identity (not a candidate helper).
    static string Fingerprint(Dictionary<string,object> args)
    {
        var fields=args.Keys.Where(k=>k!="method" && k!="submission_id").OrderBy(k=>k,StringComparer.Ordinal).ToArray();
        using(var stream=new MemoryStream())using(var writer=new BinaryWriter(stream,new UTF8Encoding(false,true)))using(var sha=SHA256.Create()){
            writer.Write("reflexcore.mcp.submission.v1");writer.Write(Method(args));writer.Write(fields.Length);
            foreach(string k in fields){writer.Write(k);writer.Write((string)args[k]);}
            writer.Flush();stream.Position=0;return BitConverter.ToString(sha.ComputeHash(stream)).Replace("-","").ToLowerInvariant();
        }
    }
    static string Record(Dictionary<string,object> args,string id){return "RCMCP1 "+Key(args)+" "+Fingerprint(args)+" "+id;}
    static void WriteRecord(string path,Dictionary<string,object> args,string id){Directory.CreateDirectory(Path.GetDirectoryName(path));File.WriteAllText(path,Record(args,id),Encoding.ASCII);}
    // Exact bytes, relative names, directory and file shapes, last-write ticks.
    // Never follow a link, never even open foreign data. No access-time claim.
    static void Capture(string p,string dir,List<string> output)
    {
        if(!Directory.Exists(dir))return;
        foreach(string item in Directory.GetFileSystemEntries(dir).OrderBy(x=>x,StringComparer.Ordinal)){
            string name=item.Substring(p.Length);var attributes=File.GetAttributes(item);
            if((attributes&FileAttributes.ReparsePoint)!=0){output.Add("link:"+name);continue;}
            if((attributes&FileAttributes.Directory)!=0){output.Add("dir:"+name);Capture(p,item,output);continue;}
            using(var sha=SHA256.Create())using(var file=File.OpenRead(item))
                output.Add("file:"+name+":"+file.Length+":"+File.GetLastWriteTimeUtc(item).Ticks+":"+BitConverter.ToString(sha.ComputeHash(file)));
        }
    }
    static string[] Capture(string p){var output=new List<string>();Capture(p,p,output);return output.ToArray();}
    static void Same(string[] before,string p,string label){Check(before.SequenceEqual(Capture(p)),label+" changed fixture inventory, bytes or write times");}
    static Dictionary<string,object> Lookup(string p,Dictionary<string,object> args,bool developer=false,bool split=false)
    {return Run(p,developer,split,Tool(LookupName,args))[2];}
    static void Status(Dictionary<string,object> response,Dictionary<string,object> args,string reservation,string task,string state="unknown",string next="check_in_studio")
    {
        var result=Result(response);
        Check(result.Keys.OrderBy(x=>x,StringComparer.Ordinal).SequenceEqual(StatusFields.OrderBy(x=>x,StringComparer.Ordinal)),"Unexpected recovery fields or leaked receipt");
        Equal(Key(args),result["submission_id"],"Recovery identity");
        Equal(reservation,result["reservation_state"],"Reservation observation");
        Equal(task,result["task_id"],"Observed task identity");
        Equal(state,result["state"],"Observed queue state");
        Equal(next,result["next_action"],"Observed next action");
        Check(!Json.Serialize(result).Contains("report.json") && !Json.Serialize(result).Contains("checklist.json"),"Raw typed fields leaked");
    }
    static void Denied(Dictionary<string,object> response,string label,string forbidden=null)
    {
        Check(IsError(response) && !response.ContainsKey("structuredContent"),label);
        if(forbidden!=null)Check(!Json.Serialize(response).Contains(forbidden),label+" leaked original ID or data");
    }
    // Reflection keeps the baseline build runnable even before the method exists.
    static void Observe(string p,Dictionary<string,object> args,string state,string id)
    {
        var method=typeof(QueueStore).GetMethod("ObserveMcpSubmission",BindingFlags.Instance|BindingFlags.Public|BindingFlags.NonPublic);
        Check(method!=null,"Missing read-only QueueStore observation");
        object observed=method.Invoke(new QueueStore(p),new object[]{Key(args),Fingerprint(args)});
        Check(observed!=null,"Missing reservation observation");
        Equal(state,observed.GetType().GetProperty("State").GetValue(observed,null),"Exact QueueStore observation");
        Equal(id,observed.GetType().GetProperty("TaskId").GetValue(observed,null),"Exact QueueStore observed identity");
    }
    static object[] Catalog(string p,bool developer,bool split){return (object[])Run(p,developer,split,Obj("method","tools/list","params",Obj()))[2]["tools"];}
    static Dictionary<string,object> LookupTool(string p,bool developer,bool split){return Catalog(p,developer,split).Cast<Dictionary<string,object>>().Single(x=>Object.Equals(x["name"],LookupName));}
    static void Schema(string p)
    {
        foreach(bool dev in new[]{false,true})foreach(bool split in new[]{false,true}){
            var tool=LookupTool(p,dev,split);var annotations=Dict(tool["annotations"]);
            Equal(true,annotations["readOnlyHint"],"Read-only advertised");
            Equal(false,annotations["destructiveHint"],"Destructive hint");Equal(false,annotations["openWorldHint"],"Open-world hint");
            var schema=Dict(tool["inputSchema"]);Equal(false,schema["additionalProperties"],"Open recovery inputs");
            var props=Dict(schema["properties"]);var methods=(object[])Dict(props["method"])["enum"];
            Check(methods.OrderBy(x=>x).SequenceEqual(new object[]{"submit_composition","submit_handoff_check","submit_saved_handoff"}),"Lookup methods not restricted");
            Check(((object[])schema["required"]).Contains("method")&&((object[])schema["required"]).Contains("submission_id"),"Required recovery identity missing");
            var output=Dict(tool["outputSchema"]);Equal(false,output["additionalProperties"],"Open recovery outputs");
            Check(((object[])output["required"]).Cast<string>().OrderBy(x=>x).SequenceEqual(StatusFields.OrderBy(x=>x)),"Required output fields changed");
            var result=Dict(output["properties"]);
            Check(result.Keys.OrderBy(x=>x).SequenceEqual(StatusFields.OrderBy(x=>x)),"Unexpected output properties");
            var types=Dict(result["task_id"])["type"] as object[];
            Check(types!=null && types.Contains("null") && types.Contains("string"),"Unknown identity cannot be represented");
        }
    }
    public static void ReproduceBaseline(string scratch)
    {
        Begin(scratch);string p=NewRoot("baseline");
        var before=Capture(p);Check(!Catalog(p,false,false).Cast<Dictionary<string,object>>().Any(x=>Object.Equals(x["name"],LookupName)),"Baseline unexpectedly contains lookup");
        Denied(Lookup(p,Handoff(RequestId())),"Baseline unexpectedly accepts lookup");Same(before,p,"Baseline rejected read");
        Console.WriteLine("RED: exact baseline stdio lacks get_submission_status; recovering by submission would reserve or replay instead of a read-only observation.");
    }
    static void Empty(string p)
    {
        Check(!Directory.Exists(Ledger(p)),"Absent ledger fixture exists");
        var handoff=Handoff(RequestId());var saved=Saved(RequestId());var compose=Composition(RequestId());
        var before=Capture(p);Schema(p);
        foreach(var args in new[]{handoff,saved,compose}){
            Observe(p,args,"not_observed",null);Status(Lookup(p,args),args,"not_observed",null);
            Status(Lookup(p,args,true),args,"not_observed",null);
            if(Method(args)=="submit_composition")Denied(Lookup(p,args,false,true),"Split composition looked up ledger");
            else Status(Lookup(p,args,false,true),args,"not_observed",null);
        }
        Same(before,p,"Absent ledger reads");Check(!Directory.Exists(Ledger(p)),"Read created ledger");
        Directory.CreateDirectory(Ledger(p));before=Capture(p);
        Status(Lookup(p,handoff),handoff,"not_observed",null);Same(before,p,"Empty ledger read");
        Check(!File.Exists(Path.Combine(Ledger(p),"ledger.lock")),"Read created ledger lock");
        File.Delete(Path.Combine(p,"data","settings","mcp.enabled"));before=Capture(p);
        Denied(Lookup(p,handoff),"Disabled MCP returned submission evidence");Same(before,p,"Disabled MCP");
    }
    static string Reserve(string p,Dictionary<string,object> args)
    {
        if(Path.DirectorySeparatorChar=='\\'){
            // Actual native stdio submit. Only REVIEW manifests, no operator approval.
            var raw=Result(Run(p,false,false,Tool(Method(args),Without(args,"method")))[2]);
            Equal("pending_approval",raw["state"],"Fixture proposal did not await approval");
            return (string)raw["task_id"];
        }
        // Linux portability: original MCP path scoping demands Windows drive syntax.
        // Real queue writes for handoff via the reserved typed callback; composition
        // uses the exact inert manifest and claim wire shape, not fake execution.
        var q=new QueueStore(p);
        if(Method(args)!="submit_composition")return q.SubmitMcpOnce(Key(args),Fingerprint(args),id=>q.SubmitFolderCheck(Link(p),false,id)).TaskId;
        string task=Id();WriteRecord(Claim(p,Key(args)),args,task);File.WriteAllLines(Pending(p,task),new[]{"REVIEW","compose-text.ps1"});return task;
    }
    static void Existing(string p)
    {
        var h=Handoff(RequestId());var s=Saved(RequestId());var c=Composition(RequestId());
        string hid=Reserve(p,h),sid=Reserve(p,s),cid=Reserve(p,c);
        Check(new[]{hid,sid,cid}.Distinct().Count()==3 && new[]{hid,sid,cid}.All(QueueStore.ValidId),"Unique reviewed jobs absent");
        var before=Capture(p);var all=new[]{h,s,c};var ids=new[]{hid,sid,cid};
        for(int i=0;i<all.Length;i++){
            Observe(p,all[i],"claimed",ids[i]);Status(Lookup(p,all[i]),all[i],"claimed",ids[i],"pending_approval","approve_in_studio");
            var reordered=all[i].Reverse().ToDictionary(x=>x.Key,x=>x.Value);
            Status(Lookup(p,reordered,true),all[i],"claimed",ids[i],"pending_approval","approve_in_studio");
        }
        Status(Lookup(p,h,false,true),h,"claimed",hid,"pending_approval","approve_in_studio");
        Denied(Lookup(p,c,true,true),"Split composition exposed reservation",cid);
        Same(before,p,"Valid claimed lookups");
        // Existing accepted terminal rows can be observed without treating the
        // status as a receipt. No native command or effect is executed here.
        foreach(string terminal in new[]{"completed","failed","interrupted"}){
            string terminalPath=History(p,cid,terminal);File.Move(Pending(p,cid),terminalPath);before=Capture(p);
            Status(Lookup(p,c),c,"claimed",cid,terminal,"review_result");Same(before,p,"Terminal state "+terminal);
            File.Move(terminalPath,Pending(p,cid));
        }
        // No resolution of now-deleted project, preset, checklist, input file or output path.
        string settings=Path.Combine(p,"data","settings");
        File.Delete(Path.Combine(settings,"mcp-scope.txt"));File.Delete(Path.Combine(settings,"mcp-handoff-presets.json"));
        File.Delete(Path.Combine(p,"checklist.json"));File.Delete(Path.Combine(p,"data","private","mcp-checklists","default.release.json"));
        before=Capture(p);
        for(int i=0;i<all.Length;i++)Status(Lookup(p,all[i]),all[i],"claimed",ids[i],"pending_approval","approve_in_studio");
        foreach(var changed in new[]{With(h,"report","other.json"),With(h,"project","default"),With(h,"folder","../not-a-real-path"),
            With(s,"preset","other"),With(c,"suffix"," different"),Saved(Key(h)),Composition(Key(h)),Handoff(Key(s))})
            Denied(Lookup(p,changed),"Changed method/field fingerprint accepted",changed.ContainsKey("project")&&Key(changed)==Key(s)?sid:Key(changed)==Key(c)?cid:hid);
        Same(before,p,"Mutable inputs and conflicts");
        // Accepted explicit states only, no receipts and no permission inference.
        var q=new QueueStore(p);File.Move(Pending(p,hid),Running(p,hid));before=Capture(p);
        Status(Lookup(p,h),h,"claimed",hid,"running","wait_for_status");Same(before,p,"Running lookup");
        // A running job and valid cancel marker are fixture data only.
        Check(q.Request(hid,"cancel"),"Fixture cancel marker missing");before=Capture(p);
        Status(Lookup(p,h),h,"claimed",hid,"stopping","wait_for_status");Same(before,p,"Stopping lookup");
        q.Finish(Running(p,hid),"cancelled");before=Capture(p);
        Status(Lookup(p,h),h,"claimed",hid,"cancelled","review_result");Same(before,p,"Terminal lookup");
        Check(q.DeleteHistory(hid,"cancelled"),"Fixture history not pruned");before=Capture(p);
        Status(Lookup(p,h),h,"claimed",hid);Same(before,p,"Pruned lookup");
        File.WriteAllLines(Pending(p,cid),new[]{"REVIEW","verify-handoff.ps1"});before=Capture(p);
        Status(Lookup(p,c),c,"claimed",cid);Same(before,p,"Wrong kind lookup");
        File.WriteAllLines(Running(p,sid),new[]{"REVIEW","verify-handoff.ps1"});before=Capture(p);
        Status(Lookup(p,s),s,"claimed",sid);Same(before,p,"Ambiguous queue lookup");File.Delete(Running(p,sid));
        // Existing decision mutex contention: the reservation ID is known but the
        // queue may be changing. No state guess or second proposal is acceptable.
        var entered=new ManualResetEvent(false);var leave=new ManualResetEvent(false);Exception threadError=null;
        var guard=new Thread(()=>{
            try{using(var mutex=new Mutex(false,@"Local\ReflexCoreQueueDecision-"+sid)){
                if(!mutex.WaitOne(3000))throw new TimeoutException("Fixture decision lock unavailable");
                try{entered.Set();if(!leave.WaitOne(10000))throw new TimeoutException("Fixture decision lock not released");}finally{mutex.ReleaseMutex();}
            }}catch(Exception ex){threadError=ex;entered.Set();}
        });guard.IsBackground=true;guard.Start();
        try{
            Check(entered.WaitOne(5000)&&threadError==null,"Fixture mutex did not enter");
            before=Capture(p);
            var replies=Run(p,false,false,Tool(LookupName,s),Tool("get_task_result",Obj("task_id",sid)),
                Tool(Method(s),Without(s,"method")));
            Status(replies[2],s,"claimed",sid);
            Denied(replies[3],"Contended direct receipt claimed success");
            Equal("busy",Field(Dict(replies[3]["_meta"]),"reflexcore/queue_decision"),"Direct receipt contention");
            var replay=Result(replies[4]);
            Equal(sid,replay["task_id"],"Contended replay identity");
            Equal("unknown",replay["state"],"Contended replay state");
            Equal("check_in_studio",replay["next_action"],"Contended replay recovery");
            Same(before,p,"Contended queue lookup and replay");
        }
        finally{leave.Set();Check(guard.Join(5000),"Fixture mutex thread did not finish");entered.Dispose();leave.Dispose();}
        Check(threadError==null,"Fixture mutex threw");NoEffects(p);
    }
    static void InvalidArgs(string p)
    {
        var h=Handoff(RequestId());string id=Reserve(p,h);var c=Composition(Key(h));var s=Saved(Key(h));
        var invalid=new List<Dictionary<string,object>>();
        foreach(string value in new[]{"",new string('0',32),new string('A',32),Guid.NewGuid().ToString(),"../foreign"})invalid.Add(With(h,"submission_id",value));
        invalid.Add(With(h,"submission_id",123));invalid.Add(With(h,"submission_id",null));invalid.Add(Without(h,"submission_id"));
        invalid.Add(With(h,"method","submit_practice"));invalid.Add(With(h,"method","get_task_result"));invalid.Add(With(h,"method",1));invalid.Add(Without(h,"method"));
        foreach(var args in new[]{h,c,s}){
            invalid.Add(With(args,"unexpected","field"));invalid.Add(With(args,"task_id",id));invalid.Add(With(args,"arguments",Obj()));
            foreach(string field in args.Keys.Where(x=>x!="method"&&x!="submission_id")){
                invalid.Add(Without(args,field));invalid.Add(With(args,field,null));invalid.Add(With(args,field,42));invalid.Add(With(args,field," "));invalid.Add(With(args,field,new string('x',2049)));
            }
        }
        invalid.Add(With(h,"preset","release"));invalid.Add(With(s,"folder","folder"));invalid.Add(With(c,"report","report.json"));invalid.Add(With(c,"second_destination",42));
        var before=Capture(p);foreach(var args in invalid)Denied(Lookup(p,args),"Malformed lookup accepted",id);Same(before,p,"Invalid inputs");
        var observe=typeof(QueueStore).GetMethod("ObserveMcpSubmission",BindingFlags.Instance|BindingFlags.Public|BindingFlags.NonPublic);
        var q=new QueueStore(p);foreach(var pair in new[]{new[]{"bad",Fingerprint(h)},new[]{new string('0',32),Fingerprint(h)},new[]{Key(h),new string('A',64)},new[]{Key(h),"bad"}}){
            bool rejected=false;try{observe.Invoke(q,new object[]{pair[0],pair[1]});}catch(TargetInvocationException ex){rejected=ex.InnerException is ArgumentException;}
            Check(rejected,"Invalid direct observation identity accepted");
        }
        Same(before,p,"Invalid direct observation");
        Status(Lookup(p,h),h,"claimed",id,"pending_approval","approve_in_studio");
        // Bad RUN-like row with same exact task ID and expected kind cannot be
        // evidence of the original REVIEW-only reserved publication.
        File.WriteAllLines(Pending(p,id),new[]{"RUN","verify-handoff.ps1"});before=Capture(p);
        Status(Lookup(p,h),h,"claimed",id);Same(before,p,"Foreign RUN row");
        // Untrusted receipt text cannot turn an observation into a result claim.
        File.Delete(Pending(p,id));File.WriteAllLines(History(p,id,"completed"),new[]{"REVIEW","verify-handoff.ps1","{}"});before=Capture(p);
        Status(Lookup(p,h),h,"claimed",id);Same(before,p,"Malformed terminal row");
        if(Path.DirectorySeparatorChar=='\\'){
            File.WriteAllLines(History(p,id,"completed"),new[]{"REVIEW","verify-handoff.ps1","{malformed}"});before=Capture(p);
            Status(Lookup(p,h),h,"claimed",id);Same(before,p,"Malformed terminal JSON");
        }
    }
    static void StageAndClaims(string p)
    {
        var h=Handoff(RequestId());string id=Id();WriteRecord(Stage(p,Key(h)),h,id);
        // Even a coincidentally present matching job cannot prove publication
        // while only the staging record is visible.
        File.WriteAllLines(Pending(p,id),new[]{"REVIEW","verify-handoff.ps1"});
        var before=Capture(p);Observe(p,h,"staged",id);Status(Lookup(p,h),h,"staged",id);Same(before,p,"Complete stage");
        Denied(Lookup(p,With(h,"report","other.json")),"Conflicting staged identity",id);Same(before,p,"Stage conflict");
        WriteRecord(Claim(p,Key(h)),h,id);before=Capture(p);
        Observe(p,h,"unavailable",null);Status(Lookup(p,h),h,"unavailable",null);Same(before,p,"Both records");
        File.Delete(Claim(p,Key(h)));File.Delete(Stage(p,Key(h)));File.Delete(Pending(p,id));
        string valid=Record(h,id);
        foreach(string corrupt in new[]{"",valid.Substring(0,40),valid+"\n",valid+" extra",new string('x',257),valid.Replace(Key(h),RequestId()),valid.Replace(id,"not-a-task-id"),valid.Replace(Fingerprint(h),new string('A',64))}){
            foreach(string path in new[]{Stage(p,Key(h)),Claim(p,Key(h))}){
                File.WriteAllText(path,corrupt,Encoding.ASCII);before=Capture(p);
                Observe(p,h,"unavailable",null);Status(Lookup(p,h),h,"unavailable",null);Same(before,p,"Malformed record");File.Delete(path);
            }
        }
        // Invalid UTF8 and wrong filesystem types are not proof of absence.
        File.WriteAllBytes(Claim(p,Key(h)),new byte[]{0xff,0xff});before=Capture(p);
        Status(Lookup(p,h),h,"unavailable",null);Same(before,p,"Invalid bytes");File.Delete(Claim(p,Key(h)));
        Directory.CreateDirectory(Claim(p,Key(h)));before=Capture(p);Status(Lookup(p,h),h,"unavailable",null);Same(before,p,"Non-file claim");Directory.Delete(Claim(p,Key(h)));
        // A claimed identity without a matching queue row never induces replay.
        WriteRecord(Claim(p,Key(h)),h,id);before=Capture(p);
        Status(Lookup(p,h),h,"claimed",id);Same(before,p,"Claim without queue publication");
        string lockPath=Path.Combine(Ledger(p),"ledger.lock");File.WriteAllText(lockPath,"",Encoding.ASCII);before=Capture(p);
        // Existing writer's ledger mutex is not taken, touched or waited on.
        using(var held=new FileStream(lockPath,FileMode.Open,FileAccess.ReadWrite,FileShare.None)){
            Observe(p,h,"claimed",id);Status(Lookup(p,h),h,"claimed",id);
        }
        Same(before,p,"Writer-held reservation lock");
        // Selected record may be mid-publication. Writer-exclusive access fails
        // closed; no repair/retry/reserve. Native Windows sharing tested by CI.
        foreach(string path in new[]{Claim(p,Key(h)),Stage(p,Key(h))}){
            if(!File.Exists(path))File.Move(Claim(p,Key(h)),path);
            before=Capture(p);
            using(var held=new FileStream(path,FileMode.Open,FileAccess.ReadWrite,FileShare.None)){
                Observe(p,h,"unavailable",null);Status(Lookup(p,h),h,"unavailable",null);
            }
            Same(before,p,"Writer-held selected record");
        }
        File.Delete(Stage(p,Key(h)));before=Capture(p);Status(Lookup(p,h),h,"not_observed",null);Same(before,p,"Disappeared stage");NoEffects(p);
    }
    static void Capacity(string p)
    {
        var h=Handoff(RequestId());string id=Id();WriteRecord(Claim(p,Key(h)),h,id);
        // Cheap valid opaque claims only; no callback, no 4K queue jobs.
        for(int i=1;i<4096;i++){
            var args=Handoff(RequestId());WriteRecord(Claim(p,Key(args)),args,Id());
        }
        var before=Capture(p);Status(Lookup(p,h),h,"claimed",id);
        var unknown=Handoff(RequestId());Status(Lookup(p,unknown),unknown,"not_observed",null);
        Observe(p,h,"claimed",id);Observe(p,unknown,"not_observed",null);
        Same(before,p,"Full ledger read");Equal(4096,Directory.GetFileSystemEntries(Ledger(p)).Length,"Lookup altered capacity or created lock");
    }
    static void Linked(string linkedRoot,string fileLinkRoot)
    {
        // Entry is intentionally a path through an owned ancestor link; never
        // write through it. Writes use the physical owned target instead.
        string physical=NewRoot("owned-target/runtime");var h=Handoff(RequestId());string id=Id();WriteRecord(Claim(physical,Key(h)),h,id);
        Check((File.GetAttributes(Path.GetDirectoryName(linkedRoot))&FileAttributes.ReparsePoint)!=0,"Missing owned ancestor link");
        var before=Capture(physical);Observe(linkedRoot,h,"unavailable",null);Status(Lookup(linkedRoot,h),h,"unavailable",null);Same(before,physical,"Linked ancestor");
        if(fileLinkRoot!="-"){
            var f=Handoff(new string('1',32));string froot=NewRoot("linked-claim-runtime");
            Check(Path.GetFullPath(fileLinkRoot)==froot,"Unexpected linked-claim root");
            string target=Path.Combine(root,"owned-claim-target");File.WriteAllText(target,Record(f,id),Encoding.ASCII);
            Check((File.GetAttributes(Claim(froot,Key(f)))&FileAttributes.ReparsePoint)!=0,"Missing owned file link");
            before=Capture(froot);Observe(froot,f,"unavailable",null);Status(Lookup(froot,f),f,"unavailable",null);Same(before,froot,"Linked record");
            Equal(Record(f,id),File.ReadAllText(target),"Linked record target changed");
        }
        // No MCP gate for a nonexistent runtime; observation itself still must
        // distinguish invalid root from an existing root with an absent ledger.
        string missing=Path.Combine(root,"missing-runtime");Observe(missing,h,"unavailable",null);
        Check(!Directory.Exists(missing),"Observation created a missing runtime");
        string fileRoot=Path.Combine(root,"not-directory");File.WriteAllText(fileRoot,"fixture");Observe(fileRoot,h,"unavailable",null);Equal("fixture",File.ReadAllText(fileRoot),"Observation changed invalid root");
    }
    public static void Execute(string scratch,string linkedRoot,string linkedFileRoot)
    {
        Begin(scratch);Empty(NewRoot("empty"));Existing(NewRoot("existing"));InvalidArgs(NewRoot("invalid-args"));StageAndClaims(NewRoot("claims"));Capacity(NewRoot("capacity"));Linked(linkedRoot,linkedFileRoot);
        Console.WriteLine("PASS: "+checks+" read-only submission identity, MCP framing, queue state and no-write boundary checks. No worker effects.");
    }
    public static int Main(string[] args)
    {
        try{if(args.Length!=3)throw new ArgumentException("Use an owned fixture root and link paths");Execute(args[0],args[1],args[2]);return 0;}
        catch(Exception e){Console.Error.WriteLine(e);return 1;}
    }
}
