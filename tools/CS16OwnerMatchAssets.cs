using System;
using System.Collections.Generic;
using System.IO;
using System.Security.Cryptography;
using System.Text.RegularExpressions;

namespace ReflexCore.CS16
{
    public static class OwnerMatchAssets
    {
        static readonly char[] InvalidFileName = Path.GetInvalidFileNameChars();
        static readonly Regex Checksum = new Regex("^[a-fA-F0-9]{64}$", RegexOptions.CultureInvariant);

        static string ChildPath(string root, string relative)
        {
            if (string.IsNullOrEmpty(relative) || relative.Length > 220 || relative.Contains("\\"))
                throw new InvalidDataException("Invalid path in the CS 1.6 package.");
            foreach (string part in relative.Split('/'))
            {
                if (part.Length == 0 || part.EndsWith(".", StringComparison.Ordinal) ||
                    part.EndsWith(" ", StringComparison.Ordinal) || part.IndexOfAny(InvalidFileName) >= 0)
                    throw new InvalidDataException("Invalid path in the CS 1.6 package.");
            }
            return Path.GetFullPath(Path.Combine(root, relative));
        }

        static void AssertPlainPath(string path)
        {
            if (path.StartsWith(@"\\", StringComparison.Ordinal))
                throw new InvalidDataException("Choose an ordinary local CS installation.");
            // This also checks the directory entry of dangling reparse points.
            for (string part = path; !string.IsNullOrEmpty(part); part = Path.GetDirectoryName(part))
            {
                try
                {
                    if ((File.GetAttributes(part) & FileAttributes.ReparsePoint) != 0)
                        throw new InvalidDataException("Choose a CS installation without linked files or folders.");
                }
                catch (FileNotFoundException) { }
                catch (DirectoryNotFoundException) { }
            }
        }

        static void CheckCancellation(int index, Func<bool> cancelled)
        {
            if (index % 32 == 0 && cancelled())
                throw new OperationCanceledException("Match startup cancelled.");
        }

        public static long MeasureBytes(string source, string[] paths, Func<bool> cancelled)
        {
            long total = 0;
            for (int i = 0; i < paths.Length; ++i)
            {
                CheckCancellation(i, cancelled);
                string path = ChildPath(source, paths[i]);
                AssertPlainPath(path);
                total = checked(total + new FileInfo(path).Length);
            }
            return total;
        }

        public static void Copy(string source, string destination, string[] paths, string[] digests,
            Func<bool> cancelled)
        {
            if (paths.Length != digests.Length)
                throw new InvalidDataException("Invalid asset inventory for the Reflex match.");
            using (var sha = SHA256.Create())
            {
                for (int i = 0; i < paths.Length; ++i)
                {
                    CheckCancellation(i, cancelled);
                    if (!Checksum.IsMatch(digests[i] ?? string.Empty))
                        throw new InvalidDataException("Invalid checksum in the Reflex match asset inventory.");
                    string origin = ChildPath(source, paths[i]);
                    string target = ChildPath(destination, paths[i]);
                    AssertPlainPath(origin);
                    AssertPlainPath(target);
                    Directory.CreateDirectory(Path.GetDirectoryName(target));
                    File.Copy(origin, target, false);
                    AssertPlainPath(target);
                    using (var stream = File.OpenRead(target))
                    {
                        string actual = BitConverter.ToString(sha.ComputeHash(stream)).Replace("-", "");
                        if (!string.Equals(actual, digests[i], StringComparison.OrdinalIgnoreCase))
                            throw new InvalidDataException("Integration file changed: " + Path.GetFileName(target) +
                                ". Restore the verified copy or open Setup to review repair.");
                    }
                }
            }
        }

        // A prepared match owns the whole tree. Refuse extra files as well as
        // replacements so an unsealed loader or configuration cannot be reused.
        public static Dictionary<string, string> Inventory(string root, Func<bool> cancelled)
        {
            root = Path.GetFullPath(root).TrimEnd(Path.DirectorySeparatorChar);
            AssertPlainPath(root);
            var pending = new Stack<string>();
            var result = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
            pending.Push(root);
            int count = 0;
            using (var sha = SHA256.Create())
            {
                while (pending.Count != 0)
                {
                    foreach (string entry in Directory.EnumerateFileSystemEntries(pending.Pop()))
                    {
                        CheckCancellation(count, cancelled);
                        if (++count > 16000)
                            throw new InvalidDataException("The prepared match inventory exceeds its limit.");
                        var attributes = File.GetAttributes(entry);
                        if ((attributes & FileAttributes.ReparsePoint) != 0)
                            throw new InvalidDataException("The prepared match contains linked files or folders.");
                        if ((attributes & FileAttributes.Directory) != 0)
                        {
                            pending.Push(entry);
                            continue;
                        }
                        string relative = entry.Substring(root.Length + 1).Replace('\\', '/');
                        ChildPath(root, relative);
                        using (var stream = File.OpenRead(entry))
                            result.Add(relative, BitConverter.ToString(sha.ComputeHash(stream)).Replace("-", ""));
                    }
                }
            }
            return result;
        }

        public static void Verify(string root, Dictionary<string, string> expected, Func<bool> cancelled)
        {
            var actual = Inventory(root, cancelled);
            if (actual.Count != expected.Count)
                throw new InvalidDataException("The prepared match file inventory changed.");
            foreach (var file in actual)
            {
                string digest;
                if (!expected.TryGetValue(file.Key, out digest) ||
                    !string.Equals(file.Value, digest, StringComparison.OrdinalIgnoreCase))
                    throw new InvalidDataException("Prepared match file changed: " + Path.GetFileName(file.Key) + ".");
            }
        }
    }
}
