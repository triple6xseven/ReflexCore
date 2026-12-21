using ReflexCore.Vision;
using System;
using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Threading;

namespace ReflexCore.Studio;

// The Windows capture indicator is independent. These optional Studio surfaces
// follow the bound window, never own focus and never participate in frame data.
internal sealed class OracleGlow : IDisposable
{
    const int Rim = 15, Spot = 36;
    const int NoActivate = 0x08000000, ToolWindow = 0x80, Transparent = 0x20;
    const int Position = 0x10 | 0x40 | 0x200; // NOACTIVATE | SHOWWINDOW | NOOWNERZORDER
    const int Previous = 3, Topmost = 8;
    [StructLayout(LayoutKind.Sequential)] struct Bounds { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] struct Pixel { public int X, Y; }
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr window, int key, out Bounds bounds, int length);
    [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr window, int which);
    [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr window, int key);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool GetCursorPos(out Pixel point);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Pixel point);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr window, int flags);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int w, int h, int flags);

    readonly VisionWindowSource source;
    readonly DispatcherTimer clock = new(DispatcherPriority.Background) { Interval = TimeSpan.FromMilliseconds(40) };
    readonly HwndSource[] windows = new HwndSource[5];
    Process owner;
    Bounds last;
    Pixel cursor;

    internal OracleGlow(VisionWindowSource source)
    {
        this.source = source;
        clock.Tick += Refresh;
        Refresh(null, EventArgs.Empty);
        if (owner != null) clock.Start();
    }

    internal static ImageSource Preview(bool enabled)
    {
        var scene = new DrawingGroup();
        using (var dc = scene.Open())
        {
            dc.DrawRectangle(Brushes.Transparent, null, new Rect(0,0,86,50));
            var face = new Rect(10,9,66,32);
            dc.DrawRoundedRectangle(new SolidColorBrush(Color.FromRgb(22,16,49)), null, face, 5, 5);
            if (enabled)
            {
                Paint(dc, face, .62);
                var sun = new LinearGradientBrush(Color.FromRgb(255,215,97), Color.FromRgb(255,38,148), 90);
                dc.DrawEllipse(sun, null, new Point(43,26), 10, 10);
                var shade = new SolidColorBrush(Color.FromRgb(22,16,49));
                for (int i = 0; i < 4; i++) dc.DrawRectangle(shade, null, new Rect(32,26+3*i,22,1+i*.25));
            }
            else dc.DrawRoundedRectangle(null, new Pen(Brushes.Tomato, 1.5), face, 5, 5);
        }
        scene.Freeze();
        return new DrawingImage(scene);
    }

    // One continuous sunset across all four corners, with a bright horizon.
    internal static void Paint(DrawingContext dc, Rect rect, double scale)
    {
        var ink = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(0, 1) };
        void Stop(byte r, byte g, byte b, double offset) =>
            ink.GradientStops.Add(new GradientStop(Color.FromRgb(r,g,b), offset));
        Stop(114, 100, 255, 0);
        Stop(217, 58, 255, .26);
        Stop(255, 53, 146, .56);
        Stop(255, 116, 65, .82);
        Stop(255, 219, 118, 1);
        ink.Freeze();
        void Line(double width, double opacity)
        {
            dc.PushOpacity(opacity);
            dc.DrawRoundedRectangle(null, new Pen(ink, width * scale), rect, 8 * scale, 8 * scale);
            dc.Pop();
        }
        Line(28, .04);
        Line(21, .075);
        Line(15, .12);
        Line(10, .23);
        Line(6, .35);
        Line(2.5, 1);
    }

    static void PaintCursor(DrawingContext dc)
    {
        var glow = new RadialGradientBrush();
        glow.GradientStops.Add(new GradientStop(Color.FromArgb(25,255,248,203), 0));
        glow.GradientStops.Add(new GradientStop(Color.FromArgb(118,255,167,61), .24));
        glow.GradientStops.Add(new GradientStop(Color.FromArgb(78,255,35,135), .48));
        glow.GradientStops.Add(new GradientStop(Color.FromArgb(0,117,43,235), 1));
        dc.DrawEllipse(glow, null, new Point(Spot, Spot), Spot, Spot);
    }

    void Refresh(object sender, EventArgs e)
    {
        try
        {
            owner ??= Process.GetProcessById(source.Pid);
            if (owner.HasExited || owner.StartTime.ToUniversalTime().ToFileTimeUtc() != source.CreationFileTime ||
                SystemParameters.HighContrast || !ObservationWindows.Measure(source.Window, source.Pid, out _))
            { Dispose(); return; }
            var previous = SetThreadDpiAwarenessContext(new IntPtr(-4));
            if (previous == IntPtr.Zero) { Dispose(); return; }
            try { PositionWindows(); }
            finally { SetThreadDpiAwarenessContext(previous); }
        }
        catch (Exception ex) when (ex is Win32Exception or InvalidOperationException or ArgumentException or
            ExternalException or NotSupportedException or EntryPointNotFoundException)
        { Dispose(); }
    }

    void PositionWindows()
    {
        IntPtr target = source.Window;
        if (DwmGetWindowAttribute(target, 9 /* extended frame bounds */, out var b, 16) != 0 ||
            (GetWindowLong(target, -20) & Topmost) != 0)
        { Dispose(); return; }
        int width = b.Right - b.Left, height = b.Bottom - b.Top;
        if (width < 64 || height < 64 || width > 16384 || height > 16384) { Dispose(); return; }

        Pixel point = default;
        bool active = GetForegroundWindow() == target && GetCursorPos(out point) &&
            point.X >= b.Left && point.X < b.Right && point.Y >= b.Top && point.Y < b.Bottom &&
            GetAncestor(WindowFromPoint(point), 2) == target;
        if (!active) Remove(4);

        // Stay directly above the source and below any covering window.
        var after = GetWindow(target, Previous);
        bool ordered = true;
        for (int i = 0; i < (active ? 5 : 4); ++i)
        {
            if (windows[i] == null || windows[i].Handle != after) { ordered = false; break; }
            after = GetWindow(after, Previous);
        }
        if (!ordered)
        {
            after = GetWindow(target, Previous);
            for (int i = 0; i < windows.Length && after != IntPtr.Zero &&
                Array.Exists(windows, w => w != null && w.Handle == after); ++i)
                after = GetWindow(after, Previous);
            if (after != IntPtr.Zero && (GetWindowLong(after, -20) & Topmost) != 0) after = IntPtr.Zero;
        }

        bool resized = width != last.Right - last.Left || height != last.Bottom - last.Top;
        bool moved = resized || b.Left != last.Left || b.Top != last.Top;
        void Place(int id, int x, int y, int w, int h)
        {
            bool spot = id == 4;
            if (ordered && !(spot ? point.X != cursor.X || point.Y != cursor.Y : moved)) return;
            bool create = windows[id] == null;
            var surface = windows[id] ??= new HwndSource(new HwndSourceParameters("ReflexCore capture")
            {
                WindowStyle = unchecked((int)0x80000000), ExtendedWindowStyle = NoActivate | ToolWindow | Transparent,
                UsesPerPixelOpacity = true, PositionX = x, PositionY = y, Width = w, Height = h
            });
            if (!SetWindowPos(surface.Handle, after, x, y, w, h, Position | (ordered ? 4 : 0)))
                throw new Win32Exception();
            if (create || !spot && resized)
            {
                var visual = new DrawingVisual();
                using (var dc = visual.RenderOpen())
                {
                    dc.PushTransform(new MatrixTransform(surface.CompositionTarget.TransformFromDevice));
                    if (spot) PaintCursor(dc);
                    else Paint(dc, new Rect(b.Left - x, b.Top - y, width, height), 1);
                    dc.Pop();
                }
                surface.RootVisual = visual;
            }
        }
        Place(0, b.Left - Rim, b.Top - Rim, width + 2 * Rim, 2 * Rim);
        Place(1, b.Left - Rim, b.Bottom - Rim, width + 2 * Rim, 2 * Rim);
        Place(2, b.Left - Rim, b.Top + Rim, 2 * Rim, height - 2 * Rim);
        Place(3, b.Right - Rim, b.Top + Rim, 2 * Rim, height - 2 * Rim);
        if (active) Place(4, point.X - Spot, point.Y - Spot, Spot * 2, Spot * 2);
        last = b;
        cursor = point;
    }

    void Remove(int index)
    {
        windows[index]?.Dispose();
        windows[index] = null;
    }

    public void Dispose()
    {
        clock.Stop();
        clock.Tick -= Refresh;
        for (int i = 0; i < windows.Length; ++i) Remove(i);
        owner?.Dispose();
        owner = null;
    }
}
