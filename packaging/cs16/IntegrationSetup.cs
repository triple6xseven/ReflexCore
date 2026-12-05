using Microsoft.Win32;
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Reflection;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows.Forms;

internal static class IntegrationSetup
{
    internal const string Title = "ReflexCore CS 1.6 Add-on";

    [STAThread]
    private static int Main(string[] args)
    {
        try
        {
            if (args.Length != 0)
            {
                if (args.Length != 7 || args[0] != "--apply") return 2;
                var effect = Apply(args[1], args[2], args[3], args[4], args[5]).GetAwaiter().GetResult();
                File.WriteAllText(args[6], effect.Item2, new UTF8Encoding(false));
                return effect.Item1;
            }
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            using (var wizard = new IntegrationWizard()) return wizard.ShowDialog() == DialogResult.OK ? 0 : 1;
        }
        catch (Exception error)
        {
            if (args.Length == 7) File.WriteAllText(args[6], error.Message, new UTF8Encoding(false));
            else if (args.Length == 0) MessageBox.Show(error.Message, Title, MessageBoxButtons.OK, MessageBoxIcon.Error);
            return 1;
        }
    }

    private static string Quote(string value)
    {
        return "\"" + Regex.Replace(value, @"(\\*)(""|$)", match =>
            match.Groups[1].Value + match.Groups[1].Value +
            (match.Groups[2].Value.Length == 0 ? "" : "\\\"")) + "\"";
    }

    private static async Task<string> ReadOutput(StreamReader reader, IProgress<string> progress)
    {
        var result = new StringBuilder();
        const string prefix = "progress: ";
        string line;
        while ((line = await reader.ReadLineAsync().ConfigureAwait(false)) != null)
        {
            if (line.StartsWith(prefix, StringComparison.Ordinal))
            {
                if (progress != null) progress.Report(line.Substring(prefix.Length));
            }
            else result.AppendLine(line);
        }
        return result.ToString();
    }

    internal static async Task<Tuple<int, string>> Apply(string action, string studio, string client, string server, string destination,
        IProgress<string> progress = null, CancellationToken cancellation = default(CancellationToken))
    {
        if (!new[] { "Install", "Inspect", "Rollback", "Uninstall" }.Contains(action))
            throw new ArgumentException("Choose a supported integration operation.");
        string stage = Path.Combine(Path.GetTempPath(), "ReflexCore-CS16-" + Guid.NewGuid().ToString("N"));
        InstallPath.RejectLinks(stage);
        Directory.CreateDirectory(stage);
        try
        {
            using (var resource = Assembly.GetExecutingAssembly().GetManifestResourceStream("ReflexCore.CS16.zip"))
            using (var zip = new ZipArchive(resource, ZipArchiveMode.Read))
            {
                foreach (var entry in zip.Entries)
                {
                    cancellation.ThrowIfCancellationRequested();
                    if (entry.Name.Length == 0) continue;
                    string path = InstallPath.Child(stage, entry.FullName);
                    Directory.CreateDirectory(Path.GetDirectoryName(path));
                    entry.ExtractToFile(path);
                }
            }

            var parts = new List<string> {
                "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned",
                "-File", Quote(Path.Combine(stage, "Install-CS16Integration.ps1")),
                "-Action", action, "-Studio", Quote(studio)
            };
            foreach (var arg in new[] { Tuple.Create("-Client", client), Tuple.Create("-ServerSource", server), Tuple.Create("-Destination", destination) })
            {
                if (!String.IsNullOrWhiteSpace(arg.Item2)) { parts.Add(arg.Item1); parts.Add(Quote(arg.Item2)); }
            }
            if (action == "Install" && String.IsNullOrWhiteSpace(server)) parts.Add("-AcquireServer");
            if (cancellation.CanBeCanceled) parts.Add("-AllowCancel");
            using (var owner = Process.GetCurrentProcess())
            {
                parts.Add(String.Format(System.Globalization.CultureInfo.InvariantCulture,
                    "-OwnerId {0} -OwnerCreated {1}", owner.Id, owner.StartTime.ToUniversalTime().ToFileTimeUtc()));
            }
            string host = Path.Combine(Environment.SystemDirectory, @"WindowsPowerShell\v1.0\powershell.exe");
            using (cancellation.Register(() => File.WriteAllText(Path.Combine(stage, "cancel.signal"), "")))
            using (var worker = Process.Start(new ProcessStartInfo(host, String.Join(" ", parts)) {
                WorkingDirectory = stage, CreateNoWindow = true, UseShellExecute = false,
                RedirectStandardOutput = true, RedirectStandardError = true
            }))
            {
                var output = ReadOutput(worker.StandardOutput, progress);
                var errors = worker.StandardError.ReadToEndAsync();
                await Task.WhenAll(output, errors).ConfigureAwait(false);
                worker.WaitForExit();
                if (worker.ExitCode != 0) cancellation.ThrowIfCancellationRequested();
                return Tuple.Create(worker.ExitCode, (worker.ExitCode == 0 || errors.Result.Trim().Length == 0 ? output.Result : errors.Result).Trim());
            }
        }
        finally { InstallPath.DeleteOwnedTree(stage); }
    }

    internal static string DetectStudio()
    {
        string current = CanonicalStudio();
        if (current.Length != 0) return current;
        using (var uninstall = Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Uninstall"))
        {
            if (uninstall == null) return "";
            foreach (string key in uninstall.GetSubKeyNames().Where(name => name.StartsWith("ReflexCore", StringComparison.OrdinalIgnoreCase)))
            {
                using (var entry = uninstall.OpenSubKey(key))
                {
                    string root = entry == null ? "" : entry.GetValue("InstallLocation") as string;
                    if (!String.IsNullOrEmpty(root) && File.Exists(Path.Combine(root, "ReflexCore.exe"))) return root;
                }
            }
        }
        return "";
    }

    private static string CanonicalStudioDirectory()
    {
        return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), @"ReflexCore\studio");
    }

    private static string CanonicalStudio()
    {
        string folder = CanonicalStudioDirectory();
        var path = new FileInfo(Path.Combine(folder, "current.json"));
        try
        {
            if (!path.Exists || path.Length > 16384) return "";
            var selection = new JavaScriptSerializer().Deserialize<Dictionary<string, object>>(File.ReadAllText(path.FullName));
            object value;
            if (selection == null || !selection.TryGetValue("RuntimeRoot", out value)) return "";
            string runtime = value as string;
            if (!String.IsNullOrWhiteSpace(runtime) &&
                Path.GetFullPath(runtime).StartsWith(folder + Path.DirectorySeparatorChar, StringComparison.OrdinalIgnoreCase) &&
                File.Exists(Path.Combine(runtime, "ReflexCore.exe"))) return runtime;
        }
        catch (IOException) { }
        catch (UnauthorizedAccessException) { }
        catch (ArgumentException) { }
        catch (InvalidOperationException) { }
        catch (NotSupportedException) { }
        return "";
    }

    internal static void OpenStudio(string root)
    {
        string launcher = Path.Combine(CanonicalStudioDirectory(), "Launch-Current.vbs");
        if (String.Equals(root, CanonicalStudio(), StringComparison.OrdinalIgnoreCase) && File.Exists(launcher))
            Process.Start(Path.Combine(Environment.SystemDirectory, "wscript.exe"), Quote(launcher));
        else
            Process.Start(Path.Combine(root, "ReflexCore.exe"));
    }
}
