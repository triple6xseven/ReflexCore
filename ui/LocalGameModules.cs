using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;

namespace ReflexCore.Studio
{

public static class LocalGameModules
{
    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool K32EnumProcessModulesEx(IntPtr process, [Out] IntPtr[] modules,
        int bufferBytes, out int requiredBytes, uint filter);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true, SetLastError = true)]
    static extern uint K32GetModuleFileNameExW(IntPtr process, IntPtr module, StringBuilder path, int capacity);

    public static IReadOnlyList<string> Read(Process process)
    {
        // The game is 32-bit. Include WOW64 modules when Studio runs in a 64-bit CLR.
        const uint ListModulesAll = 3;
        var modules = new IntPtr[256];
        for (int attempt = 0; attempt < 2; attempt++)
        {
            int bytes;
            if (!K32EnumProcessModulesEx(process.Handle, modules, modules.Length * IntPtr.Size,
                out bytes, ListModulesAll)) throw new Win32Exception();
            if (bytes <= 0 || bytes % IntPtr.Size != 0 || bytes / IntPtr.Size > 2048)
                throw new IOException("Could not verify the selected game modules.");
            int count = bytes / IntPtr.Size;
            if (count > modules.Length) { modules = new IntPtr[count]; continue; }
            var result = new List<string>(count);
            var path = new StringBuilder(1024);
            for (int index = 0; index < count; index++)
            {
                path.Clear();
                uint length = K32GetModuleFileNameExW(process.Handle, modules[index], path, path.Capacity);
                if (length == 0) throw new Win32Exception();
                if (length >= path.Capacity) throw new IOException("A game module path is too long to verify.");
                result.Add(Path.GetFullPath(path.ToString()));
            }
            return result;
        }
        throw new IOException("The game is still loading modules. Try connecting again.");
    }
}
}
