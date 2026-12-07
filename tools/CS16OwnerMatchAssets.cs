using System;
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
    }
}
