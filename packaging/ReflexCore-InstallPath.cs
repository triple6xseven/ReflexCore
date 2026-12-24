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

    // Windows argv rules: whitespace delimits only outside double quotes;
    // runs of backslashes before a quote either escape it or halve the slashes.
    // Keep an incomplete tail for conservative handling of a known launcher.
    static List<string> WindowsArguments(string command, out bool complete)
    {
        var args = new List<string>();
        complete = true;
        if (command.Length > 32767 || command.IndexOf('\0') >= 0)
        {
            complete = false;
            return args;
        }
        int i = 0;
        while (i < command.Length)
        {
            while (i < command.Length && (command[i] == ' ' || command[i] == '\t')) i++;
            if (i == command.Length) break;
            var value = new StringBuilder();
            bool quoted = false;
            while (i < command.Length)
            {
                if (!quoted && (command[i] == ' ' || command[i] == '\t')) break;
                int slashes = 0;
                while (i < command.Length && command[i] == '\\') { slashes++; i++; }
                if (i < command.Length && command[i] == '"')
                {
                    value.Append('\\', slashes / 2);
                    if (slashes % 2 != 0) { value.Append('"'); i++; }
                    else
                    {
                        i++;
                        if (quoted && i < command.Length && command[i] == '"') { value.Append('"'); i++; }
                        else quoted = !quoted;
                    }
                }
                else
                {
                    value.Append('\\', slashes);
                    if (i == command.Length || (!quoted && (command[i] == ' ' || command[i] == '\t'))) break;
                    value.Append(command[i++]);
                }
            }
            if (quoted) complete = false;
            args.Add(value.ToString());
        }
        return args;
    }

    static string OptionName(string argument, out string inline)
    {
        int separator = argument.IndexOf(':');
        inline = separator < 0 ? null : argument.Substring(separator + 1);
        return separator < 0 ? argument : argument.Substring(0, separator);
    }

    static bool OptionPrefix(string option, string name)
    {
        return option.Length > 1 && name.StartsWith(option, StringComparison.OrdinalIgnoreCase);
    }

    // Compare fully-qualified Windows drive paths lexically. Relative, device,
    // provider and otherwise ambiguous paths cannot exclude this installation.
    static bool TryDirectoryPath(string path, out string full)
    {
        full = null;
        if (String.IsNullOrEmpty(path) || path.Length < 3 ||
            !(path[0] >= 'A' && path[0] <= 'Z' || path[0] >= 'a' && path[0] <= 'z') ||
            path[1] != ':' || (path[2] != '\\' && path[2] != '/')) return false;
        var parts = new List<string>();
        foreach (string part in path.Substring(3).Split('\\', '/'))
        {
            if (part.Length == 0 || part == ".") continue;
            if (part == "..")
            {
                if (parts.Count == 0) return false;
                parts.RemoveAt(parts.Count - 1);
                continue;
            }
            if (part.EndsWith(".", StringComparison.Ordinal) || part.EndsWith(" ", StringComparison.Ordinal) ||
                part.Any(c => c < 32 || "<>:\"|?*".IndexOf(c) >= 0)) return false;
            parts.Add(part);
        }
        full = path.Substring(0, 2) + "\\" + String.Join("\\", parts);
        full = full.TrimEnd('\\');
        return true;
    }

    // Pure process predicate: do not query or signal any process here.
    internal static bool UsesInstallation(string root, string processName, string executablePath, string commandLine)
    {
        executablePath = executablePath ?? "";
        commandLine = commandLine ?? "";
        if (Inside(root, executablePath) || commandLine.IndexOf(root.TrimEnd('\\') + "\\", StringComparison.OrdinalIgnoreCase) >= 0)
            return true;
        if (!String.Equals(processName, "powershell.exe", StringComparison.OrdinalIgnoreCase)) return false;
        bool complete;
        var args = WindowsArguments(commandLine, out complete);
        for (int i = 1; i < args.Count; i++)
        {
            string value, option = OptionName(args[i], out value);
            // Never interpret script text after a PowerShell command or encoded
            // command as host options.
            if (OptionPrefix(option, "-Command") || OptionPrefix(option, "-EncodedCommand") ||
                String.Equals(option, "-ec", StringComparison.OrdinalIgnoreCase)) return false;
            if (!OptionPrefix(option, "-File")) continue;
            if (String.IsNullOrEmpty(value))
            {
                if (++i == args.Count) return false;
                value = args[i];
            }
            string script = value.Substring(value.LastIndexOfAny(new[] {'\\', '/'}) + 1);
            if (!String.Equals(script, "ReflexCore-Mcp.ps1", StringComparison.OrdinalIgnoreCase)) return false;
            // A recognized external launcher can select the exact installation
            // without a trailing slash. Reject ambiguous explicit bindings.
            if (!complete) return true;
            string directory, scriptPath;
            if (!TryDirectoryPath(root, out directory) ||
                !TryDirectoryPath(value, out scriptPath) || Inside(directory, scriptPath)) return true;
            bool named = false;
            string positional = null;
            for (i++; i < args.Count; i++)
            {
                // The script has exactly two parameters: the DeveloperTools
                // switch and RuntimeRoot, which can also be supplied positionally.
                // Recognize their unambiguous prefixes, including inline values.
                option = OptionName(args[i], out value);
                if (option.StartsWith("--", StringComparison.Ordinal) && option.Length > 2)
                    option = option.Substring(1);
                if (OptionPrefix(option, "-DeveloperTools")) continue;
                if (!OptionPrefix(option, "-RuntimeRoot"))
                {
                    if (option.Length > 1 && option.StartsWith("-", StringComparison.Ordinal))
                    {
                        // An unrelated named script argument is not the runtime
                        // parameter (nor is its associated value positional).
                        if (String.IsNullOrEmpty(value) && i + 1 < args.Count &&
                            !args[i + 1].StartsWith("-", StringComparison.Ordinal)) i++;
                    }
                    else if (positional == null) positional = args[i];
                    continue;
                }
                named = true;
                if (String.IsNullOrEmpty(value))
                {
                    if (++i == args.Count) return true;
                    value = args[i];
                }
                string runtime;
                if (!TryDirectoryPath(value, out runtime) ||
                    String.Equals(directory, runtime, StringComparison.OrdinalIgnoreCase) || Inside(directory, runtime)) return true;
            }
            if (!named && positional != null)
            {
                string runtime;
                if (!TryDirectoryPath(positional, out runtime) ||
                    String.Equals(directory, runtime, StringComparison.OrdinalIgnoreCase) || Inside(directory, runtime)) return true;
            }
            return false;
        }
        return false;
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
                if (UsesInstallation(root, Convert.ToString(process["Name"]),
                    Convert.ToString(process["ExecutablePath"]), Convert.ToString(process["CommandLine"])))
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
