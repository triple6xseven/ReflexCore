using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Management;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;
using Microsoft.Win32;

internal static class InstallPath
{
    internal static bool Exists(string path)
    {
        try { File.GetAttributes(path); return true; }
        catch (FileNotFoundException) { return false; }
        catch (DirectoryNotFoundException) { return false; }
    }

    internal static void RejectLinks(string path)
    {
        for (string current = path; current != null; current = Path.GetDirectoryName(current))
            if (Exists(current) && (File.GetAttributes(current) & FileAttributes.ReparsePoint) != 0)
                throw new IOException("Choose a folder without junctions or symbolic links.");
    }

    internal static string Check(string path)
    {
        path = Environment.ExpandEnvironmentVariables(path.Trim());
        if (path.Length < 4 || !Char.IsLetter(path[0]) || path[1] != ':' || path[2] != '\\')
            throw new IOException("Choose an absolute folder on a local drive.");
        string full = Path.GetFullPath(path).TrimEnd('\\');
        string volume = Path.GetPathRoot(full + "\\");
        if (full.Length <= 3 || full.Length > 150 || new DriveInfo(volume).DriveType != DriveType.Fixed)
            throw new IOException("Choose a dedicated folder on a local fixed drive with a shorter path.");
        foreach (string segment in full.Substring(3).Split('\\'))
            if (segment.Length == 0 || segment.EndsWith(".") || segment.EndsWith(" ") || segment.IndexOfAny(Path.GetInvalidFileNameChars()) >= 0)
                throw new IOException("Choose a folder with a valid Windows name.");
        string windows = Environment.GetFolderPath(Environment.SpecialFolder.Windows);
        if (Inside(windows, full) || String.Equals(windows, full, StringComparison.OrdinalIgnoreCase))
            throw new IOException("The Windows system directory cannot be used.");
        RejectLinks(full);
        if (File.Exists(full)) throw new IOException("A file is already using the installation path.");
        return full;
    }

    internal static bool Inside(string root, string path)
    {
        return path.StartsWith(root.TrimEnd('\\') + "\\", StringComparison.OrdinalIgnoreCase);
    }

    internal static string Child(string root, string relative)
    {
        if (relative.Length == 0 || relative.IndexOf(':') >= 0 || Path.IsPathRooted(relative))
            throw new IOException("An installation record contains an invalid path.");
        foreach (var part in relative.Split('\\', '/'))
            if (part == "" || part == "." || part == ".." || part.EndsWith(" ") || part.EndsWith("."))
                throw new IOException("An installation record contains an invalid path.");
        string path = Path.GetFullPath(Path.Combine(root, relative));
        if (!Inside(root, path)) throw new IOException("An installation record points outside its folder.");
        return path;
    }

    internal static IEnumerable<string> Walk(string root, bool programOnly, string basePath = null)
    {
        basePath = basePath ?? root;
        foreach (var item in Directory.EnumerateFileSystemEntries(root))
        {
            if (programOnly && (String.Equals(item, Path.Combine(basePath, "data"), StringComparison.OrdinalIgnoreCase)
                || String.Equals(item, Path.Combine(basePath, @"companion3d\.godot"), StringComparison.OrdinalIgnoreCase))) continue;
            var attributes = File.GetAttributes(item);
            if ((attributes & FileAttributes.ReparsePoint) != 0)
                throw new IOException("A linked path was found in the installation.");
            if ((attributes & FileAttributes.Directory) == 0) yield return item;
            else foreach (string child in Walk(item, programOnly, basePath)) yield return child;
        }
    }

    internal static void DeleteOwnedTree(string path)
    {
        if (!Directory.Exists(path)) return;
        RejectLinks(path);
        foreach (string file in Walk(path, false)) { }
        Directory.Delete(path, true);
    }

    internal static void RequireClosed(string root)
    {
        using (var query = new ManagementObjectSearcher(
            "SELECT Name,ExecutablePath,CommandLine FROM Win32_Process WHERE Name='ReflexCore.exe' OR Name='ReflexCore.StudioHost.exe' OR Name='Godot.exe' OR Name='reflexcore.exe' OR Name='powershell.exe' OR Name='wscript.exe'"))
        using (var results = query.Get())
        {
            foreach (ManagementObject process in results)
            using (process)
            {
                string exe = Convert.ToString(process["ExecutablePath"]);
                string command = Convert.ToString(process["CommandLine"]);
                if (Inside(root, exe) || command.IndexOf(root + "\\", StringComparison.OrdinalIgnoreCase) >= 0)
                    throw new IOException("Exit ReflexCore Studio, the tray, and its workers before changing this installation.");
            }
        }
    }

    internal static string Quote(string value) { return "\"" + value + "\""; }

    internal static Mutex Lock(string root)
    {
        string key;
        using (var hash = SHA256.Create()) key = BitConverter.ToString(hash.ComputeHash(Encoding.UTF8.GetBytes(root.ToUpperInvariant()))).Replace("-", "");
        var gate = new Mutex(false, "Local\\ReflexCoreSetup-" + key);
        try
        {
            if (!gate.WaitOne(0)) throw new IOException("Another Setup operation is using this folder.");
        }
        catch (AbandonedMutexException) { }
        catch { gate.Dispose(); throw; }
        return gate;
    }
}

internal sealed class InstallRecord
{
    internal const string FileName = ".reflexcore-install.json";
    internal const string Retained = ".reflexcore-retained";
    public string Id { get; set; }
    public string Transaction { get; set; }
    public string Version { get; set; }
    public string[] Files { get; set; }
    public bool Desktop { get; set; }
    public bool StartMenu { get; set; }
    public bool Startup { get; set; }

    internal static bool IsId(string id)
    {
        Guid parsed;
        return Guid.TryParseExact(id, "N", out parsed);
    }

    internal static InstallRecord Read(string root)
    {
        string path = Path.Combine(root, FileName);
        if (!InstallPath.Exists(path)) return null;
        InstallPath.RejectLinks(path);
        if (new FileInfo(path).Length > 512 * 1024) throw new IOException("The installation record is too large.");
        var record = new JavaScriptSerializer().Deserialize<InstallRecord>(File.ReadAllText(path));
        if (record == null || !IsId(record.Id) || !IsId(record.Transaction) || record.Files == null
            || record.Files.Length > 8192 || !record.Files.Contains("ReflexCore-Uninstall.exe", StringComparer.OrdinalIgnoreCase))
            throw new IOException("The installation record could not be validated.");
        foreach (string name in record.Files)
        {
            InstallPath.Child(root, name);
            if (name.Equals(FileName, StringComparison.OrdinalIgnoreCase) ||
                name.Split('\\', '/')[0].Equals("data", StringComparison.OrdinalIgnoreCase))
                throw new IOException("The installation record includes a reserved path.");
        }
        return record;
    }

    internal void Write(string root)
    {
        File.WriteAllText(Path.Combine(root, FileName), new JavaScriptSerializer().Serialize(this));
    }

    internal static string DetectRetained(string root)
    {
        string marker = Path.Combine(root, Retained);
        if (!InstallPath.Exists(marker)) return null;
        InstallPath.RejectLinks(marker);
        if (new FileInfo(marker).Length != 32) throw new IOException("The retained data marker is invalid.");
        string id = File.ReadAllText(marker);
        if (!IsId(id)) throw new IOException("The retained data marker is invalid.");
        return id;
    }

    internal static InstallRecord Inspect(string root)
    {
        var current = Read(root);
        if (current != null)
        {
            var names = new HashSet<string>(current.Files, StringComparer.OrdinalIgnoreCase) { FileName };
            InstallPath.RejectLinks(Path.Combine(root, @"companion3d\.godot"));
            if (InstallPath.Walk(root, true).Any(path => !names.Contains(path.Substring(root.Length + 1))))
                throw new IOException("The installation has files outside its managed inventory. Move those files to a safe location before upgrading.");
            return current;
        }

        if (Directory.Exists(root) && Directory.EnumerateFileSystemEntries(root).Any())
        {
            var retained = DetectRetained(root);
            if (retained == null || Directory.EnumerateFileSystemEntries(root).Any(path =>
                !Path.GetFileName(path).Equals("data", StringComparison.OrdinalIgnoreCase) && !Path.GetFileName(path).Equals(Retained, StringComparison.OrdinalIgnoreCase)))
                throw new IOException("This folder contains a portable, older, or unrelated installation. Choose an empty folder.");
        }
        return null;
    }
}

internal static class InstallTransaction
{
    private const string WorkspaceMarker = "owner";
    private const string Journal = "publish";

#if !UNINSTALLER
    internal static bool Install(string root, bool desktop, bool menu, bool startup, CancellationToken token, Action<int> progress, Action sealing)
    {
        using (var gate = InstallPath.Lock(root))
        {
            try
            {
                Directory.CreateDirectory(Path.GetDirectoryName(root));
                string work = root + ".reflexcore-setup";
                Recover(root, work);
                var old = InstallRecord.Inspect(root);
                InstallPath.RequireClosed(root);
                if (InstallPath.Exists(work)) throw new IOException("The Setup work folder already exists.");
                Directory.CreateDirectory(work);
                File.WriteAllText(Path.Combine(work, WorkspaceMarker), root);
                string staged = Path.Combine(work, "ReflexCore");
                string backup = Path.Combine(work, "previous");
                string priorData = Path.Combine(root, "data");
                bool published = false;
                try
                {
                    Setup.Extract(work, token, progress);
                    bool restart = Setup.EnsureFramework(work, token);
                    var record = new InstallRecord
                    {
                        Id = old != null ? old.Id : InstallRecord.DetectRetained(root) ?? Guid.NewGuid().ToString("N"),
                        Transaction = Guid.NewGuid().ToString("N"),
                        Version = Setup.Version,
                        Files = InstallPath.Walk(staged, true).Select(path => path.Substring(staged.Length + 1)).ToArray(),
                        Desktop = desktop,
                        StartMenu = menu,
                        Startup = startup
                    };
                    record.Write(staged);
                    InstallPath.RejectLinks(root);
                    var current = InstallRecord.Inspect(root);
                    if ((current == null) != (old == null) || (old != null && current.Transaction != old.Transaction))
                        throw new IOException("The installation changed while Setup was preparing files.");
                    InstallPath.RejectLinks(priorData);
                    bool hadData = Directory.Exists(priorData);
                    bool hadRoot = Directory.Exists(root);
                    if (hadData) InstallPath.DeleteOwnedTree(Path.Combine(staged, "data"));
                    ShellRegistration.Validate(root, record);
                    InstallPath.RequireClosed(root);
                    sealing();
                    token.ThrowIfCancellationRequested();
                    string journal = Path.Combine(work, Journal);
                    var lines = new[] { record.Transaction, hadRoot ? "1" : "0", hadData ? "1" : "0" };
                    using (var stream = new FileStream(journal + ".new", FileMode.CreateNew, FileAccess.Write))
                    {
                        using (var writer = new StreamWriter(stream, new UTF8Encoding(false), 1024, true))
                        {
                            foreach (var line in lines) writer.WriteLine(line);
                        }
                        stream.Flush(true);
                    }
                    File.Move(journal + ".new", journal);
                    if (hadRoot) Directory.Move(root, backup);
                    Directory.Move(staged, root);
                    if (hadData) Directory.Move(Path.Combine(backup, "data"), Path.Combine(root, "data"));
                    ShellRegistration.Apply(root, record);
                    File.Delete(journal);
                    published = true;
                    progress(100);
                    return restart;
                }
                finally
                {
                    if (!published) Recover(root, work);
                    else
                    {
                        try { InstallPath.DeleteOwnedTree(work); }
                        catch (IOException) { }
                        catch (UnauthorizedAccessException) { }
                    }
                }
            }
            finally { gate.ReleaseMutex(); }
        }
    }
#endif

    private static void Recover(string root, string work)
    {
        if (!InstallPath.Exists(work)) return;
        InstallPath.RejectLinks(work);
        string owner = Path.Combine(work, WorkspaceMarker);
        InstallPath.RejectLinks(owner);
        if (!File.Exists(owner) || new FileInfo(owner).Length > 1024 || !String.Equals(File.ReadAllText(owner), root, StringComparison.OrdinalIgnoreCase))
            throw new IOException("An unrecognized Setup work folder exists next to the destination.");
        string journal = Path.Combine(work, Journal);
        InstallPath.RejectLinks(journal);
        if (File.Exists(journal))
        {
            InstallPath.RequireClosed(root);
            if (new FileInfo(journal).Length > 128) throw new IOException("The Setup rollback journal is invalid.");
            string[] lines = File.ReadAllLines(journal);
            if (lines.Length != 3 || !InstallRecord.IsId(lines[0]) || (lines[1] != "0" && lines[1] != "1") || (lines[2] != "0" && lines[2] != "1"))
                throw new IOException("The Setup rollback journal is invalid.");
            string backup = Path.Combine(work, "previous");
            InstallPath.RejectLinks(backup);
            var current = InstallRecord.Read(root);
            if (current != null && current.Transaction == lines[0])
            {
                if (lines[1] == "1" && !Directory.Exists(backup))
                    throw new IOException("The previous installation could not be located for rollback.");
                if (lines[2] == "1")
                {
                    string oldData = Path.Combine(backup, "data");
                    string newData = Path.Combine(root, "data");
                    InstallPath.RejectLinks(oldData);
                    InstallPath.RejectLinks(newData);
                    if (!Directory.Exists(oldData)) Directory.Move(newData, oldData);
                }
                ShellRegistration.Clear(root, current);
                Directory.Move(root, Path.Combine(work, "cancelled"));
            }
            if (Directory.Exists(backup))
            {
                if (InstallPath.Exists(root)) throw new IOException("Setup cannot restore over a folder that appeared during recovery.");
                Directory.Move(backup, root);
            }
            var previous = InstallRecord.Read(root);
            if (previous != null) ShellRegistration.Apply(root, previous);
            File.Delete(journal);
        }
        InstallPath.DeleteOwnedTree(work);
    }

    internal static void Remove(string root, bool keepData)
    {
        using (var gate = InstallPath.Lock(root))
        {
            try
            {
                Recover(root, root + ".reflexcore-setup");
                var record = InstallRecord.Read(root);
                if (record == null) throw new IOException("This folder is not a managed ReflexCore installation.");
                InstallPath.RequireClosed(root);
                string data = Path.Combine(root, "data");
                if (!keepData)
                {
                    InstallPath.RejectLinks(data);
                    if (Directory.Exists(data))
                        foreach (string file in InstallPath.Walk(data, false)) { }
                }
                var files = record.Files.Select(name => InstallPath.Child(root, name)).ToArray();
                foreach (string path in files) InstallPath.RejectLinks(path);
                string uninstaller = Path.Combine(root, "ReflexCore-Uninstall.exe");
                foreach (string path in files.Where(path => !String.Equals(path, uninstaller, StringComparison.OrdinalIgnoreCase)))
                {
                    if (File.Exists(path)) File.Delete(path);
                    for (string dir = Path.GetDirectoryName(path); dir != root && Directory.Exists(dir) && !Directory.EnumerateFileSystemEntries(dir).Any(); dir = Path.GetDirectoryName(dir))
                        Directory.Delete(dir);
                }
                InstallPath.DeleteOwnedTree(Path.Combine(root, @"companion3d\.godot"));
                var companion = Path.Combine(root, "companion3d");
                if (Directory.Exists(companion) && !Directory.EnumerateFileSystemEntries(companion).Any()) Directory.Delete(companion);
                if (!keepData) InstallPath.DeleteOwnedTree(data);
                if (keepData && Directory.Exists(data))
                    File.WriteAllText(Path.Combine(root, InstallRecord.Retained), record.Id);
                else File.Delete(Path.Combine(root, InstallRecord.Retained));
                ShellRegistration.Clear(root, record);
                File.Delete(uninstaller);
                File.Delete(Path.Combine(root, InstallRecord.FileName));
                if (!Directory.EnumerateFileSystemEntries(root).Any()) Directory.Delete(root);
            }
            finally { gate.ReleaseMutex(); }
        }
    }
}
