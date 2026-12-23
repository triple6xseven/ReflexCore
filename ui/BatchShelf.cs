using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using Microsoft.Win32.SafeHandles;
using static ReflexCore.Studio.MediaWorkerTransport;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    // One opt-in Batch run. Native code issues and checks capabilities. Studio
    // stores only opaque values and never reconstructs a path from a token.
    sealed class BatchShelf
    {
        const string Name = "batch-shelf-v1.json";
        const string Digest = @"\A[a-f0-9]{64}\z";
        const int Capacity = 132 * 1024; // 16 x 8192 hex digits, run ID and JSON.
        const uint OpenLink = 0x00200000, BackupSemantics = 0x02000000;
        static readonly UTF8Encoding Utf8 = new(false, true);
        static readonly object Gate = new();
        public readonly string Run;
        public readonly string[] References;

        BatchShelf(string run, string[] references) { Run = run; References = references; }

        public static BatchShelf Begin()
        {
            using var generator = RandomNumberGenerator.Create();
            var bytes = new byte[32];
            generator.GetBytes(bytes);
            return new BatchShelf(HexBytes(bytes), Array.Empty<string>());
        }

        public static bool Token(string value) => value != null && value.Length is >= 2 and <= 8192 &&
            value.Length % 2 == 0 && Regex.IsMatch(value, @"\A[a-f0-9]+\z");

        static JavaScriptSerializer Codec() => new() { MaxJsonLength = Capacity, RecursionLimit = 3 };
        string Encoded() => Codec().Serialize(new { run = Run, references = References });

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        static extern SafeFileHandle CreateFile(string path, uint access, uint share, IntPtr security,
            uint disposition, uint flags, IntPtr template);
        [DllImport("kernel32.dll")]
        static extern bool GetFileInformationByHandle(SafeFileHandle file, out HandleInfo info);
        [DllImport("kernel32.dll")]
        static extern bool SetFileInformationByHandle(SafeFileHandle file, int kind, [In] byte[] info, int size);

        [StructLayout(LayoutKind.Sequential)]
        struct HandleInfo
        {
            public FileAttributes Attributes;
            public uint CreatedLow, CreatedHigh, AccessLow, AccessHigh, WrittenLow, WrittenHigh;
            public uint Volume, SizeHigh, SizeLow, Links, IndexHigh, IndexLow;
        }

        static void Validate(SafeFileHandle file, bool directory)
        {
            const FileAttributes unsafeFlags = FileAttributes.ReparsePoint | FileAttributes.Offline |
                (FileAttributes)0x00440000; // Recall on open or data access.
            if (file.IsInvalid || !GetFileInformationByHandle(file, out var info) ||
                (info.Attributes & unsafeFlags) != 0 ||
                ((info.Attributes & FileAttributes.Directory) != 0) != directory || (!directory && info.Links != 1))
                throw new InvalidDataException();
        }

        // Pin ordinary ancestors for the two private settings files. The
        // inventory capability follows the Windows user across Studio updates.
        static BatchShelf Access(bool save, Func<string, BatchShelf> operation) =>
            Access(save, false, operation);

        static T Access<T>(bool save, bool inventory, Func<string, T> operation) where T : class
        {
            lock (Gate)
            {
                string home = Path.GetFullPath(Environment.GetEnvironmentVariable("LOCALAPPDATA") ??
                    Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData)).TrimEnd('\\');
                string folder = inventory ? Path.Combine(home, "ReflexCore") : Path.GetFullPath(WidgetSettings.Folder).TrimEnd('\\');
                if (!folder.StartsWith(home + "\\", StringComparison.OrdinalIgnoreCase) || folder.StartsWith(@"\\") ||
                    new DriveInfo(Path.GetPathRoot(folder)).DriveType != DriveType.Fixed) throw new InvalidDataException();
                var pins = new List<SafeFileHandle>();
                try
                {
                    string current = Path.GetPathRoot(folder);
                    foreach (string part in folder.Substring(current.Length).Split('\\'))
                    {
                        current = Path.Combine(current, part);
                        if (save && !Directory.Exists(current)) Directory.CreateDirectory(current);
                        var pin = CreateFile(current, 0x81, 3, IntPtr.Zero, 3, BackupSemantics | OpenLink, IntPtr.Zero);
                        int code = Marshal.GetLastWin32Error();
                        pins.Add(pin);
                        if (!save && pin.IsInvalid && code is 2 or 3) return null;
                        Validate(pin, true);
                    }
                    return operation(Path.Combine(folder, inventory ? "shelf-owner-v1.bin" : Name));
                }
                finally { foreach (var pin in pins) pin.Dispose(); }
            }
        }

        // A task caller must bring its own independent secret. The widget
        // never accepts a caller-supplied owner or resolves owners by name.
        public static string InventoryOwner() => ReadInventoryOwner(true);
        public static string ExistingOwner() => ReadInventoryOwner(false) ?? throw new InvalidDataException();

        static string ReadInventoryOwner(bool create) => Access<string>(create, true, path =>
        {
            byte[] domain = Utf8.GetBytes("reflexcore.studio.shelf.owner.v1");
            string ReadKey()
            {
                using var file = CreateFile(path, 0x80000000, 1, IntPtr.Zero, 3, OpenLink, IntPtr.Zero);
                if (file.IsInvalid && Marshal.GetLastWin32Error() == 2) return null;
                Validate(file, false);
                using var stream = new FileStream(file, FileAccess.Read);
                if (stream.Length is < 1 or > 4096) throw new InvalidDataException();
                using var reader = new BinaryReader(stream);
                byte[] blob = reader.ReadBytes((int)stream.Length);
                if (blob.Length != stream.Length) throw new InvalidDataException();
                var key = ProtectedData.Unprotect(blob, domain, DataProtectionScope.CurrentUser);
                if (key.Length != 32 || key.All(value => value == 0)) throw new InvalidDataException();
                return HexBytes(key);
            }
            string existing = ReadKey();
            if (existing != null || !create) return existing;
            using var generator = RandomNumberGenerator.Create();
            byte[] secret = new byte[32];
            generator.GetBytes(secret);
            byte[] encrypted = ProtectedData.Protect(secret, domain, DataProtectionScope.CurrentUser);
            string pending = path + "." + Guid.NewGuid().ToString("N") + ".tmp";
            using (var file = CreateFile(pending, 0x40010080, 0, IntPtr.Zero, 1, OpenLink, IntPtr.Zero))
            using (var stream = new FileStream(file, FileAccess.Write))
            {
                bool published = false;
                try
                {
                    Validate(file, false);
                    stream.Write(encrypted, 0, encrypted.Length);
                    stream.Flush(true);
                    Publish(file, path, false);
                    published = true;
                }
                finally { if (!published) Remove(file); }
            }
            string current = ReadKey();
            if (current != HexBytes(secret)) throw new IOException();
            return current;
        });

        static BatchShelf Read(string path, bool forget = false)
        {
            const uint read = 0x80000000, delete = 0x10000;
            using var handle = CreateFile(path, forget ? read | delete : read, 1, IntPtr.Zero, 3, OpenLink, IntPtr.Zero);
            if (handle.IsInvalid && Marshal.GetLastWin32Error() == 2) return null;
            Validate(handle, false);
            using var file = new FileStream(handle, FileAccess.Read);
            if (file.Length is < 1 or > Capacity) throw new InvalidDataException();
            var bytes = new byte[file.Length];
            using var reader = new BinaryReader(file);
            if (reader.Read(bytes, 0, bytes.Length) != bytes.Length) throw new InvalidDataException();
            string text = Utf8.GetString(bytes);
            if (Codec().DeserializeObject(text) is not Dictionary<string, object> data || data.Count != 2 ||
                !data.TryGetValue("run", out var owner) || owner is not string run || !Regex.IsMatch(run, Digest) || run.All(c => c == '0') ||
                !data.TryGetValue("references", out var items) || items is not object[] refs ||
                refs.Length is < 1 or > 16 || refs.Any(item => !Token(item as string)) || refs.Distinct().Count() != refs.Length)
                throw new InvalidDataException();
            var list = new BatchShelf(run, refs.Cast<string>().ToArray());
            if (list.Encoded() != text) throw new InvalidDataException();
            if (forget) Remove(handle);
            return list;
        }

        static void Remove(SafeFileHandle handle)
        {
            // FileDispositionInfo on the validated handle, never by a reopened path.
            if (!SetFileInformationByHandle(handle, 4, new byte[] { 1 }, 1)) throw new IOException();
        }

        static void Publish(SafeFileHandle handle, string path, bool replace)
        {
            // FILE_RENAME_INFO has a pointer-aligned root handle followed by
            // the byte count and UTF-16 destination. Keep the root handle null.
            byte[] name = Encoding.Unicode.GetBytes(@"\\?\" + path);
            int offset = 2 * IntPtr.Size;
            var info = new byte[offset + 4 + name.Length + 2];
            if (replace) info[0] = 1;
            BitConverter.GetBytes(name.Length).CopyTo(info, offset);
            name.CopyTo(info, offset + 4);
            if (!SetFileInformationByHandle(handle, 3, info, info.Length)) throw new IOException();
        }

        public static BatchShelf Load() => Access(false, path => Read(path));
        public bool Matches(BatchShelf other) => other?.Encoded() == Encoded();
        public static bool Forget() => Access(false, path =>
        {
            var removed = Read(path, true);
            if (Read(path) != null) throw new IOException();
            return removed;
        }) != null;

        // Publish each verified prefix so an interrupted run is still useful.
        // Never append to an unexpected run or replay an older list on failure.
        public BatchShelf Save(string token) => Access(true, path =>
        {
            if (!Token(token) || References.Contains(token) || References.Length >= 16) throw new InvalidDataException();
            var next = new BatchShelf(Run, References.Concat(new[] { token }).ToArray());
            var bytes = Utf8.GetBytes(next.Encoded());
            if (bytes.Length > Capacity) throw new InvalidDataException();
            string pending = path + "." + Guid.NewGuid().ToString("N") + ".tmp";
            // Hold exclusive write and rename rights across flush and publish.
            using (var handle = CreateFile(pending, 0x40010080, 0, IntPtr.Zero, 1, OpenLink, IntPtr.Zero))
            using (var stream = new FileStream(handle, FileAccess.Write))
            {
                bool published = false;
                try
                {
                    Validate(handle, false);
                    stream.Write(bytes, 0, bytes.Length);
                    stream.Flush(true);
                    var existing = Read(path);
                    if (References.Length > 0 && !Matches(existing)) throw new IOException();
                    Publish(handle, path, existing != null);
                    published = true;
                }
                finally { if (!published) Remove(handle); }
            }
            if (!next.Matches(Read(path))) throw new IOException();
            return next;
        });

        public async Task<string> Inspect(string root, int index, CancellationToken token)
        {
            var codec = Codec();
            byte[] line = Utf8.GetBytes(codec.Serialize(new { run = Run, reference = References[index] }) + "\n");
            string reply = await MediaReply(root, "shelf-inspect", line, Capacity, 10000, token);
            if (codec.DeserializeObject(reply) is not Dictionary<string, object> data || data.Count != 6 ||
                !data.TryGetValue("status", out var state) || state is not string status ||
                !data.TryGetValue("output", out var output) || output is not string path ||
                !data.TryGetValue("sha256", out var hash) || hash is not string digest ||
                !data.TryGetValue("output_bytes", out var size) || size is not int count ||
                !data.TryGetValue("observed_utc_ms", out var start) || !data.TryGetValue("expires_utc_ms", out var end))
                throw new InvalidDataException();
            if (status == "unavailable" && path == "" && digest == "" && count == 0 && start is 0 && end is 0)
                return null;
            long now = BrowserUtcNow().ToUnixTimeMilliseconds();
            if (status != "verified" || path.Length is < 7 or > 32767 || path[1] != ':' || path[2] != '\\' ||
                !path.EndsWith(".png", StringComparison.OrdinalIgnoreCase) || path.Any(Char.IsControl) ||
                !Regex.IsMatch(digest, Digest) || count is < 1 or > BatchOutputBudget ||
                start is not long observed || end is not long expiry ||
                observed > now || expiry <= now || expiry - observed != 86400000) throw new InvalidDataException();
            var until = DateTimeOffset.FromUnixTimeMilliseconds(expiry).ToLocalTime();
            return $"Verified · {path} · {count:N0} B · Access until {until:g}";
        }
    }
}
