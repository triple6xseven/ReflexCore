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
# Use only the owned launcher directory; never depend on WinPS redirected
# stdin character encoding, which can differ from the parent process.
$release=Join-Path $PSScriptRoot 'release-"+nonce+@"'
$clock=[Diagnostics.Stopwatch]::StartNew()
while(![IO.File]::Exists($release)){
    if($clock.Elapsed.TotalSeconds -ge 90){
        [Console]::Error.WriteLine('Owned release marker timed out.')
        exit 6
    }
    Start-Sleep -Milliseconds 25
}
if([IO.File]::ReadAllText($release) -cne '"+nonce+@"'){
    [Console]::Error.WriteLine('Owned release marker did not match.')
    exit 7
}
[Console]::Out.WriteLine('"+Stopped(nonce)+@"')
[Console]::Out.Flush()
exit 0
";
        using(var file=new FileStream(script,FileMode.CreateNew,FileAccess.Write,FileShare.None))
        using(var writer=new StreamWriter(file,new UTF8Encoding(false)))writer.Write(code);
    }
    static string ReadLine(Process process,string label)
    {return ReadLine(process.StandardOutput.ReadLineAsync(),label);}
    static string ReadLine(Task<string> line,string label)
    {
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

    static void PublishRelease(string path,string nonce)
    {
        InstallPath.RejectLinks(path);
        string staged=path+".stage";
        using(var file=new FileStream(staged,FileMode.CreateNew,FileAccess.Write,FileShare.None))
        using(var writer=new StreamWriter(file,new UTF8Encoding(false)))writer.Write(nonce);
        // Same-directory atomic publication, never overwrite a marker.
        File.Move(staged,path);
    }
    static string ChildDiagnostic(Process process,Task<string> stderr,string launcher)
    {
        string exit="unknown",error="unavailable";
        try
        {
            if(!process.HasExited)process.WaitForExit(1500);
            exit=process.HasExited?process.ExitCode.ToString():"still running";
        }catch(InvalidOperationException){}
        try
        {
            if(stderr!=null && stderr.Wait(1500)){
                error=stderr.Result.Replace(launcher,"<owned launcher>").Replace(Path.GetDirectoryName(launcher),"<owned fixture>");
                error=error.Replace("\r"," ").Replace("\n"," ");
                if(error.Length>512)error=error.Substring(0,512);
                if(error.Length==0)error="empty";
            }
        }catch(AggregateException){}
        return "owned child exit="+exit+", stderr="+error;
    }

    static void StopOwnedChild(Process process,string path,string nonce)
    {
        if(process.HasExited)return;
        // First request normal exit through the owned launcher's one-shot
        // signal. Never overwrite an existing marker even on failure.
        try{if(!InstallPath.Exists(path))PublishRelease(path,nonce);}catch(IOException){}
        catch(UnauthorizedAccessException){}
        if(process.WaitForExit(3000))return;
        // Never use a WMI result, name-based process lookup or a caller's PID.
        // This Process instance is exclusively the child started by this test.
        try{process.Kill();}catch(InvalidOperationException){if(!process.HasExited)throw;}
        if(!process.WaitForExit(5000))throw new TimeoutException("Owned child did not exit");
    }

    static void Live(string owned,string selected,string unrelated,bool developerFirst)
    {
        string nonce=Guid.NewGuid().ToString("N"),launcher=Path.Combine(owned,"external launcher "+nonce);
        if(InstallPath.Exists(launcher))throw new IOException("Owned launcher directory already exists");
        Directory.CreateDirectory(launcher);
        InstallPath.RejectLinks(launcher);
        string script=Path.Combine(launcher,"ReflexCore-Mcp.ps1"),release=Path.Combine(launcher,"release-"+nonce);
        WriteScript(script,nonce);
        string powershell=Path.Combine(Environment.SystemDirectory,@"WindowsPowerShell\v1.0\powershell.exe");
        Check(File.Exists(powershell),"Windows PowerShell 5.1 executable unavailable");
        var start=new ProcessStartInfo(powershell,"-NoLogo -NoProfile -NonInteractive -File "+Quote(script)+
            (developerFirst?" -DeveloperTools -RuntimeRoot "+Quote(selected):" -RuntimeRoot "+Quote(selected)+" -DeveloperTools"));
        start.WorkingDirectory=Path.GetDirectoryName(script);
        start.UseShellExecute=false;
        start.CreateNoWindow=true;
        start.RedirectStandardOutput=true;
        start.RedirectStandardError=true;
        using(var process=new Process{StartInfo=start})
        {
            bool launched=false;
            Task<string> stderr=null;
            try
            {
                launched=process.Start();
                Check(launched,"Could not start the inert child");
                // Drain stderr asynchronously so a failed PowerShell binding
                // cannot block the child before stdout readiness.
                stderr=process.StandardError.ReadToEndAsync();
                Check(ReadLine(process,"ready marker")==Ready(nonce),"Wrong owned child readiness marker");
                string root=Encoding.UTF8.GetString(Convert.FromBase64String(ReadLine(process,"bound runtime")));
                Check(String.Equals(root,selected,StringComparison.Ordinal),"PowerShell bound a different RuntimeRoot");
                Check(String.Equals(ReadLine(process,"bound switch"),"True",StringComparison.Ordinal),"PowerShell did not bind DeveloperTools");
                Check(!process.HasExited,"Child exited before WMI qualification");
                Task<string> acknowledgement=process.StandardOutput.ReadLineAsync();
                Blocked(selected);
                Closed(unrelated,"The distinct sibling remained available");
                Check(!process.HasExited,"Child exited during WMI qualification");
                Check(!acknowledgement.IsCompleted,"Child acknowledged before release publication");
                PublishRelease(release,nonce);
                Check(ReadLine(acknowledgement,"release acknowledgement")==Stopped(nonce),"Wrong owned child completion marker");
                Check(process.WaitForExit(10000),"Owned process did not exit normally");
                Check(process.ExitCode==0,"Owned process exit code differs");
                Check(stderr.Wait(5000)&&stderr.Result.Length==0,"Owned PowerShell reported a script or argument error");
            }
            catch(Exception failure)
            {
                if(!launched)throw;
                throw new InvalidOperationException(failure.Message+"; "+ChildDiagnostic(process,stderr,launcher),failure);
            }
            finally
            {
                if(launched)StopOwnedChild(process,release,nonce);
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
            Directory.CreateDirectory(target);
            Directory.CreateDirectory(sibling);
            Closed(target,"Selected root is closed before launch");
            Closed(sibling,"Distinct sibling is closed before launch");
            Live(owned,target,sibling,true);
            Live(owned,sibling,target,false);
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
