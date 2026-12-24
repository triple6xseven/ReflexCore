using ReflexCore.Vision;
using System;
using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Threading;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    OracleGlow captureLight;

    // One light per Studio. A late stop from the previous view can only
    // dispose its own instance, never the light for the next window.
    internal IDisposable CaptureLight(VisionWindowSource source)
    {
        captureLight?.Dispose();
        return captureLight = glowSwitch.On && !SystemParameters.HighContrast
            ? new OracleGlow(source, motionSwitch.On && SystemParameters.ClientAreaAnimation,
                advancedGlow.On, pointerGlow.On) : null;
    }

    // A style demonstration has no capture worker and grants no input.
    IDisposable DemonstrateCaptureLight()
    {
        using var host = Process.GetCurrentProcess();
        var sample = new VisionWindowSource(host.Id, new WindowInteropHelper(this).Handle,
            host.StartTime.ToUniversalTime().ToFileTimeUtc(), "Studio preview");
        return CaptureLight(sample);
    }
}

// The Windows capture indicator is independent. These optional Studio surfaces
// follow the bound window, never own focus and never participate in frame data.
internal sealed class OracleGlow : IDisposable
{
    const int Rim = 19, Spot = 60, Pointer = 8;
    static readonly TimeSpan Idle = TimeSpan.FromMilliseconds(40), Fast = TimeSpan.FromMilliseconds(18);
    const int NoActivate = 0x08000000, ToolWindow = 0x80, Transparent = 0x20;
    const int Position = 0x10 | 0x40 | 0x200; // NOACTIVATE | SHOWWINDOW | NOOWNERZORDER
    const int Previous = 3, Topmost = 8;
    static readonly IntPtr Above = new(-1); // HWND_TOPMOST, always paired with NOACTIVATE
    const uint LocationChange = 0x800B;
    delegate void WinEvent(IntPtr hook, uint kind, IntPtr hwnd, int obj, int child, uint thread, uint time);
    [DllImport("user32.dll")] static extern IntPtr SetWinEventHook(uint first, uint last, IntPtr module,
        WinEvent callback, uint process, uint thread, uint flags);
    [DllImport("user32.dll")] static extern bool UnhookWinEvent(IntPtr hook);
    [DllImport("user32.dll")] static extern IntPtr BeginDeferWindowPos(int count);
    [DllImport("user32.dll")] static extern IntPtr DeferWindowPos(IntPtr batch, IntPtr window,
        IntPtr after, int x, int y, int w, int h, int flags);
    [DllImport("user32.dll")] static extern bool EndDeferWindowPos(IntPtr batch);
    [StructLayout(LayoutKind.Sequential)] struct Bounds { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] struct Pixel { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)] struct MonitorInfo { public int Size; public Bounds Monitor, Work; public uint Flags; }
    [DllImport("user32.dll")] static extern IntPtr MonitorFromWindow(IntPtr window, int flags);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool GetMonitorInfo(IntPtr monitor, ref MonitorInfo info);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr window, int key, out Bounds bounds, int length);
    [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr window, int which);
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
    readonly bool animate, advanced, pointer;
    long tick;
    bool down;
    IntPtr lastAbove;
    double pulse;
    Rect lastScreen = Rect.Empty;
    readonly HwndSource[] windows = new HwndSource[Pointer + 1];
    Process owner;
    readonly WinEvent locationChanged;
    IntPtr locationHook;
    DispatcherOperation pendingMove;
    Bounds last;
    Pixel cursor;

    internal OracleGlow(VisionWindowSource source, bool animate, bool advanced, bool pointer)
    {
        this.source = source;
        this.advanced = advanced;
        this.pointer = pointer;
        this.animate = animate;
        clock.Tick += Refresh;
        Refresh(null, EventArgs.Empty);
        if (owner == null) return;
        // Subscribe to the bound process only. Out-of-context delivery runs
        // on Studio's dispatcher without loading code into the target.
        locationChanged = OnLocation;
        locationHook = SetWinEventHook(LocationChange, LocationChange, IntPtr.Zero,
            locationChanged, (uint)source.Pid, 0, 0);
        clock.Start();
    }

    void OnLocation(IntPtr hook, uint kind, IntPtr window, int obj, int child, uint thread, uint time)
    {
        if (hook != locationHook || window != source.Window || obj != 0 || child != 0 ||
            pendingMove != null || owner == null || clock.Dispatcher.HasShutdownStarted) return;
        // Coalesce rapid updates. Read the current bounds on dispatch so a
        // queued event can never replay a stale position after the drag ends.
        pendingMove = clock.Dispatcher.BeginInvoke(DispatcherPriority.Render, new Action(() =>
        {
            pendingMove = null;
            if (owner != null) Refresh(null, EventArgs.Empty);
        }));
    }

    internal static ImageSource Preview(bool enabled, bool advanced, bool pointer)
    {
        var scene = new DrawingGroup();
        using (var dc = scene.Open())
        {
            dc.DrawRectangle(Brushes.Transparent, null, new Rect(0,0,86,50));
            var face = new Rect(10,9,66,32);
            dc.DrawRoundedRectangle(new SolidColorBrush(Color.FromRgb(22,16,49)), null, face, 5, 5);
            if (enabled)
            {
                if (advanced) PaintEdges(dc, new Rect(0,0,86,50), 11);
                Paint(dc, face, .62);
                var sun = new LinearGradientBrush(Color.FromRgb(255,215,97), Color.FromRgb(205,117,255), 90);
                dc.DrawEllipse(sun, null, new Point(43,26), 10, 10);
                var shade = new SolidColorBrush(Color.FromRgb(22,16,49));
                for (int i = 0; i < 4; i++) dc.DrawRectangle(shade, null, new Rect(32,26+3*i,22,1+i*.25));
                if (pointer)
                {
                    dc.PushTransform(new MatrixTransform(.3,0,0,.3,62-Spot*.3,31-Spot*.3));
                    PaintCursor(dc, .7, false);
                    dc.Pop();
                }
                dc.DrawGeometry(Brushes.White, new Pen(shade, .85), Geometry.Parse("M61,29 L62,39 L65,36 L70,35 Z"));
            }
            else dc.DrawRoundedRectangle(null, new Pen(Brushes.LightSlateGray, 1), face, 5, 5);
        }
        scene.Freeze();
        return new DrawingImage(scene);
    }

    // No solid border. Classic adds no desktop surfaces at all.
    internal static void Paint(DrawingContext dc, Rect rect, double scale)
    {
        var ink = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(0, 1) };
        void Stop(byte r, byte g, byte b, double offset) =>
            ink.GradientStops.Add(new GradientStop(Color.FromRgb(r,g,b), offset));
        Stop(114, 100, 255, 0);
        Stop(168, 96, 255, .31);
        Stop(222, 132, 255, .56);
        Stop(251, 204, 175, .84);
        Stop(255, 219, 118, 1);
        ink.Freeze();
        void Line(double width, double opacity)
        {
            dc.PushOpacity(opacity);
            dc.DrawRoundedRectangle(null, new Pen(ink, width * scale), rect, 8 * scale, 8 * scale);
            dc.Pop();
        }
        // Build a smooth falloff in physical pixels. Adjacent strokes overlap,
        // so only add the missing opacity at each distance from the rim.
        double previous = 0;
        for (int d = Rim - 1; d >= 1; --d)
        {
            double opacity = .92 * Math.Exp(-d / 4.2) * (1 - Math.Pow((double)d / Rim, 3));
            Line(d * 2, (opacity - previous) / (1 - previous));
            previous = opacity;
        }
    }

    // A soft violet bloom around the real hardware pointer. Keep the
    // hotspot clear, with just a brief outward wash on a primary press.
    static readonly Brush corona = Halo(false), flash = Halo(true);

    static Brush Halo(bool pressed)
    {
        var glow = new RadialGradientBrush();
        void Add(double offset, byte alpha, byte r, byte g, byte b) =>
            glow.GradientStops.Add(new GradientStop(Color.FromArgb(alpha, r, g, b), offset));
        // The transparent tip is only a pixel wide. A broad, nearly flat
        // highlight fades into indigo without drawing a ring or a tail.
        Add(0, 0, 236, 178, 255);
        Add(.02, 5, 236, 178, 255);
        Add(.065, 48, 225, 146, 251);
        Add(.14, pressed ? (byte)101 : (byte)64, 236, 106, 230);
        Add(.24, pressed ? (byte)97 : (byte)63, 227, 81, 228);
        Add(.34, pressed ? (byte)90 : (byte)54, 199, 61, 245);
        Add(.55, pressed ? (byte)55 : (byte)29, 158, 57, 245);
        Add(.75, 10, 104, 60, 246);
        Add(.9, 2, 89, 57, 235);
        Add(1, 0, 74, 56, 223);
        glow.Freeze();
        return glow;
    }

    static void PaintCursor(DrawingContext dc, double pulse, bool down)
    {
        var center = new Point(Spot, Spot);
        if (pulse > 0)
        {
            double spread = 26 + 32 * (1 - pulse * pulse);
            dc.PushOpacity(pulse * (down ? .48 : .78));
            dc.DrawEllipse(flash, null, center, spread, spread);
            dc.Pop();
        }
        double size = down ? 28 : 39;
        dc.DrawEllipse(down ? flash : corona, null, center, size, size);
    }

    // Input is sampled only while the exposed source owns focus. No
    // hooks, synthetic pointer, cursor trail or stored pointer samples.
    bool UpdateCursor()
    {
        bool pressed = GetForegroundWindow() == source.Window &&
            GetAsyncKeyState(SystemParameters.SwapButtons ? 2 : 1) < 0;
        bool changed = pressed != down || pulse > 0;
        if (animate)
        {
            long now = Stopwatch.GetTimestamp();
            double elapsed = (now - tick) / (double)Stopwatch.Frequency;
            tick = now;
            pulse = pressed && !down ? 1 : Math.Max(0, pulse - elapsed / .27);
        }
        down = pressed;
        return changed;
    }

    // Paint in a single coordinate system. Each HWND clips just its edge.
    // Wide pools of light taper to zero before they reach the interior.
    static void PaintEdges(DrawingContext dc, Rect display, double depth)
    {
        void Pool(double x, double y, double rx, double ry, byte r, byte g, byte b, byte strength)
        {
            var brush = new RadialGradientBrush();
            void Add(double at, double alpha) => brush.GradientStops.Add(
                new GradientStop(Color.FromArgb((byte)(strength * alpha), r, g, b), at));
            Add(0, 1);
            Add(.17, .78);
            Add(.41, .40);
            Add(.70, .12);
            Add(1, 0);
            brush.Freeze();
            dc.DrawEllipse(brush, null, new Point(display.X + x * display.Width, display.Y + y * display.Height),
                rx * display.Width, ry * display.Height);
        }
        double side = depth / display.Width, edge = depth / display.Height;
        dc.PushClip(new RectangleGeometry(display));
        Pool(.10, 0, .36, edge, 94, 62, 255, 180);
        Pool(.56, 0, .39, edge * .82, 166, 40, 255, 144);
        Pool(.96, 0, .34, edge, 242, 38, 222, 169);
        Pool(0, .28, side, .61, 111, 51, 255, 176);
        Pool(0, .94, side, .54, 234, 40, 231, 173);
        Pool(1, .30, side, .55, 185, 49, 255, 175);
        Pool(1, .88, side, .55, 229, 39, 239, 177);
        Pool(.13, 1, .28, edge, 225, 40, 242, 174);
        Pool(.51, 1, .27, edge, 255, 204, 68, 182);
        Pool(.90, 1, .28, edge * .92, 226, 47, 237, 176);
        // Separate magenta and gold. Mixing their tails directly looks red.
        Pool(.32, 1, .18, edge * .87, 108, 49, 255, 119);
        Pool(.71, 1, .18, edge * .87, 115, 53, 255, 119);
        dc.Pop();
    }

    // A broad wisp drifts along each strip. WPF advances the transform,
    // independent of source frames, without rebuilding the brushes on a timer.
    static void PaintMist(DrawingContext dc, int edge, int w, int h)
    {
        bool horizontal = edge < 2;
        double length = horizontal ? w : h, depth = horizontal ? h : w;
        var shift = new TranslateTransform();
        double travel = length * .115 * (edge % 2 == 0 ? 1 : -1);
        var drift = new DoubleAnimation(-travel, travel, TimeSpan.FromSeconds(5.8 + edge * .71))
        {
            AutoReverse = true, RepeatBehavior = RepeatBehavior.Forever,
            EasingFunction = new SineEase { EasingMode = EasingMode.EaseInOut }
        };
        Timeline.SetDesiredFrameRate(drift, 18);
        shift.BeginAnimation(horizontal ? TranslateTransform.XProperty : TranslateTransform.YProperty, drift);
        dc.PushTransform(shift);
        void Wisp(double at, double width, double reach, Color color)
        {
            var wash = new RadialGradientBrush(color, Color.FromArgb(0, color.R, color.G, color.B));
            wash.GradientStops.Insert(1, new GradientStop(Color.FromArgb((byte)(color.A / 3),
                color.R, color.G, color.B), .57));
            wash.Freeze();
            double across = edge % 2 == 0 ? 0 : depth;
            if (horizontal) dc.DrawEllipse(wash, null, new Point(at * length, across), width * length, depth * reach);
            else dc.DrawEllipse(wash, null, new Point(across, at * length), depth * reach, width * length);
        }
        Wisp(.28, .23, .91, Color.FromArgb(80, 119, 68, 255));
        Wisp(.69, .18, .74, Color.FromArgb(68, 143, 65, 255));
        dc.Pop();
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

    // The light follows the observed monitor even if the live panel has focus.
    Rect Display(IntPtr target)
    {
        if (!advanced) return Rect.Empty;
        var info = new MonitorInfo { Size = Marshal.SizeOf(typeof(MonitorInfo)) };
        var monitor = MonitorFromWindow(target, 0);
        if (monitor == IntPtr.Zero || !GetMonitorInfo(monitor, ref info)) return Rect.Empty;
        var r = info.Monitor;
        int w = r.Right - r.Left, h = r.Bottom - r.Top;
        return w >= 320 && h >= 240 && w <= 16384 && h <= 16384 ?
            new Rect(r.Left, r.Top, w, h) : Rect.Empty;
    }

    void PositionWindows()
    {
        IntPtr target = source.Window;
        if (DwmGetWindowAttribute(target, 9 /* extended frame bounds */, out var b, 16) != 0 &&
            !GetWindowRect(target, out b))
        { Hide(); return; }
        int width = b.Right - b.Left, height = b.Bottom - b.Top;
        if (width < 64 || height < 64 || width > 16384 || height > 16384) { Hide(); return; }
        Rect screen = Display(target);
        bool showEdges = !screen.IsEmpty;
        if (!showEdges && !lastScreen.IsEmpty)
            for (int i = 4; i < Pointer; ++i) Remove(i);
        Pixel point = default;
        bool active = pointer && GetCursorPos(out point) &&
            point.X >= b.Left && point.X < b.Right && point.Y >= b.Top && point.Y < b.Bottom &&
            GetAncestor(WindowFromPoint(point), 2) == target;
        if (!active && windows[Pointer] != null) Remove(Pointer);

        // A newly pinned Live strategy window can sit above an existing
        // topmost group. Lift our click-through strips once per change.
        // Never change the Z order or activation of the target itself.
        int front = active ? Pointer : showEdges ? Pointer - 1 : 3;
        var above = windows[front] == null ? IntPtr.Zero : GetWindow(windows[front].Handle, Previous);
        bool raise = windows[front] == null || above != IntPtr.Zero && above != lastAbove;

        bool repaint = active && UpdateCursor();
        bool moving = active && (point.X != cursor.X || point.Y != cursor.Y);
        var interval = moving || repaint && animate ? Fast : Idle;
        if (clock.Interval != interval) clock.Interval = interval;
        bool resized = width != last.Right - last.Left || height != last.Bottom - last.Top;
        bool moved = resized || b.Left != last.Left || b.Top != last.Top;
        int depth = showEdges ? (int)Math.Max(36, Math.Min(96, Math.Min(screen.Width, screen.Height) * .082)) : 0;
        // A translation reuses all four strips. Commit their locations as
        // a single group so opposite edges cannot drift apart mid-drag.
        var batch = moved && !resized && !raise ? BeginDeferWindowPos(4) : IntPtr.Zero;
        bool defer = batch != IntPtr.Zero;
        void Place(int id, int x, int y, int w, int h)
        {
            bool spot = id == Pointer, edge = id >= 4 && !spot;
            bool place = raise || (spot ? moving : edge ? screen != lastScreen : moved);
            bool create = windows[id] == null;
            bool draw = create || (spot ? repaint : edge ? screen != lastScreen : resized);
            if (!place && !draw) return;
            var surface = windows[id] ??= new HwndSource(new HwndSourceParameters("ReflexCore capture")
            {
                WindowStyle = unchecked((int)0x80000000),
                ExtendedWindowStyle = NoActivate | ToolWindow | Transparent | Topmost,
                UsesPerPixelOpacity = true, PositionX = x, PositionY = y, Width = w, Height = h
            });
            if (defer && id < 4)
            {
                if (batch != IntPtr.Zero)
                    batch = DeferWindowPos(batch, surface.Handle, IntPtr.Zero, x, y, 0, 0,
                        Position | 1 | 4); // NOSIZE | NOZORDER
                return;
            }
            if (place && !SetWindowPos(surface.Handle, Above, x, y, w, h, Position | (raise ? 0 : 4)))
                throw new Win32Exception();
            if (!draw) return;
            var visual = surface.RootVisual as DrawingVisual ?? new DrawingVisual();
            using (var dc = visual.RenderOpen())
            {
                dc.PushTransform(new MatrixTransform(surface.CompositionTarget.TransformFromDevice));
                if (spot) PaintCursor(dc, pulse, down);
                else if (edge)
                {
                    PaintEdges(dc, new Rect(screen.X - x, screen.Y - y, screen.Width, screen.Height), depth);
                    if (animate) PaintMist(dc, id - 4, w, h);
                }
                else Paint(dc, new Rect(b.Left - x, b.Top - y, width, height), 1);
                dc.Pop();
            }
            if (create) surface.RootVisual = visual;
        }
        void Frame()
        {
            Place(0, b.Left - Rim, b.Top - Rim, width + 2 * Rim, 2 * Rim);
            Place(1, b.Left - Rim, b.Bottom - Rim, width + 2 * Rim, 2 * Rim);
            Place(2, b.Left - Rim, b.Top + Rim, 2 * Rim, height - 2 * Rim);
            Place(3, b.Right - Rim, b.Top + Rim, 2 * Rim, height - 2 * Rim);
        }
        Frame();
        if (defer && (batch == IntPtr.Zero || !EndDeferWindowPos(batch)))
        {
            defer = false;
            Frame();
        }
        if (showEdges)
        {
            int x = (int)screen.X, y = (int)screen.Y, w = (int)screen.Width, h = (int)screen.Height;
            Place(4, x, y, w, depth);
            Place(5, x, y + h - depth, w, depth);
            Place(6, x, y + depth, depth, h - 2 * depth);
            Place(7, x + w - depth, y + depth, depth, h - 2 * depth);
        }
        if (active) Place(Pointer, point.X - Spot, point.Y - Spot, Spot * 2, Spot * 2);
        lastAbove = raise ? GetWindow(windows[front].Handle, Previous) : above;
        last = b;
        lastScreen = screen;
        cursor = point;
    }

    void Remove(int index)
    {
        windows[index]?.Dispose();
        windows[index] = null;
        if (index != Pointer) return;
        pulse = tick = 0;
        cursor = default;
        down = false;
    }

    void Hide()
    {
        for (int i = 0; i < windows.Length; ++i) Remove(i);
        last = default;
        lastAbove = IntPtr.Zero;
        lastScreen = Rect.Empty;
        if (clock.Interval != Idle) clock.Interval = Idle;
    }

    public void Dispose()
    {
        if (locationHook != IntPtr.Zero)
        {
            UnhookWinEvent(locationHook);
            locationHook = IntPtr.Zero;
        }
        pendingMove?.Abort();
        pendingMove = null;
        clock.Stop();
        clock.Tick -= Refresh;
        Hide();
        owner?.Dispose();
        owner = null;
    }
}
