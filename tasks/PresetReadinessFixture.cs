// Read-only discovery of owned synthetic preset metadata. No submission,
// worker, Studio process, game or external application is invoked.
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Web.Script.Serialization;
using ReflexCore.Bridge;

static class PresetReadinessFixture
{
    static readonly JavaScriptSerializer Json=new JavaScriptSerializer();
    static string root;
    static int checks;
    static void Check(bool value,string label){ checks++; if(!value)throw new InvalidOperationException(label); }
    static void Equal(object expected,object actual,string label){Check(System.Object.Equals(expected,actual),label+": expected "+expected+", observed "+actual);}
    static Dictionary<string,object> Dict(object value){return (Dictionary<string,object>)value;}
    static string NewFixture(string name){string path=Path.Combine(root,name); if(Directory.Exists(path))throw new IOException("Fixture must be new"); Directory.CreateDirectory(path); return path;}
    static string Private(string path){return Path.Combine(path,"data","private");}
    static string Checklist(string path,string project,string preset){return Path.Combine(Private(path),"mcp-checklists",project+"."+preset+".json");}
    static void Setup(string path,Dictionary<string,string> projects,Dictionary<string,Dictionary<string,string>> presets)
    {
        string settings=Path.Combine(path,"data","settings");
        Directory.CreateDirectory(settings);
        Directory.CreateDirectory(Path.Combine(Private(path),"mcp-checklists"));
        File.WriteAllText(Path.Combine(settings,"mcp-projects.json"),Json.Serialize(projects));
        File.WriteAllText(Path.Combine(settings,"mcp-handoff-presets.json"),Json.Serialize(presets));
    }
    static void ListFile(string path,string project,string preset){File.WriteAllText(Checklist(path,project,preset),"synthetic metadata only; never read by discovery");}
    static Dictionary<string,object>[] Discover(string path,bool split=false)
    {
        var ctor=typeof(McpServer).GetConstructors(BindingFlags.Instance|BindingFlags.NonPublic).Single();
        var server=ctor.Invoke(new object[]{path,null,false,null,split,null});
        var call=typeof(McpServer).GetMethod("Call",BindingFlags.Instance|BindingFlags.NonPublic);
        var result=call.Invoke(server,new object[]{"list_projects",new Dictionary<string,object>()});
        return ((object[])Dict(Json.DeserializeObject(Json.Serialize(result)))["projects"]).Select(Dict).ToArray();
    }
    static Dictionary<string,object> Project(Dictionary<string,object>[] rows,string name){return rows.Single(row=>System.Object.Equals(row["project"],name));}
    static void Verify(Dictionary<string,object> row,bool available,Dictionary<string,string> expected)
    {
        Equal(5,row.Count,"project response shape (no private fields)");
        Equal("verify_handoff",row["capability"],"existing capability");
        Equal(available,row["available"],"existing project availability");
        var presets=((object[])row["presets"]).Cast<string>().ToArray();
        var names=expected.Keys.OrderBy(n=>n,StringComparer.OrdinalIgnoreCase).ToArray();
        Check(names.SequenceEqual(presets),"configured preset names changed or disappeared");
        var readiness=Dict(row["preset_readiness"]);
        Equal(names.Length,readiness.Count,"one status per configured name");
        foreach(string name in names)Equal(expected[name],readiness[name],"preset readiness "+name);
    }
    static void NoNewData(string path)
    {
        Check(!Directory.Exists(Path.Combine(Private(path),"mcp-submissions")),"discovery created a reservation ledger");
        Check(!Directory.Exists(Path.Combine(path,"data","bridge")),"discovery created queue data");
        Check(!Directory.Exists(Path.Combine(Private(path),"mcp-reports")),"discovery created reports directory");
    }
    static void Cases()
    {
        string path=NewFixture("cases"),project=Path.Combine(path,"project"),folder=Path.Combine(project,"folder");
        Directory.CreateDirectory(folder);
        File.WriteAllText(Path.Combine(project,"plain-file"),"fixture");
        string absent=Path.Combine(path,"absent-project");
        var names=new Dictionary<string,string>{{"ready","folder"},{"missing-folder","absent"},{"escaping","..\\outside"},
            {"missing-checklist","folder"},{"oversize","folder"},{"not-directory","plain-file"},{"checklist-dir","folder"},
            {"null-folder",null}};
        Setup(path,new Dictionary<string,string>{{"demo",project},{"absent",absent}},
            new Dictionary<string,Dictionary<string,string>>{{"demo",names},{"absent",new Dictionary<string,string>{{"release","."}}}});
        foreach(string name in new[]{"ready","missing-folder","escaping","not-directory","null-folder"})ListFile(path,"demo",name);
        using(var file=File.Create(Checklist(path,"demo","oversize")))file.SetLength(512*1024+1);
        Directory.CreateDirectory(Checklist(path,"demo","checklist-dir"));
        var expected=new Dictionary<string,string>{{"ready","available"},{"missing-folder","missing"},{"escaping","invalid"},
            {"missing-checklist","missing"},{"oversize","invalid"},{"not-directory","invalid"},{"checklist-dir","invalid"},
            {"null-folder","invalid"}};
        var before=File.ReadAllBytes(Checklist(path,"demo","ready"));
        foreach(bool split in new[]{false,true})
        {
            var rows=Discover(path,split);
            Equal(2,rows.Length,"configured projects lost");
            Verify(Project(rows,"demo"),true,expected);
            Verify(Project(rows,"absent"),false,new Dictionary<string,string>{{"release","missing"}});
            NoNewData(path);
        }
        Check(before.SequenceEqual(File.ReadAllBytes(Checklist(path,"demo","ready"))),"discovery modified checklist bytes");
        // Missing reports directory is allowed but must not be created by the read.
        // An existing regular file at that location cannot receive a report.
        string reports=Path.Combine(Private(path),"mcp-reports");
        File.WriteAllText(reports,"owned ordinary file");
        Equal("invalid",Dict(Project(Discover(path),"demo")["preset_readiness"])["ready"],"occupied report parent accepted");
        Equal("owned ordinary file",File.ReadAllText(reports),"discovery changed occupied report parent");
        File.Delete(reports);
        NoNewData(path);
        // Local repair becomes visible on the next read, without any implicit submit.
        Directory.CreateDirectory(Path.Combine(project,"absent"));
        ListFile(path,"demo","missing-checklist");
        var repaired=Dict(Project(Discover(path),"demo")["preset_readiness"]);
        Equal("available",repaired["missing-folder"],"repaired folder stayed missing");
        Equal("available",repaired["missing-checklist"],"repaired checklist stayed missing");
        NoNewData(path);
        // Preserve pre-existing owned queue and ledger bytes as well as avoiding new ones.
        string pending=Path.Combine(path,"data","bridge","pending"),ledger=Path.Combine(Private(path),"mcp-submissions");
        Directory.CreateDirectory(pending); Directory.CreateDirectory(ledger);
        string review=Path.Combine(pending,"owned.job"),claim=Path.Combine(ledger,"owned.claim");
        File.WriteAllText(review,"owned review sentinel"); File.WriteAllText(claim,"owned claim sentinel");
        Discover(path,true);
        Equal("owned review sentinel",File.ReadAllText(review),"existing review modified");
        Equal("owned claim sentinel",File.ReadAllText(claim),"existing claim modified");
        Equal(1,Directory.GetFileSystemEntries(pending).Length,"extra pending job");
        Equal(1,Directory.GetFileSystemEntries(ledger).Length,"extra reservation or lock");
        Check(!Directory.Exists(reports),"discovery created reports directory");
    }
    static void Budget()
    {
        string path=NewFixture("budget");
        var projects=new Dictionary<string,string>();
        var presets=new Dictionary<string,Dictionary<string,string>>();
        foreach(string project in new[]{"alpha","zeta"})
        {
            string folder=Path.Combine(path,project);
            Directory.CreateDirectory(folder);
            projects.Add(project,folder);
            var names=new Dictionary<string,string>();
            int count=project=="alpha"?40:30;
            for(int i=0;i<count;i++)names.Add("p"+i.ToString("D2"),".");
            presets.Add(project,names);
        }
        Setup(path,projects,presets);
        foreach(var project in presets)foreach(string name in project.Value.Keys)ListFile(path,project.Key,name);
        var rows=Discover(path);
        var first=presets["alpha"].Keys.ToDictionary(n=>n,n=>"available");
        var second=presets["zeta"].Keys.ToDictionary(n=>n,n=>Int32.Parse(n.Substring(1))<24?"available":"unavailable");
        Verify(Project(rows,"alpha"),true,first);
        Verify(Project(rows,"zeta"),true,second);
        // The global limit is neither per-project nor persistent across calls.
        Verify(Project(Discover(path,true),"zeta"),true,second);
        NoNewData(path);
    }
    static void Main(string[] args)
    {
        if(args.Length!=1)throw new ArgumentException("Use an owned Windows fixture directory");
        root=Path.GetFullPath(args[0]);
        if(!File.Exists(Path.Combine(root,"fixture.owned")))throw new InvalidOperationException("Use an owned fixture directory");
        Cases();Budget();
        Console.WriteLine("PASS: "+checks+" preset readiness/discovery assertions. No submission or worker effects.");
    }
}
