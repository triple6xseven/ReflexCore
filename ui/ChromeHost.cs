using Microsoft.Win32;
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Web.Script.Serialization;

namespace ReflexCore.Studio;

// The manifest key makes an unpacked build's origin independent of its install
// path. It is public. Profile consent still requires the separate HMAC exchange.
internal static class ChromeHost
{
    internal const string Extension = "fkkilknmgniacnnomimlpdjakoekaklg";
    const string Name = "com.reflexcore.chrome_local_page";
    const string Subkey = @"Software\Google\Chrome\NativeMessagingHosts\" + Name;
    const string Conflict = "Another Chrome host or manifest uses this name. Keep the existing setup or remove it with its original installer.";
    const string InvalidPackage = "Chrome files are missing or incompatible. Repair this Studio installation and try again.";
    static readonly UTF8Encoding Utf8 = new(false, true);
    static readonly object Gate = new();

    internal sealed class SetupError : IOException
    {
        internal SetupError(string message) : base(message) { }
    }

    static string ReadSmall(string path)
    {
        var info = new FileInfo(path);
        if (!info.Exists || info.Length is < 1 or > 8192 || (info.Attributes & FileAttributes.ReparsePoint) != 0)
            throw new SetupError(Conflict);
        using var file = info.OpenRead();
        if (file.Length is < 1 or > 8192) throw new SetupError(Conflict);
        var bytes = new BinaryReader(file).ReadBytes((int)file.Length);
        if (bytes.Length != file.Length) throw new SetupError(Conflict);
        return Utf8.GetString(bytes);
    }

    static Dictionary<string, object> Fields(string path) =>
        new JavaScriptSerializer { MaxJsonLength = 8192, RecursionLimit = 5 }
            .Deserialize<Dictionary<string, object>>(ReadSmall(path));

    static string Native(string root) => Path.Combine(root, "target", "release", "reflexcore.exe");

    internal static string ExtensionFolder(string root)
    {
        string folder = Path.Combine(root, "browser", "chrome");
        try
        {
            foreach (var component in new[] { root, Path.Combine(root, "browser"), folder,
                Path.Combine(root, "target"), Path.Combine(root, "target", "release"), Native(root) })
                if ((File.GetAttributes(component) & FileAttributes.ReparsePoint) != 0)
                    throw new SetupError(InvalidPackage);
            foreach (string part in new[] { "popup.html", "popup.css", "popup.js", "document.js", "tab-document.js", "window-inventory.js",
                "window-check.js", "png-review.js", "png-watch.js", "disclosure-document.js", "disclosure-policy.js" })
            {
                var asset = new FileInfo(Path.Combine(folder, part));
                if (!asset.Exists || asset.Length == 0 || (asset.Attributes & FileAttributes.ReparsePoint) != 0)
                    throw new SetupError(InvalidPackage);
            }
            var contents = Fields(Path.Combine(folder, "manifest.json"));
            if (contents == null || !contents.TryGetValue("key", out var value) || value is not string key ||
                !contents.TryGetValue("manifest_version", out var mv) || !Equals(mv, 3) ||
                !contents.TryGetValue("version", out var version) || !Equals(version, "0.7.1"))
                throw new SetupError(InvalidPackage);
            using var sha = SHA256.Create();
            byte[] digest = sha.ComputeHash(Convert.FromBase64String(key));
            string id = String.Concat(digest.Take(16).Select(b => new string(new[] { (char)('a' + (b >> 4)), (char)('a' + (b & 15)) })));
            if (id != Extension) throw new SetupError(InvalidPackage);
            return folder;
        }
        catch (Exception ex) when (StudioWindow.BrowserCheckError(ex) || ex is FormatException)
        {
            throw new SetupError(InvalidPackage);
        }
    }

    // Match the exact current-user manifest produced by the original setup tool.
    static string Manifest(string root) => new JavaScriptSerializer().Serialize(new
    {
        name = Name, description = "ReflexCore Studio Chrome heading skill", path = Native(root),
        type = "stdio", allowed_origins = new[] { "chrome-extension://" + Extension + "/" }
    });

    static bool Registered(RegistryKey root, string path)
    {
        using var key = root.OpenSubKey(Subkey);
        if (key == null) return false;
        if (key.SubKeyCount != 0 || key.ValueCount != 1 || key.GetValueNames()[0] != "" ||
            key.GetValueKind("") != RegistryValueKind.String || !Equals(key.GetValue(""), path))
            throw new SetupError(Conflict);
        return true;
    }

    static bool Inspect(RegistryKey user, string path)
    {
        foreach (var view in new[] { RegistryView.Registry32, RegistryView.Registry64 })
        {
            using var machine = RegistryKey.OpenBaseKey(RegistryHive.LocalMachine, view);
            using var other = machine.OpenSubKey(Subkey);
            if (other != null) throw new SetupError(Conflict);
        }
        bool found = Registered(user, path);
        using var x86 = RegistryKey.OpenBaseKey(RegistryHive.CurrentUser, RegistryView.Registry32);
        if (Registered(x86, path) && !found) throw new SetupError(Conflict);
        return found;
    }

    static string ManagedRoot(string folder, string receipt)
    {
        var fields = Fields(Path.Combine(folder, receipt));
        if (fields == null || !fields.TryGetValue("Revision", out var r) || r is not string revision ||
            !Regex.IsMatch(revision, @"\A[0-9a-f]{40}\z") || !fields.TryGetValue("RuntimeRoot", out var path) ||
            !Equals(path, Path.Combine(folder, revision))) throw new SetupError(Conflict);
        return (string)path;
    }

    // Only the canonical installation can retarget its exact preceding registered
    // build. An arbitrary executable path or an older, path-based ID is foreign.
    static bool Previous(string folder, string root, string existing)
    {
        var studio = Path.Combine(folder, "studio");
        if (!File.Exists(Path.Combine(studio, "current.json.previous")) ||
            !File.Exists(Path.Combine(studio, "current.json"))) return false;
        return ManagedRoot(studio, "current.json") == root &&
            Manifest(ManagedRoot(studio, "current.json.previous")) == existing;
    }

    internal static void Configure(string root, string folder, bool remove = false)
    {
        lock (Gate)
        {
            root = Path.GetFullPath(root).TrimEnd('\\');
            if (!remove) ExtensionFolder(root);
            if (!Path.IsPathRooted(folder) || folder.StartsWith(@"\\", StringComparison.Ordinal) ||
                (Directory.CreateDirectory(folder).Attributes & FileAttributes.ReparsePoint) != 0)
                throw new SetupError(Conflict);
            string path = Path.Combine(folder, "chrome-local-page-host.json");
            string expected = Manifest(root);
            using var user = RegistryKey.OpenBaseKey(RegistryHive.CurrentUser, RegistryView.Registry64);
            bool registered = Inspect(user, path);
            string prior = File.Exists(path) ? ReadSmall(path) : null;
            if (prior != expected && (registered || prior != null) &&
                !(registered && prior != null && Previous(folder, root, prior))) throw new SetupError(Conflict);
            if (remove)
            {
                if (registered && Inspect(user, path) && ReadSmall(path) == prior)
                    user.DeleteSubKey(Subkey, true);
                if (Inspect(user, path)) throw new SetupError(Conflict);
                if (prior != null && ReadSmall(path) == prior) File.Delete(path);
                if (File.Exists(path)) throw new SetupError(Conflict);
                return;
            }

            string stage = path + "." + Guid.NewGuid().ToString("N");
            string backup = stage + ".previous";
            bool staged = false, published = false, added = false;
            try
            {
                if (prior != expected)
                {
                    using (var file = new FileStream(stage, FileMode.CreateNew, FileAccess.Write, FileShare.None))
                    {
                        staged = true;
                        var bytes = Utf8.GetBytes(expected);
                        file.Write(bytes, 0, bytes.Length);
                        file.Flush(true);
                    }
                    if (prior == null) File.Move(stage, path);
                    else
                    {
                        if (!Inspect(user, path) || ReadSmall(path) != prior) throw new SetupError(Conflict);
                        File.Replace(stage, path, backup);
                    }
                    staged = false;
                    published = true;
                }
                if (!registered)
                {
                    if (Inspect(user, path) || ReadSmall(path) != expected) throw new SetupError(Conflict);
                    using var key = user.CreateSubKey(Subkey);
                    if (key == null || key.SubKeyCount != 0 || key.ValueCount != 0) throw new SetupError(Conflict);
                    key.SetValue("", path, RegistryValueKind.String);
                    added = true;
                }
                if (!Inspect(user, path) || ReadSmall(path) != expected) throw new SetupError(Conflict);
                if (published && prior != null)
                {
                    if (ReadSmall(backup) != prior) throw new SetupError(Conflict);
                    File.Delete(backup);
                }
            }
            catch
            {
                if (added && Registered(user, path) && ReadSmall(path) == expected)
                    user.DeleteSubKey(Subkey, true);
                if (published && ReadSmall(path) == expected)
                {
                    if (prior == null && !Registered(user, path)) File.Delete(path);
                    else if (prior != null && ReadSmall(backup) == prior) File.Replace(backup, path, null);
                }
                throw;
            }
            finally { if (staged) File.Delete(stage); }
        }
    }
}
