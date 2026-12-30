using Microsoft.Win32.SafeHandles;
using System;
using System.Collections.Generic;
using System.IO;
using System.Text;
using System.Runtime.InteropServices;

namespace ReflexCore.Studio;

// Use the same handle checks for private Shelf storage and Replay output.
// Pin ancestors during one operation. Read-only calls never create folders.
internal static class OrdinaryFile
{
    internal const uint OpenLink = 0x00200000, BackupSemantics = 0x02000000;
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    internal static extern SafeFileHandle CreateFile(string path, uint access, uint share, IntPtr security,
        uint disposition, uint flags, IntPtr template);
    [DllImport("kernel32.dll")]
    static extern bool GetFileInformationByHandle(SafeFileHandle file, out HandleInfo info);

    [StructLayout(LayoutKind.Sequential)]
    internal struct HandleInfo
    {
        public FileAttributes Attributes;
        public uint CreatedLow, CreatedHigh, AccessLow, AccessHigh, WrittenLow, WrittenHigh;
        public uint Volume, SizeHigh, SizeLow, Links, IndexHigh, IndexLow;
    }

    internal static HandleInfo Validate(SafeFileHandle file, bool directory)
    {
        const FileAttributes unsafeFlags = FileAttributes.ReparsePoint | FileAttributes.Offline |
            (FileAttributes)0x00440000; // Recall on open or data access.
        if (file.IsInvalid || !GetFileInformationByHandle(file, out var info) ||
            (info.Attributes & unsafeFlags) != 0 ||
            ((info.Attributes & FileAttributes.Directory) != 0) != directory || (!directory && info.Links != 1))
            throw new InvalidDataException();
        return info;
    }

    [DllImport("kernel32.dll")]
    static extern bool SetFileInformationByHandle(SafeFileHandle file, int kind, [In] byte[] info, int size);

    internal static void Remove(SafeFileHandle handle)
    {
        // FileDispositionInfo on the validated handle, never by a reopened path.
        if (!SetFileInformationByHandle(handle, 4, new byte[] { 1 }, 1)) throw new IOException();
    }

    internal static void Publish(SafeFileHandle handle, string path, bool replace)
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

    internal static T WithFolder<T>(string folder, bool save, Func<HandleInfo, T> operation) where T : class
    {
        if (folder.StartsWith(@"\\") || new DriveInfo(Path.GetPathRoot(folder)).DriveType != DriveType.Fixed)
            throw new InvalidDataException();
        HandleInfo parent = default;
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
                parent = Validate(pin, true);
            }
            return operation(parent);
        }
        finally { foreach (var pin in pins) pin.Dispose(); }
    }
}
