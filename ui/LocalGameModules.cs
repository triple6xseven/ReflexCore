using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;

namespace ReflexCore.Studio
{

// Start.exe can pause in an ordinary dialog *before* a process appears
// inside the private box. The worker starts hidden to keep HLDS headless.
// Reveal only this launcher's dialog. The user chooses how to proceed.
public static class LocalGameBrokerDialog
{
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern IntPtr FindWindowEx(IntPtr parent, IntPtr previous, string name, string title);
    [DllImport("user32.dll")]
    static extern uint GetWindowThreadProcessId(IntPtr window, out int process);
    [DllImport("user32.dll")]
    static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")]
    static extern bool ShowWindowAsync(IntPtr window, int command);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern bool PostMessage(IntPtr window, uint message, IntPtr wparam, IntPtr lparam);

    public static bool Handle(Process broker, bool cancel)
    {
        if (broker == null || broker.HasExited ||
            !String.Equals(broker.ProcessName, "Start", StringComparison.OrdinalIgnoreCase)) return false;
        var window = IntPtr.Zero;
        for (int i = 0; i < 128; i++)
        {
            window = FindWindowEx(IntPtr.Zero, window, "#32770", null);
            if (window == IntPtr.Zero) break;
            int owner;
            if (GetWindowThreadProcessId(window, out owner) == 0 || owner != broker.Id) continue;
            if (broker.HasExited) return false;
            if (cancel) return PostMessage(window, 0x0010, IntPtr.Zero, IntPtr.Zero); // WM_CLOSE
            return IsWindowVisible(window) || ShowWindowAsync(window, 4); // SW_SHOWNOACTIVATE
        }
        return false;
    }
}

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
