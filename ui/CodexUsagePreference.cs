using System;
using System.IO;
using System.Text;
using System.Text.RegularExpressions;

namespace ReflexCore.Studio
{
    // One opt-in per Windows profile. Only an exact 32-byte epoch means on.
    // Turning it back on never makes an in-flight sample current again.
    internal static class CodexUsagePreference
    {
        internal static string Location(string local)
        {
            if (string.IsNullOrWhiteSpace(local) || !Path.IsPathRooted(local))
                throw new IOException("Local settings are unavailable.");
            return Path.Combine(local, "ReflexCore", "codex-usage.v1");
        }

        internal static bool Enabled(string local)
        {
            try
            {
                var path = Location(local);
                var info = new FileInfo(path);
                if (!info.Exists || info.Length != 32 || (info.Attributes & FileAttributes.ReparsePoint) != 0)
                    return false;
                using (var stream = File.Open(path, FileMode.Open, FileAccess.Read, FileShare.Read))
                {
                    var bytes = new byte[32];
                    return stream.Length == bytes.Length && stream.Read(bytes, 0, bytes.Length) == bytes.Length &&
                        Regex.IsMatch(Encoding.ASCII.GetString(bytes), @"\A[a-f0-9]{32}\z");
                }
            }
            catch (IOException) { return false; }
            catch (UnauthorizedAccessException) { return false; }
            catch (ArgumentException) { return false; }
        }

        internal static void Set(string local, bool enabled)
        {
            string path = Location(local);
            Directory.CreateDirectory(Path.GetDirectoryName(path));
            string temp = path + "." + Guid.NewGuid().ToString("N") + ".tmp";
            try
            {
                using (var writer = new StreamWriter(File.Open(temp, FileMode.CreateNew, FileAccess.Write, FileShare.None), Encoding.ASCII))
                    writer.Write(enabled ? Guid.NewGuid().ToString("N") : "off");
                if (File.Exists(path))
                {
                    if ((File.GetAttributes(path) & FileAttributes.ReparsePoint) != 0)
                        throw new IOException("The preference location changed.");
                    File.Replace(temp, path, path + ".previous");
                }
                else File.Move(temp, path);
                if (Enabled(local) != enabled) throw new IOException("The preference changed while saving.");
            }
            finally
            {
                try { File.Delete(temp); }
                catch (IOException) { }
                catch (UnauthorizedAccessException) { }
            }
        }
    }
}
