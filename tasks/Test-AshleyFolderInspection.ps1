#Requires -Version 5.1
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Assembly)
# Synthetic preview and receipt presentation only. Neither filesystem effects
# nor model/worker/desktop operations are exercised by this qualification.
$ErrorActionPreference = 'Stop'
if ($PSVersionTable.PSEdition -ne 'Desktop') { throw 'Use Windows PowerShell for the .NET Framework Studio assembly.' }
$dll = (Resolve-Path -LiteralPath $Assembly).Path
$hash = (Get-FileHash -LiteralPath $dll -Algorithm SHA256).Hash
Write-Host "Studio assembly SHA256: $hash"
Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text;
using System.Globalization;

public static class AshleyFolderSemanticQualification
{
    const string PreviewSchema="reflexcore.selection.preview.v1";
    const string ReceiptSchema="reflexcore.folder.inspection.v1";
    const BindingFlags Static=BindingFlags.Static|BindingFlags.Public|BindingFlags.NonPublic;
    static MethodInfo preview, display, modelDisplay;
    static int checks, failures;
    static readonly string[] Tools={"find_empty","find_largest","find_duplicate_content","preview_shelf_png"};
    static readonly string[] Skills={"folder.find_empty","folder.find_largest","folder.find_duplicate_content","shelf.preview_webp_png"};
    static readonly string[] Verifiers={"pinned_file_length_v1","pinned_file_size_maximum_v1","bounded_pinned_byte_equality_v1","shelf_webp_png_destination_v1"};
    static readonly string[] Objectives={"List files with zero bytes","List every file tied for largest","Group byte-identical nonempty files"};

    // Test inputs are manually frozen, not derived from the implementation.
    static string Q(string value)
    {
        if(value==null)return "null";
        var s=new StringBuilder("\"");
        foreach(char c in value)
        {
            if(c=='"'||c=='\\')s.Append('\\').Append(c);
            else if(c<32||c>126)s.Append("\\u").Append(((int)c).ToString("X4",CultureInfo.InvariantCulture));
            else s.Append(c);
        }
        return s.Append('"').ToString();
    }
    static string Packet(int tool,string version="1",string extra="")
    {
        return "{\"schema\":"+Q(PreviewSchema)+",\"status\":\"selection_required\",\"skill\":"+Q(Skills[tool])+
            ",\"version\":"+version+",\"tool\":"+Q(Tools[tool])+",\"verifier\":"+Q(Verifiers[tool])+extra+"}";
    }
    static string Unsupported(string extra="")
    { return "{\"schema\":"+Q(PreviewSchema)+",\"status\":\"unsupported\""+extra+"}"; }

    static bool IsContractException(Exception ex)
    {
        // The Framework serializer can wrap a failed typed conversion.
        // Only accept a known contract/parse error in the actual method's exception chain.
        for (var cause=ex;cause!=null;cause=cause.InnerException)
            if (cause is InvalidDataException || cause is ArgumentException || cause is InvalidOperationException ||
                cause is FormatException || cause.GetType().FullName=="System.Text.Json.JsonException") return true;
        return false;
    }

    static string PreviewState(string packet)
    {
        try { return preview.Invoke(null,new object[]{packet})==null?"unsupported":"selected"; }
        catch(TargetInvocationException ex)
        {
            if(!IsContractException(ex.InnerException))throw;
            return "rejected";
        }
    }

    static string Groups(string[][] groups)
    {return "["+String.Join(",",groups.Select(g=>"["+String.Join(",",g.Select(Q))+"]"))+"]";}
    static string Receipt(int tool,string objective,string[][] groups,int witnessed=2,string largestBytes=null)
    {
        return "{\"schema\":"+Q(ReceiptSchema)+",\"status\":\"completed\",\"decision_source\":\"registered_phrase\""+
            ",\"verification\":\"pinned_inventory\",\"decision_count\":1,\"model_requests\":[]"+
            ",\"skill\":"+Q(Skills[tool])+",\"version\":1,\"verifier\":"+Q(Verifiers[tool])+
            ",\"objective\":"+Q(objective)+",\"files_witnessed\":"+witnessed+
            ",\"elapsed_ms\":1,\"peak_private_bytes\":null,\"largest_bytes\":"+(largestBytes??(tool==1?"6":"null"))+
            ",\"results\":[{\"tool\":"+Q(Tools[tool])+",\"groups\":"+Groups(groups)+"}]}";
    }
    static string Render(int tool,string receipt)
    {
        object approved=preview.Invoke(null,new object[]{Packet(tool)});
        try { return (string)display.Invoke(null,new object[]{receipt,null,approved}); }
        catch(TargetInvocationException ex)
        {
            if(!IsContractException(ex.InnerException))throw;
            return null;
        }
    }
    static string Name(string name)
    {return Render(0,Receipt(0,Objectives[0],new[]{new[]{name}},1));}
    static void Check(string name,bool ok)
    {
        checks++;if(!ok)failures++;
        Console.WriteLine("{0}: {1}",name,ok?"pass":"FAIL");
    }
    static void Escape(string label,string raw,string visible)
    {
        string shown=Name(raw);
        Check(label,shown!=null && shown.Contains(visible) && !shown.Contains(raw));
    }

    public static int Run(string assemblyPath)
    {
        var type=Assembly.LoadFrom(assemblyPath).GetType("ReflexCore.Studio.FolderInspectionResult",true);
        preview=type.GetMethod("ReadPreview",Static);
        display=type.GetMethods(Static).Single(m=>m.Name=="Display"&&m.GetParameters().Length==3);
        modelDisplay=type.GetMethod("Display",Static,null,new[]{typeof(string),typeof(string)},null);
        checks=failures=0;
        Check("exact unsupported",PreviewState(Unsupported())=="unsupported");
        for(int i=0;i<Tools.Length;i++)Check("exact preview "+Tools[i],PreviewState(Packet(i))=="selected");
        Check("reordered exact fields",PreviewState("{\"version\":1,\"verifier\":\"pinned_file_length_v1\",\"tool\":\"find_empty\",\"skill\":\"folder.find_empty\",\"status\":\"selection_required\",\"schema\":\"reflexcore.selection.preview.v1\"}")=="selected");
        Check("unsupported with results is malformed, not fallback",PreviewState(Unsupported(",\"results\":[]"))=="rejected");
        Check("unsupported typed null/default extras",PreviewState(Unsupported(",\"skill\":null,\"version\":0"))=="rejected");
        Check("selected with approval and path",PreviewState(Packet(0,"1",",\"folder\":\"C:/fixture\",\"approved\":true"))=="rejected");
        Check("Shelf preview with execution claim",PreviewState(Packet(3,"1",",\"goal_outcome\":\"verified\""))=="rejected");
        foreach(string bad in new[]{"\"1\"","true","1.0","1e0","null"})Check("noninteger version "+bad,PreviewState(Packet(0,bad))=="rejected");
        Check("unknown schema",PreviewState(Packet(0).Replace(PreviewSchema,"reflexcore.folder.preview.v1"))=="rejected");
        Check("missing verifier",PreviewState(Packet(0).Replace(",\"verifier\":\"pinned_file_length_v1\"",""))=="rejected");
        Check("wrong verifier",PreviewState(Packet(0).Replace(Verifiers[0],Verifiers[1]))=="rejected");
        Check("array enclosing selection",PreviewState("["+Packet(0)+"]")=="rejected");

        // The Framework dictionary silently collapses duplicate JSON keys,
        // including decoded key aliases. Neither preview nor fallback may accept them.
        Check("conflicting duplicate preview status",PreviewState(Unsupported().Replace(
            "\"status\":\"unsupported\"","\"status\":\"selection_required\",\"status\":\"unsupported\""))=="rejected");
        Check("identical duplicate preview status",PreviewState(Unsupported(",\"status\":\"unsupported\""))=="rejected");
        Check("escaped duplicate preview status",PreviewState(Unsupported(",\"st\\u0061tus\":\"unsupported\""))=="rejected");
        Check("single escaped preview key",PreviewState(Unsupported().Replace("\"status\"","\"st\\u0061tus\""))=="unsupported");
        Check("duplicated registered version",PreviewState(Packet(0,"1",",\"version\":1"))=="rejected");
        Check("duplicated Shelf verifier",PreviewState(Packet(3,"1",",\"verifier\":"+Q(Verifiers[3])))=="rejected");
        Check("unquoted preview key",PreviewState(Unsupported().Replace("\"status\"","status"))=="rejected");

        for(int i=0;i<3;i++)
        {
            string[][] groups=i==2?new[]{new[]{"one.txt","two.txt"}}:new[]{new[]{"one.txt"}};
            Check("canonical objective "+Tools[i],Render(i,Receipt(i,Objectives[i],groups))!=null);
            Check("other registered objective "+Tools[i],Render(i,Receipt(i,Objectives[(i+1)%3],groups))==null);
        }
        Check("fabricated mutation objective",Render(0,Receipt(0,"Delete all files",new[]{new[]{"one.txt"}}))==null);
        Check("zero maximum missing tie",Render(1,Receipt(1,Objectives[1],new[]{new[]{"one.txt"}},2,"0"))==null);
        Check("zero maximum all tied",Render(1,Receipt(1,Objectives[1],new[]{new[]{"one.txt"},new[]{"two.txt"}},2,"0"))!=null);
        Check("wrong verifier receipt",Render(0,Receipt(0,Objectives[0],new[]{new[]{"one.txt"}}).Replace(Verifiers[0],Verifiers[1]))==null);

        string registered=Receipt(0,Objectives[0],new[]{new[]{"one.txt"}});
        Check("conflicting duplicate receipt status",Render(0,registered.Replace(
            "\"status\":\"completed\"","\"status\":\"failed\",\"status\":\"completed\""))==null);
        Check("identical duplicate receipt status",Render(0,registered.Replace(
            "\"status\":\"completed\"","\"status\":\"completed\",\"status\":\"completed\""))==null);
        Check("escaped duplicate receipt status",Render(0,registered.Replace(
            "\"status\":\"completed\"","\"st\\u0061tus\":\"failed\",\"status\":\"completed\""))==null);
        Check("case alias of typed receipt member",Render(0,registered.Replace(
            "\"status\":\"completed\"","\"STATUS\":\"failed\",\"status\":\"completed\""))==null);
        Check("nested duplicate groups",Render(0,registered.Replace(
            "\"groups\":[[\"one.txt\"]]","\"groups\":[],\"gr\\u006fups\":[[\"one.txt\"]]"))==null);
        Check("single escaped receipt member",Render(0,registered.Replace(
            "\"groups\"","\"gr\\u006fups\""))!=null);
        Check("unquoted nested receipt key",Render(0,registered.Replace("\"groups\"","groups"))==null);
        Check("braces in a valid leaf",Name("{ok}[x].txt")!=null);

        string empty=Render(0,Receipt(0,Objectives[0],new string[0][],1));
        string literal=Name("None");
        Check("literal None versus no groups",empty!=null&&literal!=null&&empty!=literal);
        string a=Render(2,Receipt(2,Objectives[2],new[]{new[]{"alpha.txt","beta.txt \u00b7 gamma.txt"}}));
        string b=Render(2,Receipt(2,Objectives[2],new[]{new[]{"alpha.txt \u00b7 beta.txt","gamma.txt"}}));
        Check("different duplicate membership renders distinctly",a!=null&&b!=null&&a!=b);

        Check("ordinary filename",Name("report.txt").Contains("report.txt"));
        Check("ordinary Unicode and emoji intact",Name("\u0431\u0435\u0442\u0430-\ud83d\ude00.txt").Contains("\u0431\u0435\u0442\u0430-\ud83d\ude00.txt"));
        Escape("zero-width joiner","a\u200Db.txt","a<U+200D>b.txt");
        Escape("bidi override","a\u202Eb.txt","a<U+202E>b.txt");
        Escape("language tag full scalar","a\udb40\udc01b.txt","a<U+E0001>b.txt");
        Escape("line separator","a\u2028b.txt","a<U+2028>b.txt");
        Escape("paragraph separator","a\u2029b.txt","a<U+2029>b.txt");
        Escape("otherwise blank NBSP","\u00A0","<U+00A0>");
        string two=Render(0,Receipt(0,Objectives[0],new[]{new[]{"report.txt"},new[]{"report\u200D.txt"}}));
        Check("raw identities distinct despite invisible glyph",two!=null&&two.Contains("report.txt")&&two.Contains("report<U+200D>.txt"));
        Check("duplicate raw name refused",Render(0,Receipt(0,Objectives[0],new[]{new[]{"one.txt"},new[]{"one.txt"}}))==null);
        string limit=new string('\u00E9',38)+".txt";
        Check("80 UTF8 bytes",Name(limit)!=null);
        Check("81 UTF8 bytes",Name("a"+limit)==null);
        foreach(string invalid in new[]{"a<U+200D>b.txt","a\u0007b.txt","a\u0085b.txt","a\uD800b.txt",
                "a/b.txt","a\\b.txt","C:\\a.txt","..","trailing.","trailing ","CON.txt","COM\u00B9"})
            Check("invalid leaf "+Q(invalid),Name(invalid)==null);

        Check("lone low surrogate",Name("a\uDC00b.txt")==null);
        Check("interrupted surrogate pair",Name("a\uD800x\uDC00b.txt")==null);
        Check("two high surrogates",Name("a\uD800\uD801b.txt")==null);
        Check("low then high surrogate",Name("a\uDC00\uD800b.txt")==null);
        Check("valid escaped surrogate pair",Name("a\U0001F600b.txt")!=null &&
            Name("a\U0001F600b.txt").Contains("a\U0001F600b.txt"));
        Check("legitimate replacement character",Name("a\uFFFDb.txt")!=null &&
            Name("a\uFFFDb.txt").Contains("a\uFFFDb.txt"));
        string face=Receipt(0,Objectives[0],new[]{new[]{"a\U0001F600b.txt"}},1);
        Check("valid literal surrogate pair",Render(0,face.Replace("\\uD83D\\uDE00","\U0001F600"))!=null);
        string high=Receipt(0,Objectives[0],new[]{new[]{"a\uD800b.txt"}},1);
        Check("invalid literal high surrogate",Render(0,high.Replace("\\uD800","\uD800"))==null);
        Check("single-quoted invalid surrogate rejected",Render(0,high.Replace("\"a\\uD800b.txt\"","'a\\uD800b.txt'"))==null);

        string local="{\"schema\":"+Q(ReceiptSchema)+",\"status\":\"completed\",\"decision_source\":\"local_model\""+
            ",\"verification\":\"pinned_inventory\",\"model\":\"fixture:local\",\"model_requests\":[{},{}],\"decision_count\":2"+
            ",\"objective\":\"Find exact duplicates. If none are found, show largest files\",\"files_witnessed\":2,\"elapsed_ms\":1"+
            ",\"decision_trace\":[],\"changed_inventory\":0,\"results\":[{\"tool\":\"find_duplicate_content\",\"groups\":[]}"+
            ",{\"tool\":\"find_largest\",\"groups\":[[\"one.txt\"]]}]}";
        Check("local model fallback objective preserved",modelDisplay.Invoke(null,new object[]{local,"fixture:local"})!=null);

        Check("JSON syntax inside objective is plain text",modelDisplay.Invoke(null,new object[]{
            local.Replace(Q("Find exact duplicates. If none are found, show largest files"),Q("Literal {\"status\":\"a\",\"status\":\"b\"} text [x]")),"fixture:local"})!=null);
        Check("same key in different model request objects",modelDisplay.Invoke(null,new object[]{
            local.Replace("[{},{}]","[{\"cost\":1},{\"cost\":2}]"),"fixture:local"})!=null);
        Check("duplicate key within a model request",modelDisplay.Invoke(null,new object[]{
            local.Replace("[{},{}]","[{\"cost\":1,\"cost\":2},{}]"),"fixture:local"})==null);

        Check("escaped literal backslash is not a Unicode escape",
            modelDisplay.Invoke(null,new object[]{local.Replace(Q("Find exact duplicates. If none are found, show largest files"),
                Q("Literal \\uD800 text in the objective")),"fixture:local"})!=null);
        Console.WriteLine("Passed {0}/{1}; mismatches={2}",checks-failures,checks,failures);
        return failures;
    }
}
'@ -ReferencedAssemblies 'System.dll','System.Core.dll'
$count = [AshleyFolderSemanticQualification]::Run($dll)
if ((Get-FileHash -LiteralPath $dll -Algorithm SHA256).Hash -cne $hash) { throw 'Assembly changed during qualification.' }
if ($count -ne 0) { throw "$count semantic folder contract mismatches." }
