using System;
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Reflection;
using System.Threading;
using System.Threading.Tasks;
using System.Drawing;
using System.Windows.Forms;
using Microsoft.Win32;

internal static class Setup
{
    [STAThread]
    internal static int Main(string[] args)
    {
        AppContext.SetSwitch("Switch.UseLegacyAccessibilityFeatures", false);
        AppContext.SetSwitch("Switch.UseLegacyAccessibilityFeatures.2", false);
        AppContext.SetSwitch("Switch.UseLegacyAccessibilityFeatures.3", false);
        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
        try
        {
#if UNINSTALLER
            return Remove(args);
#else
            if (args.Length == 2 && args[0] == "--extract-test")
            {
                string target = InstallPath.Check(args[1]);
                if (Directory.Exists(target) || File.Exists(target)) return 2;
                string temporary = target + ".extract-" + Guid.NewGuid().ToString("N");
                try
                {
                    Extract(temporary, CancellationToken.None, delegate { });
                    Directory.Move(Path.Combine(temporary, "ReflexCore"), target);
                }
                finally { InstallPath.DeleteOwnedTree(temporary); }
                return 0;
            }
            if (args.Length != 0) return 2;
            using (var wizard = new SetupWizard()) return wizard.ShowDialog() == DialogResult.OK ? 0 : 1;
#endif
        }
        catch (Exception error)
        {
            if (args.Length == 0) MessageBox.Show(error.Message, "ReflexCore Setup", MessageBoxButtons.OK, MessageBoxIcon.Error);
            return 1;
        }
    }

#if UNINSTALLER
    private static int Remove(string[] args)
    {
        if (args.Length == 0)
        {
            string root = AppDomain.CurrentDomain.BaseDirectory.TrimEnd(Path.DirectorySeparatorChar);
            if (InstallRecord.Read(root) == null) throw new IOException("No managed ReflexCore installation was found.");
            string helper = Path.Combine(Path.GetTempPath(), "ReflexCore-Remove-" + Guid.NewGuid().ToString("N") + ".exe");
            File.Copy(Application.ExecutablePath, helper, false);
            Process.Start(new ProcessStartInfo(helper, "--remove " + InstallPath.Quote(root) + " " + Process.GetCurrentProcess().Id)
            {
                UseShellExecute = false
            });
            return 0;
        }
        int parent;
        if (args.Length != 3 || args[0] != "--remove" || !int.TryParse(args[2], out parent)) return 2;
        try
        {
            using (var original = Process.GetProcessById(parent))
                if (!original.WaitForExit(8000)) throw new IOException("Close the ReflexCore uninstaller and try again.");
        }
        catch (ArgumentException) { }
        string destination = InstallPath.Check(args[1]);
        if (InstallRecord.Read(destination) == null) throw new IOException("No managed ReflexCore installation was found.");
        using (var prompt = new RemovalDialog())
        {
            if (prompt.ShowDialog() != DialogResult.OK) return 1;
            InstallTransaction.Remove(destination, prompt.KeepData);
        }
        MessageBox.Show("ReflexCore was removed.", "ReflexCore", MessageBoxButtons.OK, MessageBoxIcon.Information);
        return 0;
    }
#else
    internal static string Version
    {
        get { return ResourceText("ReflexCore.Version").Trim(); }
    }

    private static Stream Resource(string name)
    {
        Stream stream = Assembly.GetExecutingAssembly().GetManifestResourceStream(name);
        if (stream == null) throw new IOException("The Setup package is missing a required resource.");
        return stream;
    }

    private static string ResourceText(string name)
    {
        using (var reader = new StreamReader(Resource(name))) return reader.ReadToEnd();
    }

    internal static void Extract(string directory, CancellationToken token, Action<int> report)
    {
        Directory.CreateDirectory(directory);
        using (var zip = new ZipArchive(Resource("ReflexCore.Payload.zip"), ZipArchiveMode.Read))
        {
            long total = 0, copied = 0;
            foreach (var entry in zip.Entries) checked { total += entry.Length; }
            var buffer = new byte[128 * 1024];
            foreach (var entry in zip.Entries)
            {
                token.ThrowIfCancellationRequested();
                string relative = entry.FullName.Replace('/', Path.DirectorySeparatorChar).TrimEnd(Path.DirectorySeparatorChar);
                string target = InstallPath.Child(directory, relative);
                if (entry.Name.Length == 0)
                {
                    Directory.CreateDirectory(target);
                    continue;
                }
                Directory.CreateDirectory(Path.GetDirectoryName(target));
                using (var input = entry.Open())
                using (var output = new FileStream(target, FileMode.CreateNew, FileAccess.Write))
                {
                    int length;
                    while ((length = input.Read(buffer, 0, buffer.Length)) != 0)
                    {
                        token.ThrowIfCancellationRequested();
                        output.Write(buffer, 0, length);
                        copied += length;
                        report((int)(copied * 85 / Math.Max(1, total)));
                    }
                }
            }
        }
        string app = Path.Combine(directory, "ReflexCore");
        using (var input = Resource("ReflexCore.Uninstaller"))
        using (var output = File.Create(Path.Combine(app, "ReflexCore-Uninstall.exe"))) input.CopyTo(output);
        if (File.ReadAllText(Path.Combine(app, "VERSION.txt")).Trim() != Version)
            throw new IOException("Package version metadata does not match Setup.");
    }

    internal static bool EnsureFramework(string directory, CancellationToken token)
    {
        using (var key = RegistryKey.OpenBaseKey(RegistryHive.LocalMachine, RegistryView.Registry32))
        using (var framework = key.OpenSubKey(@"SOFTWARE\Microsoft\NET Framework Setup\NDP\v4\Full"))
            if (framework != null && Convert.ToInt32(framework.GetValue("Release", 0)) >= 528040) return false;

        token.ThrowIfCancellationRequested();
        using (var process = Process.Start(new ProcessStartInfo(Path.Combine(directory, @"Prerequisites\net48.exe"), "/passive /norestart")
        {
            Verb = "runas", UseShellExecute = true
        }))
        {
            process.WaitForExit();
            if (process.ExitCode == 3010 || process.ExitCode == 1641) return true;
            if (process.ExitCode != 0) throw new IOException("Microsoft .NET Framework Setup returned " + process.ExitCode + ".");
        }
        return false;
    }
#endif
}
