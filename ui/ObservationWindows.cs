using ReflexCore.Vision;
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;

namespace ReflexCore.Studio;

// A row describes a visible top-level window. It confers no input authority.
// Deliberately omit titles, paths and command lines from the picker and logs.
internal static class ObservationWindows
{
    internal readonly struct Size
    {
        internal readonly int Width, Height;
        internal readonly uint Dpi;
        internal Size(int width, int height, uint dpi) { Width = width; Height = height; Dpi = dpi; }

        public override string ToString() => $"{Width} × {Height}";
    }

    [StructLayout(LayoutKind.Sequential)] struct Rect { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr hwnd, int index);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr hwnd, System.Text.StringBuilder text, int length);
    delegate bool Visit(IntPtr hwnd, IntPtr data);
    [DllImport("user32.dll")] static extern bool EnumWindows(Visit visit, IntPtr data);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool IsIconic(IntPtr hwnd);
    [DllImport("user32.dll")] static extern IntPtr GetShellWindow();
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr hwnd, out Rect size);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr hwnd, int key, out int value, int bytes);

    internal static bool Minimized(IntPtr window, int pid) =>
        IsIconic(window) && GetWindowThreadProcessId(window, out uint owner) != 0 && owner == pid;

    internal static bool Measure(IntPtr window, int pid, out Size size)
    {
        size = default;
        if (!IsWindowVisible(window) || IsIconic(window) ||
            GetWindowThreadProcessId(window, out uint owner) == 0 || owner != pid ||
            DwmGetWindowAttribute(window, 14 /* DWMWA_CLOAKED */, out int hidden, 4) != 0 || hidden != 0)
            return false;
        // Match the native capture worker's physical client pixel coordinates.
        var previous = SetThreadDpiAwarenessContext(new IntPtr(-4));
        if (previous == IntPtr.Zero) return false;
        try
        {
            if (!GetClientRect(window, out var r)) return false;
            size = new Size(r.Right - r.Left, r.Bottom - r.Top, GetDpiForWindow(window));
            return size.Width > 0 && size.Height > 0 && size.Dpi > 0;
        }
        finally { SetThreadDpiAwarenessContext(previous); }
    }

    static bool IsAppWindow(IntPtr window)
    {
        if ((GetWindowLong(window, -20) & 0x80) != 0) return false; // WS_EX_TOOLWINDOW
        var name = new System.Text.StringBuilder(256);
        return GetClassName(window, name, name.Capacity) != 0 &&
            name.ToString() is not ("Progman" or "WorkerW" or "Shell_TrayWnd" or "Shell_SecondaryTrayWnd");
    }

    internal static string Describe(string processName, Size size, int pid, IntPtr window) =>
        $"{processName}  ·  {size}  ·  PID {pid}  ·  0x{window.ToInt64():X}";

    internal static List<VisionWindowSource> Choices()
    {
        var choices = new List<VisionWindowSource>();
        using var self = Process.GetCurrentProcess();
        var shell = GetShellWindow();
        EnumWindows((window, data) =>
        {
            if (window == shell || GetWindowThreadProcessId(window, out uint owner) == 0 ||
                owner > int.MaxValue || owner == self.Id || !IsAppWindow(window) || !Measure(window, (int)owner, out var size)) return true;
            try
            {
                using var process = Process.GetProcessById((int)owner);
                if (process.SessionId == self.SessionId)
                {
                    var item = VisionFrameSession.Bind(process.Id, window, Describe(process.ProcessName, size, process.Id, window));
                    if (item.CreationFileTime == process.StartTime.ToUniversalTime().ToFileTimeUtc()) choices.Add(item);
                }
            }
            catch (Exception ex) when (ex is ArgumentException || ex is InvalidOperationException || ex is Win32Exception)
            { /* Closed or inaccessible windows are not selectable. */ }
            return choices.Count < 128;
        }, IntPtr.Zero);
        return choices;
    }
}
