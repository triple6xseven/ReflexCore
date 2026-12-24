// Pure Windows command-line fixtures: no WMI query, process launch, live data,
// installation, registry access or filesystem existence checks.
using System;

public static class SetupProcessGuardFixture
{
    const string Root=@"C:\Fixture Space\ReflexCore";
    const string PlainRoot=@"C:\Fixture\ReflexCore";
    const string Host=@"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe";
    const string Script=@"D:\Owned Worktree\tools\ReflexCore-Mcp.ps1";
    const string PowerShell="powershell.exe";
    static int checks;

    static string Quote(string value){return "\"" + value + "\"";}
    static string Launch(string args){return Quote(Host)+" -NoLogo -NoProfile -NonInteractive -File "+Quote(Script)+" "+args;}

    static void Case(string label,bool expected,string root,string name,string exe,string command)
    {
        bool actual=InstallPath.UsesInstallation(root,name,exe,command);
        checks++;
        if(actual!=expected)throw new InvalidOperationException(label+": expected block="+expected+", observed "+actual);
    }

    static void Split(string label,bool expected,string args,string root=Root)
    {Case(label,expected,root,PowerShell,Host,Launch(args));}

    // Exact two terms of RequireClosed's pre-fix block predicate. Prove the
    // supported split launcher's root alone (without a child separator) was
    // previously invisible, before exercising the candidate's pure predicate.
    static void WasMissed(string root,string command)
    {
        bool old=Host.StartsWith(root.TrimEnd('\\')+"\\",StringComparison.OrdinalIgnoreCase)
            || command.IndexOf(root+"\\",StringComparison.OrdinalIgnoreCase)>=0;
        checks++;
        if(old)throw new InvalidOperationException("The legacy regression witness no longer isolates the missed root argument.");
    }

    public static int Execute()
    {
        checks=0;
        string same="-RuntimeRoot "+Quote(Root), plain="-RuntimeRoot "+PlainRoot;
        WasMissed(Root,Launch(same));
        WasMissed(PlainRoot,Launch(plain));
        WasMissed(Root,Launch("-DeveloperTools "+same));
        Split("quoted root as final argument",true,same);
        Split("unquoted final root without spaces",true,plain,PlainRoot);
        Split("developer switch before root",true,"-DeveloperTools "+same);
        Split("developer switch after root",true,same+" -DeveloperTools");
        Split("different root case drives same Windows path",true,"-rUnTiMeRoOt "+Quote(Root.ToUpperInvariant()));
        Case("uppercase host and file switch",true,Root,"POWERSHELL.EXE",Host,
            Quote(Host)+" -NoProfile -FILE "+Quote(Script.ToUpperInvariant())+" "+same);
        Split("unquoted final trailing separator",true,plain+"\\",PlainRoot);
        // Two backslashes before the final double quote encode one literal
        // trailing path separator in Windows argv.
        Split("quoted final trailing separator",true,"-RuntimeRoot "+Quote(Root+"\\\\"));
        Split("inline colon form",true,"-RuntimeRoot:"+Quote(Root));
        Split("abbreviated script runtime parameter",true,"-r "+Quote(Root));
        Split("longer abbreviated runtime parameter",true,"-Run "+Quote(Root));
        Split("double-dash runtime parameter",true,"--RuntimeRoot "+Quote(Root));
        Split("colon and separately spaced runtime value",true,"-RuntimeRoot: "+Quote(Root));
        Split("positional runtime parameter",true,Quote(Root));
        Split("positional runtime after DeveloperTools",true,"-DeveloperTools "+Quote(Root));
        Split("positional runtime before DeveloperTools",true,Quote(Root)+" -d");
        Case("abbreviated host File option",true,Root,PowerShell,Host,
            Quote(Host)+" -NoProfile -f "+Quote(Script)+" "+same);
        Case("longer abbreviated host File option",true,Root,PowerShell,Host,
            Quote(Host)+" -NoProfile -Fi "+Quote(Script)+" "+same);
        Split("slash separators",true,"-RuntimeRoot "+Quote(Root.Replace('\\','/')));
        Split("lexically same dot segments",true,"-RuntimeRoot "+Quote(@"C:\Fixture Space\Other\..\ReflexCore\."));
        Split("descendant remains guarded",true,"-RuntimeRoot "+Quote(Root+@"\child"));

        Case("legacy direct executable",true,Root,"ReflexCore.StudioHost.exe",Root+@"\ui\ReflexCore.StudioHost.exe","");
        Case("legacy direct script argument",true,Root,"wscript.exe",@"C:\Windows\System32\wscript.exe",
            "wscript.exe //B "+Quote(Root+@"\tools\Start-ReflexCore-TrayHidden.vbs"));
        Case("legacy same-install MCP without RuntimeRoot",true,Root,PowerShell,Host,
            Quote(Host)+" -File "+Quote(Root+@"\tools\ReflexCore-Mcp.ps1"));

        Case("same installation script with slash separators",true,Root,PowerShell,Host,
            Quote(Host)+" -File "+Quote(Root.Replace('\\','/')+"/tools/ReflexCore-Mcp.ps1"));
        Case("same installation script with dot segments",true,Root,PowerShell,Host,
            Quote(Host)+" -File "+Quote(@"C:\Fixture Space\Other\..\ReflexCore\tools\ReflexCore-Mcp.ps1"));
        Case("relative matching script cannot identify default runtime",true,Root,PowerShell,Host,
            Quote(Host)+" -File tools\\ReflexCore-Mcp.ps1");
        Split("different sibling with shared prefix",false,same.Replace(Root,Root+"-backup"));
        Split("different shorter prefix",false,"-RuntimeRoot "+Quote(@"C:\Fixture Space\Reflex"));
        Split("different named installation",false,"-RuntimeRoot "+Quote(@"C:\Fixture Space\Other"));
        Split("different drive",false,"-RuntimeRoot "+Quote(@"E:\Fixture Space\ReflexCore"));
        Split("dot segments resolve to a different root",false,"-RuntimeRoot "+Quote(@"C:\Fixture Space\Other\..\Else"));
        Split("abbreviated runtime selects different installation",false,"-r "+Quote(@"D:\Other"));
        Split("double-dash selects different installation",false,"--RuntimeRoot "+Quote(@"D:\Other"));
        Split("colon and space select different installation",false,"-RuntimeRoot: "+Quote(@"D:\Other"));
        Split("positional runtime selects different installation",false,"-DeveloperTools "+Quote(@"D:\Other"));
        Case("abbreviated host File unrelated script",false,Root,PowerShell,Host,
            Quote(Host)+" -f "+Quote(@"D:\Owned Worktree\tools\unrelated.ps1")+" "+same);
        Case("normalized unrelated default runtime",false,Root,PowerShell,Host,
            Quote(Host)+" -File "+Quote(@"D:/Owned Worktree/tools/ReflexCore-Mcp.ps1"));
        Case("legacy sibling executable does not block",false,Root,"ReflexCore.exe",Root+@"-backup\ReflexCore.exe","");
        Case("legacy sibling path argument does not block",false,Root,"wscript.exe",@"C:\Windows\System32\wscript.exe",
            "wscript.exe //B "+Quote(Root+@"-backup\tools\Start-ReflexCore-TrayHidden.vbs"));
        Split("external launcher no RuntimeRoot",false,"-DeveloperTools");
        Split("unrelated lookalike option",false,"-RuntimeRootExtra "+Quote(Root));
        Case("known shell but unrelated script",false,Root,PowerShell,Host,
            Quote(Host)+" -File "+Quote(@"D:\Owned Worktree\tools\unrelated.ps1")+" "+same);
        Case("script basename must be exact",false,Root,PowerShell,Host,
            Quote(Host)+" -File "+Quote(Script+".backup")+" "+same);
        Case("unknown process is not an MCP launcher",false,Root,"other.exe",@"D:\other.exe",Launch(same));
        Case("Command text is not the top-level File option",false,Root,PowerShell,Host,
            Quote(Host)+" -Command Write-Output -File "+Quote(Script)+" "+same);
        Case("EncodedCommand is not File invocation",false,Root,PowerShell,Host,
            Quote(Host)+" -EncodedCommand ZgA= -File "+Quote(Script)+" "+same);

        // A recognized external MCP script with an explicit but ambiguous
        // runtime argument cannot be shown safely unrelated to this root.
        Split("missing explicit runtime value",true,"-RuntimeRoot");
        Split("another switch is not a runtime value",true,"-RuntimeRoot -DeveloperTools");
        Split("empty explicit runtime value",true,"-RuntimeRoot \"\"");
        Split("relative runtime cannot identify installation",true,"-RuntimeRoot ..\\ReflexCore");
        Split("ambiguous abbreviated runtime value",true,"-r");
        Split("ambiguous positional runtime value",true,"-DeveloperTools ..\\ReflexCore");
        Split("drive-relative runtime cannot identify installation",true,"-RuntimeRoot C:ReflexCore");
        Split("provider runtime cannot identify installation",true,"-RuntimeRoot Registry::HKCU");
        Split("invalid runtime path cannot identify installation",true,"-RuntimeRoot "+Quote(@"C:\Reflex<Core"));
        Split("unbalanced quote in recognized launcher's runtime",true,"-RuntimeRoot \""+Root);
        Split("duplicate runtime arguments with match",true,same+" -RuntimeRoot "+Quote(@"D:\Other"));
        Split("duplicate runtime arguments with later match",true,"-RuntimeRoot "+Quote(@"D:\Other")+" "+same);
        Split("duplicate arguments with unresolvable value",true,"-RuntimeRoot "+Quote(@"D:\Other")+" -RuntimeRoot");

        Console.WriteLine("PASS: "+checks+" synthetic Setup process-guard checks (no process enumeration or mutation).");
        return checks;
    }

    public static int Main(string[] args){Execute();return 0;}
}
