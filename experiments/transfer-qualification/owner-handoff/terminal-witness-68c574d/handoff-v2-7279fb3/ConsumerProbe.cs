using System;
using System.IO;
using System.Collections.Generic;
using System.Web.Script.Serialization;
using ReflexCore.Studio;
class Probe {
    static int Main(string[] args) {
        var serializer=new JavaScriptSerializer {MaxJsonLength=131072,RecursionLimit=30};
        var fixture=serializer.DeserializeObject(File.ReadAllText(args[0])) as object[];
        int passes=0, failures=0;
        foreach (Dictionary<string,object> test in fixture) {
            var model=test["model"] as string;
            bool approve=(bool)test["approved"];
            var p=approve?new FolderInspectionResult.Preview{skill="folder.find_empty",version=1,verifier="pinned_file_length_v1",tool="find_empty"}:null;
            string output=null;
            try { output=FolderInspectionResult.Display(serializer.Serialize(test["receipt"]),model,p); }
            catch(Exception) { }
            bool pass=(output!=null)==(bool)test["accepted"];
            if (pass && output!=null && test.ContainsKey("contains")) pass=output.Contains((string)test["contains"]);
            if (pass) passes++; else failures++;
            Console.WriteLine("{0}: {1} {2}",test["case"],output==null?"reject":"accept",pass?"OK":"UNEXPECTED");
        }
        Console.WriteLine("{0} passed/{1} failed",passes,failures);
        return failures;
    }
}
