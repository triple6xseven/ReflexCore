using Microsoft.Win32.SafeHandles;
using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;

namespace ReflexCore.Studio;

// Mutating handle operations are shared by Shelf and Replay. Keep them out
// of the read-only helper compiled into the two pinned export fixtures.
internal static class FilePublication
{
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
}
