// Exercise the real stdio handler and independent build callbacks. No worker,
// Studio process, native binary or existing settings are opened.
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Web.Script.Serialization;
using ReflexCore.Bridge;

static class RuntimeBuildBindingFixture
{
    static readonly JavaScriptSerializer Json=new JavaScriptSerializer();
    static int checks;
    static void Check(bool value,string label){ checks++; if(!value)throw new InvalidOperationException(label); }
    static void Equal(object expected,object actual,string label){ Check(Object.Equals(expected,actual),label+": expected "+expected+", observed "+actual); }
    static Dictionary<string,object> Dict(object value){ return (Dictionary<string,object>)value; }
    static string Build(string state){return Json.Serialize(new {build=state,worktree_recovery_test="verified"});}
    static string Scoped(string state){return Json.Serialize(new {release_build=state,worktree_recovery_test="verified",binding="fixture-target"});}
    static Dictionary<string,object> Call(string root, bool split,bool developer,bool enabled,Dictionary<string,object> args,
        Func<string> legacy,Func<string,string,string,Dictionary<string,object>,string> scoped,Func<string> runtime)
    {
        Directory.CreateDirectory(root);
        var settings=Path.Combine(root,"data","settings");
        Directory.CreateDirectory(settings);
        if(enabled)File.WriteAllText(Path.Combine(settings,"mcp.enabled"),"on");
        var input=new StringReader("{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-06-18\"}}\n"+
            "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n"+
            Json.Serialize(new {jsonrpc="2.0",id=2,method="tools/call",@params=new {name="get_validation_evidence",arguments=args}})+"\n");
        var output=new StringWriter();
        TextReader oldIn=Console.In; TextWriter oldOut=Console.Out;
        try {
            Console.SetIn(input); Console.SetOut(output);
            McpServer.Run(root,legacy,developer,scoped,split,runtime);
        } finally { Console.SetIn(oldIn); Console.SetOut(oldOut); }
        var lines=output.ToString().Split(new[]{'\r','\n'},StringSplitOptions.RemoveEmptyEntries);
        Equal(2,lines.Length,"exact RPC response count");
        var reply=Dict(Json.DeserializeObject(lines[1]));
        Equal(2,reply["id"],"call response ID");
        Check(!reply.ContainsKey("error"),"unexpected RPC error");
        Check(!Directory.Exists(Path.Combine(root,"data","bridge")),"read-only evidence created the queue");
        return Dict(reply["result"]);
    }
    static void Case(string root,string name,string target,string expectedRuntime,Func<string> readRuntime,bool split=false,bool explicitScope=true)
    {
        var args=explicitScope?new Dictionary<string,object>{{"cwd","fixture-approved-worktree"},{"branch","fixture-branch"}}:new Dictionary<string,object>();
        int legacyCalls=0,scopedCalls=0,runtimeCalls=0;
        var result=Call(Path.Combine(root,name),split,true,true,args,
            ()=>{legacyCalls++;return Build(target);},
            (method,session,scope,received)=>{
                scopedCalls++;
                Equal("get_validation_evidence",method,"scoped method"); Equal("auto",session,"scoped session"); Equal("bridge",scope,"scoped bridge");
                Equal(args.Count,received.Count,"original arguments");
                if(explicitScope){Equal(args["cwd"],received["cwd"],"original cwd");Equal(args["branch"],received["branch"],"original branch");}
                return Scoped(target);
            },readRuntime==null?null:(Func<string>)(()=>{runtimeCalls++;return readRuntime();}));
        Check(!result.ContainsKey("isError"),"evidence rejected");
        var evidence=Dict(result["structuredContent"]);
        Equal(target,evidence["build"],name+": target build");
        Equal(expectedRuntime,evidence["runtime_build"],name+": runtime build");
        Equal(split?"incompatible_queue":"same_installation",evidence["runtime_composition"],name+": composition guard");
        Equal("release",evidence["profile"],"profile retained");
        if(explicitScope||split){
            Equal(0,legacyCalls,"scoped request did not read launcher target");
            Equal(1,scopedCalls,"scope read once");
            Equal(readRuntime==null?0:1,runtimeCalls,"independent runtime read");
            Equal("fixture-target",evidence["binding"],"target binding retained");
        }else{
            Equal(1,legacyCalls,"legacy no-args read once");
            Equal(0,scopedCalls,"legacy no-args did not resolve alternate worktree");
            Equal(0,runtimeCalls,"legacy no-args did not repeat local build inspection");
            Check(!evidence.ContainsKey("binding"),"legacy no-args gained target binding");
        }
    }
    static int Main(string[] argv)
    {
        if(argv.Length!=1 || !Directory.Exists(argv[0]) || !File.Exists(Path.Combine(argv[0],"fixture.owned")))throw new ArgumentException("Use an owned scratch fixture");
        string root=argv[0];
        Case(root,"target-fresh-runtime-stale","matching","stale",()=>Build("stale"));
        Case(root,"target-stale-runtime-fresh","stale","matching",()=>Build("matching"));
        Case(root,"no-runtime-delegate","matching","unknown",null);
        Case(root,"runtime-missing-build","matching","unknown",()=>"{}");
        Case(root,"runtime-unrecognized-build","matching","unknown",()=>Build("cached"));
        Case(root,"runtime-invalid-packet","matching","unknown",()=>"not json");
        Case(root,"runtime-unavailable","matching","unknown",()=>{throw new IOException("fixture unavailable");});
        Case(root,"legacy-local-no-args","matching","matching",()=>Build("stale"),false,false);
        Case(root,"legacy-local-stale","stale","stale",null,false,false);
        Case(root,"split-no-args","matching","stale",()=>Build("stale"),true,false);
        Case(root,"split-explicit","stale","matching",()=>Build("matching"),true,true);
        int forbiddenCalls=0;
        var noArgs=new Dictionary<string,object>();
        Func<string> probe=()=>{forbiddenCalls++;return Build("matching");};
        var off=Call(Path.Combine(root,"disabled"),false,true,false,noArgs,probe,null,probe);
        Equal(true,off["isError"],"disabled MCP cannot read evidence");
        var regular=Call(Path.Combine(root,"non-developer"),false,false,true,noArgs,probe,null,probe);
        Equal(true,regular["isError"],"non-developer cannot read evidence");
        Equal(0,forbiddenCalls,"denied calls never ran build callbacks");
        Console.WriteLine("PASS: "+checks+" independent runtime/target and unchanged permission checks.");
        return 0;
    }
}
