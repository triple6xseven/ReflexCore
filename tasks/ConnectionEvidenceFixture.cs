// Owned inert roots only. No Studio process, queue worker, input or real accounts.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text;
using System.Text.RegularExpressions;
using System.Web.Script.Serialization;
using ReflexCore.Bridge;

public static class ConnectionEvidenceFixture
{
    static readonly JavaScriptSerializer Json=new JavaScriptSerializer();
    static readonly string Revision=new string('a',40), OtherRevision=new string('b',40);
    static readonly string[] PacketFields={"schema","connection_instance","runtime_composition","mcp_source_state","runtime_revision","runtime_revision_state","developer_tools"};
    static int checks;
    static string root;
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
    static string NewRoot(string name)
    {
        string p=Path.Combine(root,name);
        Directory.CreateDirectory(Path.Combine(p,"data","settings"));
        File.WriteAllText(Path.Combine(p,"fixture.owned"),"fixture only");
        File.WriteAllText(Path.Combine(p,"data","settings","mcp.enabled"),"on");
        return p;
    }
    static string Stamp(string p){return Path.Combine(p,"SOURCE-REVISION.txt");}
    static void WriteStamp(string p,string value){File.WriteAllBytes(Stamp(p),Encoding.UTF8.GetBytes(value));}
    static void NoEffects(string p)
    {
        Check(!Directory.Exists(Path.Combine(p,"data","bridge")) &&
              !Directory.Exists(Path.Combine(p,"data","private")), "Connection evidence created queue or private data");
    }

    // Exercise the real MCP framing and enable check, not a bespoke test decoder.
    // The existing six-param overload deliberately represents an unknown source
    // callback; the seventh passes exact synthetic source observations.
    static Dictionary<int,Dictionary<string,object>> Run(string p,bool developer,bool split,Func<string> source,bool legacy,params Dictionary<string,object>[] commands)
    {
        var lines=new List<string>();
        lines.Add(Json.Serialize(Obj("jsonrpc","2.0","id",1,"method","initialize","params",Obj("protocolVersion","2025-06-18"))));
        lines.Add(Json.Serialize(Obj("jsonrpc","2.0","method","notifications/initialized")));
        for(int i=0;i<commands.Length;i++){
            commands[i]["jsonrpc"]="2.0";commands[i]["id"]=i+2;lines.Add(Json.Serialize(commands[i]));
        }
        var previousIn=Console.In;var previousOut=Console.Out;
        var writer=new StringWriter();
        try{
            Console.SetIn(new StringReader(String.Join("\n",lines)+"\n"));
            Console.SetOut(writer);
            if(legacy)McpServer.Run(p,null,developer,null,split,null);
            else{
                Type[] types={typeof(string),typeof(Func<string>),typeof(bool),typeof(Func<string,string,string,Dictionary<string,object>,string>),typeof(bool),typeof(Func<string>),typeof(Func<string>)};
                var run=typeof(McpServer).GetMethod("Run",BindingFlags.Public|BindingFlags.Static,null,types,null);
                if(run==null)throw new InvalidOperationException("Connection-evidence Run overload missing");
                run.Invoke(null,new object[]{p,null,developer,null,split,null,source});
            }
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
    static Dictionary<string,object> List(){return Obj("method","tools/list","params",Obj());}
    static Dictionary<string,object> Tool(string name,Dictionary<string,object> arguments){return Obj("method","tools/call","params",Obj("name",name,"arguments",arguments));}
    static Dictionary<string,object> Evidence(){return Tool("get_connection_evidence",Obj());}
    static Dictionary<string,object> Packet(Dictionary<string,object> result,string source,string revision,string revisionState,bool developer,bool split)
    {
        Check(!IsError(result),"Connection evidence returned tool error");
        var packet=Dict(Dict(result["structuredContent"])["packet"]);
        Check(packet.Keys.OrderBy(x=>x,StringComparer.Ordinal).SequenceEqual(PacketFields.OrderBy(x=>x,StringComparer.Ordinal)),"Evidence packet exposed unexpected or missing fields");
        string id=Field(packet,"connection_instance") as string;
        Guid parsed;
        Check(Guid.TryParseExact(id,"N",out parsed) && parsed!=Guid.Empty && parsed.ToString("N")==id,"Noncanonical connection instance");
        Equal("reflexcore.connection.evidence.v1",packet["schema"],"schema");
        Equal(split?"incompatible_queue":"same_installation",packet["runtime_composition"],"runtime composition");
        Equal(source,packet["mcp_source_state"],"source evidence state");
        Equal(revision,packet["runtime_revision"],"declared runtime revision");
        Equal(revisionState,packet["runtime_revision_state"],"revision evidence state");
        Equal(developer,packet["developer_tools"],"developer setting");
        return packet;
    }
    static void Catalogue(Dictionary<string,object> result,bool developer,bool split)
    {
        var tools=((object[])result["tools"]).Select(Dict).ToArray();
        Equal((developer?24:13)-(split?1:0),tools.Length,"tool count");
        var row=tools.Single(x=>Object.Equals(x["name"],"get_connection_evidence"));
        Check(Object.Equals(Dict(row["annotations"])["readOnlyHint"],true),"Evidence is not advertised read-only");
        var input=Dict(row["inputSchema"]);
        Check(Object.Equals(input["additionalProperties"],false) && Dict(input["properties"]).Count==0 &&
            ((object[])input["required"]).Length==0,"Evidence input must be empty and closed");
        var output=Dict(row["outputSchema"]);
        var packet=Dict(Dict(output["properties"])["packet"]);
        Check(Dict(packet["properties"]).Keys.OrderBy(x=>x,StringComparer.Ordinal)
            .SequenceEqual(PacketFields.OrderBy(x=>x,StringComparer.Ordinal)),"Evidence output schema field mismatch");
        Check(((object[])packet["required"]).Cast<string>().OrderBy(x=>x,StringComparer.Ordinal)
            .SequenceEqual(PacketFields.OrderBy(x=>x,StringComparer.Ordinal)),"Evidence schema required fields mismatch");
        Check(Object.Equals(packet["additionalProperties"],false),"Evidence output packet is not closed");
        Check(tools.Any(x=>Object.Equals(x["name"],"submit_composition"))==!split,"Evidence changed split composition exposure");
        Check(tools.Any(x=>Object.Equals(x["name"],"press_control"))==developer,"Evidence changed developer-only probe exposure");
        foreach(var name in new[]{"get_shared_controls","press_shared_button","get_window_observation"})
            Equal(developer?1:0,tools.Count(x=>Object.Equals(x["name"],name)),"Unexpected exposure of "+name);
    }

    static void DirectTests(string linkedRoot,string linkedStamp)
    {
        string p=NewRoot("direct");WriteStamp(p,Revision);
        // Same server repeats the advisory evidence read. Neither tools/list,
        // unrelated list_projects, nor rejected arguments invoke its callback.
        int calls=0;
        var first=Run(p,false,false,()=>{calls++;return "matching_loaded_source";},false,
            List(),Tool("list_projects",Obj()),Tool("get_connection_evidence",Obj("extra","not allowed")),Evidence(),Evidence());
        Catalogue(first[2],false,false);
        Check(IsError(first[4]),"Unknown argument was accepted");
        var a=Packet(first[5],"matching_loaded_source",Revision,"declared",false,false);
        var b=Packet(first[6],"matching_loaded_source",Revision,"declared",false,false);
        Equal(a["connection_instance"],b["connection_instance"],"Instance rotated on repeat evidence read");
        Equal(2,calls,"Non-evidence request sampled callback");
        var fresh=Run(p,true,true,()=>"stale_or_unavailable",false,List(),Evidence(),
            Tool("get_control_state",Obj("ticket",a["connection_instance"])));
        Catalogue(fresh[2],true,true);
        var c=Packet(fresh[3],"stale_or_unavailable",Revision,"declared",true,true);
        Check(!Object.Equals(a["connection_instance"],c["connection_instance"]),"Connection instance reused after restart");
        // A syntactically valid old connection ID is not a Studio receipt.
        // An unarmed owned root may echo a read-only ticket query, never grant it.
        var unarmed=Dict(Dict(fresh[4]["structuredContent"])["packet"]);
        Check(unarmed.Count==3 && Object.Equals(Field(unarmed,"state"),"unavailable") &&
            Object.Equals(Field(unarmed,"ticket"),a["connection_instance"]) &&
            Object.Equals(Field(unarmed,"next_action"),"check_ticket_in_studio"),
            "Old connection ID was presented as an armed or completed Studio ticket");
        NoEffects(p);
        // Preserve the old constructor/Run path; absence or invalid callback is
        // advisory unknown, never an exception or an arbitrary value leak.
        var old=Run(p,false,false,null,true,Evidence());
        Packet(old[2],"unknown",Revision,"declared",false,false);
        foreach(Func<string> callback in new Func<string>[]{
            null,()=>null,()=>"",()=>"matching_loaded_source\n",()=>"/owned/private-fixture-token",()=>{throw new IOException("private-fixture-token");}
        }){
            var result=Run(p,false,false,callback,false,Evidence())[2];
            Packet(result,"unknown",Revision,"declared",false,false);
            Check(!Json.Serialize(result).Contains("private-fixture-token"),"Invalid callback content leaked");
        }
        // Missing and malformed stamp are unknown in both classifications.
        File.Delete(Stamp(p));
        Packet(Run(p,false,true,()=>"unknown",false,Evidence())[2],"unknown","unknown","unknown",false,true);
        foreach(string value in new[]{Revision+"\n",Revision+"\r\n"}){
            WriteStamp(p,value);
            Packet(Run(p,false,false,()=> "matching_loaded_source",false,Evidence())[2],"matching_loaded_source",Revision,"declared",false,false);
        }
        foreach(string value in new[]{"",Revision.ToUpperInvariant()," "+Revision,Revision+" ",Revision+"\r",Revision+"\n\n",
            Revision+"\r\n\n","\ufeff"+Revision,Revision.Substring(1),Revision+"x",Revision+"\nextra",new string('a',10000),new string('\u00e9',40)}){
            WriteStamp(p,value);
            Packet(Run(p,true,false,()=> "stale_or_unavailable",false,Evidence())[2],"stale_or_unavailable","unknown","unknown",true,false);
        }
        File.Delete(Stamp(p));Directory.CreateDirectory(Stamp(p));
        Packet(Run(p,false,false,null,false,Evidence())[2],"unknown","unknown","unknown",false,false);
        Directory.Delete(Stamp(p),false);
        if(!String.IsNullOrEmpty(linkedRoot))
            Packet(Run(linkedRoot,false,false,()=> "matching_loaded_source",false,Evidence())[2],"matching_loaded_source","unknown","unknown",false,false);
        if(!String.IsNullOrEmpty(linkedStamp))
            Packet(Run(linkedStamp,false,false,null,false,Evidence())[2],"unknown","unknown","unknown",false,false);

        // A disabled MCP runtime cannot sample even an otherwise valid callback.
        File.Delete(Path.Combine(p,"data","settings","mcp.enabled"));
        calls=0;
        var off=Run(p,false,false,()=>{calls++;return "matching_loaded_source";},false,List(),Evidence());
        Catalogue(off[2],false,false);
        Check(IsError(off[3]) && calls==0,"Disabled MCP bypassed its enable gate");
        string enabled=Path.Combine(p,"data","settings","mcp.enabled");
        File.WriteAllText(enabled,"on");
        calls=0;
        var toggled=Run(p,false,false,()=>{
            calls++;
            File.Delete(enabled);
            return "matching_loaded_source";
        },false,Evidence());
        Check(calls==1 && IsError(toggled[2]) && Field(toggled[2],"structuredContent")==null,
            "MCP disabled during evidence sampling still returned a packet");
        NoEffects(p);
    }

    // Production Windows PowerShell launcher, copied to owned synthetic roots.
    // This verifies the actual startup source pin and callback after an on-disk
    // source edit, without connecting to any installed server/Studio/session.
    sealed class Client:IDisposable
    {
        Process process;
        int serial;
        static string Quote(string s){return "\""+s+"\"";}
        public Client(string launcher,string runtime,bool developer)
        {
            string windows=Environment.GetFolderPath(Environment.SpecialFolder.Windows);
            string arguments="-NoLogo -NoProfile -NonInteractive -File "+Quote(Path.Combine(launcher,"tools","ReflexCore-Mcp.ps1"));
            if(developer)arguments+=" -DeveloperTools";
            if(runtime!=null)arguments+=" -RuntimeRoot "+Quote(runtime);
            var info=new ProcessStartInfo(Path.Combine(windows,"System32","WindowsPowerShell","v1.0","powershell.exe"),arguments);
            info.WorkingDirectory=launcher;info.CreateNoWindow=true;info.UseShellExecute=false;
            info.RedirectStandardInput=true;info.RedirectStandardOutput=true;info.RedirectStandardError=true;
            info.EnvironmentVariables["CODEX_HOME"]=Path.Combine(launcher,"owned-codex-home");
            process=Process.Start(info);
            try{
                Method("initialize",Obj("protocolVersion","2025-06-18"),false);
                Method("notifications/initialized",Obj(),true);
            }catch{Dispose();throw;}
        }
        public Dictionary<string,object> Method(string method,Dictionary<string,object> fields,bool notification=false)
        {
            var body=Obj("jsonrpc","2.0","method",method,"params",fields);
            if(!notification)body["id"]=++serial;
            process.StandardInput.WriteLine(Json.Serialize(body));process.StandardInput.Flush();
            if(notification)return null;
            var read=process.StandardOutput.ReadLineAsync();
            if(!read.Wait(12000) || read.Result==null)throw new IOException("Missing owned launcher reply: "+method);
            var packet=Dict(Json.DeserializeObject(read.Result));
            Check(!packet.ContainsKey("error") && Object.Equals(packet["id"],serial),"Invalid launcher envelope");
            return Dict(packet["result"]);
        }
        public Dictionary<string,object> Evidence(){return Method("tools/call",Obj("name","get_connection_evidence","arguments",Obj()));}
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
    static void CopyLauncher(string p,string sourceTools)
    {
        string dest=Path.Combine(p,"tools");
        Directory.CreateDirectory(dest);
        Directory.CreateDirectory(Path.Combine(p,"owned-codex-home"));
        foreach(string f in new[]{"ReflexCore-Mcp.ps1","ReflexCore-Mcp.cs","ReflexCore-Queue.cs","ReflexCore-McpLab.cs","ReflexCore-OracleObservationProtocol.cs","ReflexCore-DevGuard.ps1","ReflexCore-DevCi.ps1"}){
            File.Copy(Path.Combine(sourceTools,f),Path.Combine(dest,f));
        }
    }
    static void NativeLauncher(string sourceTools)
    {
        string launcher=NewRoot("launcher"),runtime=NewRoot("runtime");
        CopyLauncher(launcher,sourceTools);CopyLauncher(runtime,sourceTools);
        WriteStamp(launcher,Revision);WriteStamp(runtime,OtherRevision);
        object instance,replacement;
        string compileInput=Path.Combine(launcher,"tools","ReflexCore-McpLab.cs");
        byte[] original=File.ReadAllBytes(compileInput);
        string enabled=Path.Combine(launcher,"data","settings","mcp.enabled");
        using(var client=new Client(launcher,null,false)){
            Catalogue(client.Method("tools/list",Obj()),false,false);
            var first=Packet(client.Evidence(),"matching_loaded_source",Revision,"declared",false,false);
            instance=first["connection_instance"];
            // Change a compilation dependency, not the MCP.cs hash itself.
            File.AppendAllText(compileInput,"\n// inert fixture edit\n");
            var second=Packet(client.Evidence(),"stale_or_unavailable",Revision,"declared",false,false);
            Equal(instance,second["connection_instance"],"Source change relabelled active connection");
        }
        WriteStamp(launcher,OtherRevision);
        using(var reconnect=new Client(launcher,null,false)){
            var fresh=Packet(reconnect.Evidence(),"matching_loaded_source",OtherRevision,"declared",false,false);
            replacement=fresh["connection_instance"];
            Check(!Object.Equals(instance,replacement),"Fresh launcher reused connection instance");
            // Roll back the *owned fixture's* files while B remains connected.
            // Discoverable tools and a valid A stamp cannot override MCP Off.
            File.Delete(enabled);
            File.WriteAllBytes(compileInput,original);
            WriteStamp(launcher,Revision);
            Catalogue(reconnect.Method("tools/list",Obj()),false,false);
            var off=reconnect.Evidence();
            Check(IsError(off) && Field(off,"structuredContent")==null,"Disabled connection exposed rollback evidence");
            NoEffects(launcher);
            File.WriteAllText(enabled,"on");
            var stale=Packet(reconnect.Evidence(),"stale_or_unavailable",Revision,"declared",false,false);
            Equal(replacement,stale["connection_instance"],"Disk rollback silently replaced the live server");
        }
        using(var restored=new Client(launcher,null,false)){
            var fresh=Packet(restored.Evidence(),"matching_loaded_source",Revision,"declared",false,false);
            Check(!Object.Equals(instance,fresh["connection_instance"]) &&
                !Object.Equals(replacement,fresh["connection_instance"]),"Restored source resurrected a prior connection");
        }
        using(var split=new Client(launcher,runtime,true)){
            Catalogue(split.Method("tools/list",Obj()),true,true);
            var first=Packet(split.Evidence(),"matching_loaded_source",OtherRevision,"declared",true,true);
            WriteStamp(runtime,OtherRevision+" ");
            var second=Packet(split.Evidence(),"matching_loaded_source","unknown","unknown",true,true);
            Equal(first["connection_instance"],second["connection_instance"],"Stamp change rotated connection instance");
        }
        NoEffects(launcher);NoEffects(runtime);
    }
    public static void Execute(string scratch,string sourceTools,string linkedRoot,string linkedStamp)
    {
        root=Path.GetFullPath(scratch);
        if(!File.Exists(Path.Combine(root,"fixture.owned")))throw new InvalidOperationException("Use an owned fixture");
        DirectTests(linkedRoot,linkedStamp);
        if(!String.IsNullOrEmpty(sourceTools))NativeLauncher(sourceTools);
        Console.WriteLine("PASS: "+checks+" read-only connection-evidence checks"+(String.IsNullOrEmpty(sourceTools)?" (exact server, no Windows launcher)":" including Windows launcher stdio")+". No queue effects.");
    }
    static int Main(string[] args)
    {
        Execute(args[0],args[1],args[2],args.Length>3?args[3]:null);
        return 0;
    }
}
