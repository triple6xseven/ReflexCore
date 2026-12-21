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

public sealed partial class StudioWindow
{
    internal IDisposable CaptureLight(VisionWindowSource source) =>
        glowSwitch.On && !SystemParameters.HighContrast
            ? new OracleGlow(source, motionSwitch.On && SystemParameters.ClientAreaAnimation)
            : null;
}

// The Windows capture indicator is independent. These optional Studio surfaces
// follow the bound window, never own focus and never participate in frame data.
internal sealed class OracleGlow : IDisposable
{
    const int Rim = 19, Spot = 60;
    static readonly TimeSpan Idle = TimeSpan.FromMilliseconds(40), Fast = TimeSpan.FromMilliseconds(18);
    const int NoActivate = 0x08000000, ToolWindow = 0x80, Transparent = 0x20;
    const int Position = 0x10 | 0x40 | 0x200; // NOACTIVATE | SHOWWINDOW | NOOWNERZORDER
    const int Previous = 3, Topmost = 8;
    [StructLayout(LayoutKind.Sequential)] struct Bounds { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] struct Pixel { public int X, Y; }
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr window, int key, out Bounds bounds, int length);
    [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr window, int which);
    [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr window, int key);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern short GetAsyncKeyState(int key);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr window, out Bounds bounds);
    [DllImport("user32.dll")] static extern bool GetCursorPos(out Pixel point);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Pixel point);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr window, int flags);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int w, int h, int flags);

    readonly VisionWindowSource source;
    readonly DispatcherTimer clock = new(DispatcherPriority.Background) { Interval = Idle };
    readonly bool animate;
    long tick;
    bool pinned, down;
    double pulse;
    Vector wake;
    readonly HwndSource[] windows = new HwndSource[5];
    Process owner;
    Bounds last;
    Pixel cursor;

    internal OracleGlow(VisionWindowSource source, bool animate)
    {
        this.source = source;
        this.animate = animate;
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
                dc.PushTransform(new MatrixTransform(.23,0,0,.23,62-Spot*.23,31-Spot*.23));
                PaintCursor(dc, new Vector(-19,9), .78, false);
                dc.Pop();
                dc.DrawGeometry(Brushes.White, new Pen(shade, .85), Geometry.Parse("M61,29 L62,39 L65,36 L70,35 Z"));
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
        Line(36, .035);
        Line(28, .06);
        Line(21, .075);
        Line(15, .12);
        Line(10, .23);
        Line(6, .35);
        Line(2.5, 1);
    }

    // The center stays translucent so the real system pointer and small
    // controls remain visible. Reuse the same frozen brushes on every move.
    static readonly Brush corona = Corona();
    static readonly Pen ripple = Ring();
    static Brush Corona()
    {
        var glow = new RadialGradientBrush();
        void Add(double offset, byte a, byte r, byte g, byte b) =>
            glow.GradientStops.Add(new GradientStop(Color.FromArgb(a, r, g, b), offset));
        Add(0,   22, 255, 247, 185);
        Add(.16, 105, 255, 214, 102);
        Add(.32, 132, 255, 117, 79);
        Add(.52, 94, 255, 37, 143);
        Add(.75, 38, 182, 59, 255);
        Add(1,    0, 105, 49, 255);
        glow.Freeze();
        return glow;
    }

    static Pen Ring()
    {
        var pen = new Pen(new LinearGradientBrush(Color.FromRgb(255, 247, 171),
            Color.FromRgb(255, 42, 174), 90), 2);
        pen.Freeze();
        return pen;
    }

    static void PaintCursor(DrawingContext dc, Vector wake, double pulse, bool down)
    {
        var center = new Point(Spot, Spot);
        if (wake.LengthSquared > 1)
        {
            dc.PushOpacity(.48);
            dc.DrawEllipse(corona, null, center + wake, 32, 32);
            dc.Pop();
        }
        double size = down ? 36 : 45;
        dc.DrawEllipse(corona, null, center, size, size);
        if (pulse > 0)
        {
            double radius = 12 + 40 * (1 - pulse * pulse);
            dc.PushOpacity(pulse);
            dc.DrawEllipse(null, ripple, center, radius, radius);
            dc.Pop();
        }
        if (down) dc.DrawEllipse(null, ripple, center, 11, 11);
    }

    // Only the exposed area of the bound window can show pointer feedback.
    // No hooks, input forwarding or pointer history outside this short fade.
    bool UpdateCursor(Pixel point, bool fresh)
    {
        bool moved = !fresh && (cursor.X != point.X || cursor.Y != point.Y);
        bool pressed = GetForegroundWindow() == source.Window &&
            GetAsyncKeyState(SystemParameters.SwapButtons ? 2 : 1) < 0;
        bool changed = pressed != down || moved || pulse > 0 || wake.LengthSquared > 1;
        if (animate)
        {
            long now = Stopwatch.GetTimestamp();
            double elapsed = (now - tick) / (double)Stopwatch.Frequency;
            tick = now;
            if (moved && elapsed < .14)
            {
                var delta = new Vector(cursor.X - point.X, cursor.Y - point.Y);
                // Discontinuous jumps between cards should not draw a line.
                wake = delta.LengthSquared <= 14400 ? delta * Math.Min(.85, 24 / delta.Length) : default;
            }
            else wake = wake.LengthSquared <= 1 ? default : wake * Math.Exp(-elapsed * 22);
            pulse = pressed && !down ? 1 : Math.Max(0, pulse - elapsed / .32);
        }
        down = pressed;
        return changed;
    }

    void Refresh(object sender, EventArgs e)
    {
        try
        {
            owner ??= Process.GetProcessById(source.Pid);
            if (owner.HasExited || owner.StartTime.ToUniversalTime().ToFileTimeUtc() != source.CreationFileTime)
            { Dispose(); return; }
            if (SystemParameters.HighContrast || !ObservationWindows.Measure(source.Window, source.Pid, out _))
            { Hide(); return; }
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
        if (DwmGetWindowAttribute(target, 9 /* extended frame bounds */, out var b, 16) != 0 &&
            !GetWindowRect(target, out b))
        { Hide(); return; }
        bool top = (GetWindowLong(target, -20) & Topmost) != 0;
        if (pinned != top)
        {
            Hide();
            pinned = top;
        }
        int width = b.Right - b.Left, height = b.Bottom - b.Top;
        if (width < 64 || height < 64 || width > 16384 || height > 16384) { Hide(); return; }

        Pixel point = default;
        bool active = GetCursorPos(out point) &&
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
            // Match the source's z-order band. Never promote the source or
            // place feedback above an unrelated window covering it.
            if (after == IntPtr.Zero || ((GetWindowLong(after, -20) & Topmost) != 0) != pinned)
                after = pinned ? new IntPtr(-1) : IntPtr.Zero;
        }

        bool repaint = active && UpdateCursor(point, windows[4] == null);
        var interval = active && repaint && animate ? Fast : Idle;
        if (clock.Interval != interval) clock.Interval = interval;
        bool resized = width != last.Right - last.Left || height != last.Bottom - last.Top;
        bool moved = resized || b.Left != last.Left || b.Top != last.Top;
        void Place(int id, int x, int y, int w, int h)
        {
            bool spot = id == 4;
            bool place = !ordered || (spot ? point.X != cursor.X || point.Y != cursor.Y : moved);
            bool create = windows[id] == null;
            bool draw = create || (spot ? repaint : resized);
            if (!place && !draw) return;
            var surface = windows[id] ??= new HwndSource(new HwndSourceParameters("ReflexCore capture")
            {
                WindowStyle = unchecked((int)0x80000000),
                ExtendedWindowStyle = NoActivate | ToolWindow | Transparent | (pinned ? Topmost : 0),
                UsesPerPixelOpacity = true, PositionX = x, PositionY = y, Width = w, Height = h
            });
            if (place && !SetWindowPos(surface.Handle, after, x, y, w, h, Position | (ordered ? 4 : 0)))
                throw new Win32Exception();
            if (!draw) return;
            var visual = surface.RootVisual as DrawingVisual ?? new DrawingVisual();
            using (var dc = visual.RenderOpen())
            {
                dc.PushTransform(new MatrixTransform(surface.CompositionTarget.TransformFromDevice));
                if (spot) PaintCursor(dc, wake, pulse, down);
                else Paint(dc, new Rect(b.Left - x, b.Top - y, width, height), 1);
                dc.Pop();
            }
            if (create) surface.RootVisual = visual;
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
        if (index != 4) return;
        wake = default;
        pulse = tick = 0;
        cursor = default;
        down = false;
    }

    void Hide()
    {
        for (int i = 0; i < windows.Length; ++i) Remove(i);
        last = default;
        if (clock.Interval != Idle) clock.Interval = Idle;
    }

    public void Dispose()
    {
        clock.Stop();
        clock.Tick -= Refresh;
        Hide();
        owner?.Dispose();
        owner = null;
    }
}
