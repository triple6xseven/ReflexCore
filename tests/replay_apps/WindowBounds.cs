using System;
using System.Globalization;
using System.Runtime.InteropServices;

// Both fixture executables use the per-monitor-aware manifest. Measure their
// own visible frame in physical pixels independently of Studio and UIA.
internal sealed class WindowBounds
{
    [StructLayout(LayoutKind.Sequential)]
    struct Rect
    {
        public int Left, Top, Right, Bottom;
        public int Width { get { return Right - Left; } }
        public int Height { get { return Bottom - Top; } }
    }

    [StructLayout(LayoutKind.Sequential)]
    struct MonitorInfo
    {
        public int Size;
        public Rect Monitor, Work;
        public int Flags;
    }

    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr window, out Rect bounds);
    [DllImport("user32.dll")] static extern IntPtr MonitorFromWindow(IntPtr window, int flags);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern bool GetMonitorInfo(IntPtr monitor, ref MonitorInfo info);
    [DllImport("user32.dll")]
    static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int w, int h, int flags);
    [DllImport("dwmapi.dll")]
    static extern int DwmGetWindowAttribute(IntPtr window, int attribute, out Rect bounds, int bytes);
    [DllImport("dwmapi.dll")] static extern int DwmFlush();

    readonly IntPtr handle;
    internal string Fields { get; private set; }

    internal WindowBounds(IntPtr window, double horizontal, double vertical)
    {
        handle = window;
        Rect outer, frame, work;
        Read(out outer, out frame, out work);
        // SetWindowPos addresses the outer window, including invisible resize margins.
        int x = work.Left + (int)Math.Round(Math.Max(0, work.Width - frame.Width) * horizontal);
        int y = work.Top + (int)Math.Round(Math.Max(0, work.Height - frame.Height) * vertical);
        const int noSizeOrZOrderOrActivation = 1 | 4 | 16;
        if (!SetWindowPos(handle, IntPtr.Zero, x + outer.Left - frame.Left, y + outer.Top - frame.Top,
            0, 0, noSizeOrZOrderOrActivation)) throw new InvalidOperationException("Initial placement failed.");
        DwmFlush();
        Refresh();
    }

    void Read(out Rect outer, out Rect frame, out Rect work)
    {
        var monitor = MonitorFromWindow(handle, 2 /* MONITOR_DEFAULTTONEAREST */);
        var info = new MonitorInfo { Size = Marshal.SizeOf(typeof(MonitorInfo)) };
        if (!GetWindowRect(handle, out outer) || !GetMonitorInfo(monitor, ref info))
            throw new InvalidOperationException("Window or monitor unavailable.");
        work = info.Work;
        if (DwmGetWindowAttribute(handle, 9 /* DWMWA_EXTENDED_FRAME_BOUNDS */, out frame,
            Marshal.SizeOf(typeof(Rect))) != 0 || frame.Width <= 0 || frame.Height <= 0) frame = outer;
    }

    // Sample after movement as well as during it. A compositor update can
    // arrive after the last window-position notification.
    internal bool Refresh()
    {
        Rect outer, frame, work;
        Read(out outer, out frame, out work);
        string fields = string.Format(CultureInfo.InvariantCulture,
            ",\"x\":{0},\"y\":{1},\"w\":{2},\"h\":{3},\"workX\":{4},\"workY\":{5},\"workW\":{6},\"workH\":{7}",
            frame.Left, frame.Top, frame.Width, frame.Height, work.Left, work.Top, work.Width, work.Height);
        if (fields == Fields) return false;
        Fields = fields;
        return true;
    }
}
