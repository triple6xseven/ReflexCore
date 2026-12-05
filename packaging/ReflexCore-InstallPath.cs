using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Management;
using System.Security.Cryptography;
using System.Text;
using System.Threading;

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
