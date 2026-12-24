// Hosted Windows only. The sole launched process is an owned inert script;
// no Studio, runtime, queue, installer, registry, user data or input API.
using System;
using System.Diagnostics;
using System.IO;
using System.Text;
using System.Threading.Tasks;

public static class SetupProcessWmiFixture
{
    const string OptIn="--hosted-owned-fixture";
    const string BlockMessage="Exit ReflexCore Studio, the tray, and its workers before changing this installation.";
    static int checks;
    static void Check(bool value,string label)
    {
        checks++;
        if(!value)throw new InvalidOperationException(label);
    }
    static bool Env(string name,string expected)
    {return String.Equals(Environment.GetEnvironmentVariable(name),expected,StringComparison.Ordinal);}
    static bool IsHosted()
    {
        return Environment.OSVersion.Platform==PlatformID.Win32NT &&
            Env("GITHUB_ACTIONS","true") && Env("RUNNER_OS","Windows") &&
            Env("RUNNER_ENVIRONMENT","github-hosted");
    }
    static string Quote(string value)
    {return "\"" + value + "\"";}
    static string Ready(string nonce){return "READY:"+nonce;}
    static string Release(string nonce){return "RELEASE:"+nonce;}
    static string Stopped(string nonce){return "STOPPED:"+nonce;}

    static void RequireOwned(string path,string temp,string nonce)
    {
        Check(String.Equals(Path.GetDirectoryName(path),temp,StringComparison.OrdinalIgnoreCase) &&
            String.Equals(Path.GetFileName(path),"reflexcore-wmi-guard-"+nonce,StringComparison.Ordinal),
            "Fixture is not the selected new child of RUNNER_TEMP");
        InstallPath.RejectLinks(path);
        string marker=Path.Combine(path,"fixture.owned");
        InstallPath.RejectLinks(marker);
        Check(String.Equals(File.ReadAllText(marker),nonce,StringComparison.Ordinal),"Fixture marker does not match");
    }

    static void WriteScript(string script,string nonce)
    {
        string code=@"param([switch]$DeveloperTools,[string]$RuntimeRoot)
$ErrorActionPreference='Stop'
[Console]::Out.WriteLine('"+Ready(nonce)+@"')
[Console]::Out.WriteLine([Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($RuntimeRoot)))
[Console]::Out.WriteLine($DeveloperTools.IsPresent)
[Console]::Out.Flush()
if([Console]::In.ReadLine() -cne '"+Release(nonce)+@"'){exit 7}
[Console]::Out.WriteLine('"+Stopped(nonce)+@"')
[Console]::Out.Flush()
exit 0
";
        using(var file=new FileStream(script,FileMode.CreateNew,FileAccess.Write,FileShare.None))
        using(var writer=new StreamWriter(file,new UTF8Encoding(false)))writer.Write(code);
    }
    static string ReadLine(Process process,string label)
    {
        Task<string> line=process.StandardOutput.ReadLineAsync();
        if(!line.Wait(15000))throw new TimeoutException("Owned child response timed out: "+label);
        string text=line.Result;
        Check(text!=null,"Missing owned child response: "+label);
        return text;
    }
    static void Closed(string root,string label)
    {
        InstallPath.RequireClosed(root);
        Check(true,label);
    }
    static void Blocked(string root)
    {
        bool denied=false;
        try{InstallPath.RequireClosed(root);}
        catch(IOException error){
            if(!String.Equals(error.Message,BlockMessage,StringComparison.Ordinal))throw;
            denied=true;
        }
        Check(denied,"RequireClosed missed the running split launcher");
    }

    static void StopOwnedChild(Process process,string nonce)
    {
        if(process.HasExited)return;
        // First request normal exit through our inert child's own redirected
        // stdin. A closed pipe also makes the script exit without side effects.
        try{
            process.StandardInput.WriteLine(Release(nonce));
            process.StandardInput.Flush();
            process.StandardInput.Close();
        }catch(IOException){}catch(InvalidOperationException){}
        if(process.WaitForExit(3000))return;
        // Never use a WMI result, name-based process lookup or a caller's PID.
        // This Process instance is exclusively the child started by this test.
        try{process.Kill();}catch(InvalidOperationException){if(!process.HasExited)throw;}
        if(!process.WaitForExit(5000))throw new TimeoutException("Owned child did not exit");
    }

    static void Live(string script,string selected,string unrelated,string nonce,bool developerFirst)
    {
        string powershell=Path.Combine(Environment.SystemDirectory,@"WindowsPowerShell\v1.0\powershell.exe");
        Check(File.Exists(powershell),"Windows PowerShell 5.1 executable unavailable");
        var start=new ProcessStartInfo(powershell,"-NoLogo -NoProfile -NonInteractive -File "+Quote(script)+
            (developerFirst?" -DeveloperTools -RuntimeRoot "+Quote(selected):" -RuntimeRoot "+Quote(selected)+" -DeveloperTools"));
        start.WorkingDirectory=Path.GetDirectoryName(script);
        start.UseShellExecute=false;
        start.CreateNoWindow=true;
        start.RedirectStandardInput=true;
        start.RedirectStandardOutput=true;
        start.RedirectStandardError=true;
        using(var process=new Process{StartInfo=start})
        {
            bool launched=false;
            try
            {
                launched=process.Start();
                Check(launched,"Could not start the inert child");
                // Drain stderr asynchronously so a failed PowerShell binding
                // cannot block the child before stdout readiness.
                Task<string> stderr=process.StandardError.ReadToEndAsync();
                Check(ReadLine(process,"ready marker")==Ready(nonce),"Wrong owned child readiness marker");
                string root=Encoding.UTF8.GetString(Convert.FromBase64String(ReadLine(process,"bound runtime")));
                Check(String.Equals(root,selected,StringComparison.Ordinal),"PowerShell bound a different RuntimeRoot");
                Check(String.Equals(ReadLine(process,"bound switch"),"True",StringComparison.Ordinal),"PowerShell did not bind DeveloperTools");
                Check(!process.HasExited,"Child exited before WMI qualification");
                Blocked(selected);
                Closed(unrelated,"The distinct sibling remained available");
                Check(!process.HasExited,"Child exited during WMI qualification");
                process.StandardInput.WriteLine(Release(nonce));
                process.StandardInput.Flush();
                process.StandardInput.Close();
                Check(ReadLine(process,"release acknowledgement")==Stopped(nonce),"Wrong owned child completion marker");
                Check(process.WaitForExit(10000),"Owned process did not exit normally");
                Check(process.ExitCode==0,"Owned process exit code differs");
                Check(stderr.Wait(5000)&&stderr.Result.Length==0,"Owned PowerShell reported a script or argument error");
            }
            finally
            {
                if(launched)StopOwnedChild(process,nonce);
            }
        }
        // Independent rescan, never infer closure just from a command receipt.
        Closed(selected,"Selected root is closed after child exit");
        Closed(unrelated,"Distinct sibling is closed after child exit");
    }

    public static int Main(string[] args)
    {
        if(args.Length!=1 || args[0]!=OptIn || !IsHosted()){
            Console.WriteLine("SKIP: WMI fixture requires explicit opt-in on a GitHub-hosted Windows runner.");
            return 0;
        }
        checks=0;
        string temp=Environment.GetEnvironmentVariable("RUNNER_TEMP");
        Check(!String.IsNullOrEmpty(temp) && temp.Length>3 && Char.IsLetter(temp[0]) &&
            temp[1]==':' && temp[2]=='\\',"Expected an absolute local RUNNER_TEMP");
        temp=Path.GetFullPath(temp).TrimEnd('\\');
        Check(temp.Length>3 && Directory.Exists(temp) && new DriveInfo(Path.GetPathRoot(temp)).DriveType==DriveType.Fixed,
            "Expected an existing fixed-drive runner directory");
        InstallPath.RejectLinks(temp);
        string nonce=Guid.NewGuid().ToString("N"),owned=Path.Combine(temp,"reflexcore-wmi-guard-"+nonce);
        if(InstallPath.Exists(owned))throw new IOException("Fixture directory already exists");
        Directory.CreateDirectory(owned);
        string marker=Path.Combine(owned,"fixture.owned");
        using(var file=new FileStream(marker,FileMode.CreateNew,FileAccess.Write,FileShare.None))
        using(var writer=new StreamWriter(file,new UTF8Encoding(false)))writer.Write(nonce);
        RequireOwned(owned,temp,nonce);
        try
        {
            string target=Path.Combine(owned,"runtime selected");
            string sibling=Path.Combine(owned,"runtime selected-other");
            string launcher=Path.Combine(owned,"external launcher");
            Directory.CreateDirectory(target);
            Directory.CreateDirectory(sibling);
            Directory.CreateDirectory(launcher);
            string script=Path.Combine(launcher,"ReflexCore-Mcp.ps1");
            WriteScript(script,nonce);
            Closed(target,"Selected root is closed before launch");
            Closed(sibling,"Distinct sibling is closed before launch");
            Live(script,target,sibling,nonce,true);
            Live(script,sibling,target,nonce,false);
            Check(Directory.GetFileSystemEntries(target).Length==0 && Directory.GetFileSystemEntries(sibling).Length==0,
                "Inert fixture wrote into a runtime root");
        }
        finally
        {
            RequireOwned(owned,temp,nonce);
            InstallPath.DeleteOwnedTree(owned);
            Check(!InstallPath.Exists(owned),"Owned fixture cleanup incomplete");
        }
        Console.WriteLine("PASS: "+checks+" hosted Setup WMI process-guard checks; both inert children exited normally.");
        return 0;
    }
}
