#requires -Version 5.1
param()
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$folder=Join-Path ([IO.Path]::GetTempPath()) ('ReflexOwnerConsole-'+[guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($folder)
$witness=Join-Path $folder 'ready.txt'
$capture=Join-Path $folder 'readback.txt'
$sharedSignal=Join-Path $folder 'shared.txt'
$releaseSignal=Join-Path $folder 'release.txt'
$exe=Join-Path $folder 'Receiver.exe'
$driver=Join-Path $folder 'Driver.ps1'
$owned=$null
$worker=$null
$guest=$null
try{
    # Use the same input record read by the dedicated server's console loop.
    Add-Type -OutputAssembly $exe -OutputType WindowsApplication -TypeDefinition @'
using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;

class OwnedConsoleFixture
{
    [StructLayout(LayoutKind.Explicit, Size = 20)]
    struct InputRecord
    {
        [FieldOffset(0)] internal ushort Kind;
        [FieldOffset(4)] internal int KeyDown;
        [FieldOffset(14)] internal ushort Character;
    }

    [DllImport("kernel32.dll")] static extern bool AllocConsole();
    [DllImport("kernel32.dll")] static extern bool AttachConsole(uint pid);
    [DllImport("kernel32.dll")] static extern IntPtr GetConsoleWindow();
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr window, int command);
    [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int id);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
    static extern bool ReadConsoleInput(IntPtr input, [Out] InputRecord[] item, uint count, out uint read);

    public static int Main(string[] args)
    {
        if (args.Length == 3)
        {
            uint pid;
            if (!uint.TryParse(args[0], out pid) || !AttachConsole(pid)) return 5;
            File.WriteAllText(args[1], "shared");
            for (int attempt = 0; attempt < 400; ++attempt)
            {
                if (File.Exists(args[2])) return 0;
                System.Threading.Thread.Sleep(50);
            }
            return 6;
        }
        if (args.Length != 2 || !AllocConsole()) return 2;
        ShowWindow(GetConsoleWindow(), 0);
        var input = GetStdHandle(-10);
        File.WriteAllText(args[0], "ready");
        var line = new StringBuilder();
        var record = new InputRecord[1];
        for (int count = 0, lines = 0; count < 128; ++count)
        {
            uint read;
            if (!ReadConsoleInput(input, record, 1, out read) || read != 1) return 3;
            if (record[0].Kind != 1 || record[0].KeyDown == 0) continue;
            var ch = (char)record[0].Character;
            if (ch == '\r')
            {
                File.AppendAllText(args[1], line.ToString() + "\n");
                line.Clear();
                if (++lines == 2) return 0;
            }
            else line.Append(ch);
        }
        return 4;
    }
}
'@
    @'
param([int]$Target,[string]$Source)
$ErrorActionPreference='Stop'
Add-Type -LiteralPath $Source
$process=Get-Process -Id $Target -ErrorAction Stop
[void]$process.Handle
[ReflexCore.CS16.OwnerConsole]::RunMatchConfig($process,$false)
[ReflexCore.CS16.OwnerConsole]::RunMatchConfig($process,$true)
'@ | Set-Content -LiteralPath $driver -Encoding UTF8
    $owned=Start-Process -FilePath $exe -ArgumentList @('"' + $witness + '"','"' + $capture + '"') -WindowStyle Hidden -PassThru
    $clock=[Diagnostics.Stopwatch]::StartNew()
    while(![IO.File]::Exists($witness) -and !$owned.WaitForExit(50) -and $clock.Elapsed.TotalSeconds -lt 8){}
    if(![IO.File]::Exists($witness)){throw 'The owned receiver did not allocate a console.'}
    $start=[Diagnostics.ProcessStartInfo]::new((Join-Path $PSHOME 'powershell.exe'))
    $source=Join-Path $root 'tools/CS16OwnerConsole.cs'
    $start.Arguments="-NoProfile -File ""$driver"" -Target $($owned.Id) -Source ""$source"""
    $start.UseShellExecute=$false
    $start.CreateNoWindow=$true
    $start.RedirectStandardError=$true
    $guest=Start-Process -FilePath $exe -ArgumentList @("$($owned.Id)",('"' + $sharedSignal + '"'),
        ('"' + $releaseSignal + '"')) -WindowStyle Hidden -PassThru
    $clock.Restart()
    while(![IO.File]::Exists($sharedSignal) -and !$guest.WaitForExit(50) -and $clock.Elapsed.TotalSeconds -lt 8){}
    if(![IO.File]::Exists($sharedSignal)){throw 'The second owned fixture could not share the console.'}
    $worker=[Diagnostics.Process]::Start($start)
    if(!$worker.WaitForExit(10000)){throw 'Shared console refusal timed out.'}
    if(!$worker.ExitCode -or $worker.StandardError.ReadToEnd() -notmatch 'not exclusively owned' -or
       [IO.File]::Exists($capture)){
        throw 'A shared console was allowed to receive a match command.'
    }
    $worker.Dispose()
    $worker=$null
    [IO.File]::WriteAllText($releaseSignal,'release')
    if(!$guest.WaitForExit(4000) -or $guest.ExitCode){throw 'The second owned fixture did not release its console.'}
    $worker=[Diagnostics.Process]::Start($start)
    if(!$worker.WaitForExit(10000)){throw 'The detached console worker timed out.'}
    if($worker.ExitCode){throw $worker.StandardError.ReadToEnd()}
    if(!$owned.WaitForExit(5000) -or $owned.ExitCode){throw 'The owned console returned no readback.'}
    $lines=[IO.File]::ReadAllLines($capture)
    if($lines.Length -ne 2 -or $lines[0] -cne 'exec rc_owner_match_roster.cfg' -or
       $lines[1] -cne 'exec rc_owner_match_status.cfg'){
        throw 'The console did not receive both exact command strings.'
    }
    'PASS: the dedicated Windows console received both fixed commands and a shared console refused command delivery.'
}finally{
    foreach($child in $worker,$guest,$owned){
        if($child){
            if(!$child.HasExited){$child.Kill();[void]$child.WaitForExit(5000)}
            $child.Dispose()
        }
    }
    foreach($f in $exe,$witness,$capture,$driver,$sharedSignal,$releaseSignal){if([IO.File]::Exists($f)){[IO.File]::Delete($f)}}
    [IO.Directory]::Delete($folder,$false)
}
