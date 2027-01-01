using ReflexCore.Vision;
using System;
using System.ComponentModel;
using System.Diagnostics;
using System.Drawing;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Threading;

namespace ReflexCore.Studio;

// Only the two fractions travel between apps. The live binding and the
// invisible resize margins belong to one observation of the chosen window.
internal sealed class ReplayAppPosition
{
    readonly VisionWindowSource source, content;
    readonly uint thread;
    readonly ushort windowClass;
    readonly ObservationWindows.Size client;
    readonly IntPtr monitor;
    readonly Rectangle screen, work, outer, frame;
    readonly ReplayAppPosition neighbor;
    internal VisionWindowSource Neighbor => neighbor?.source;

    [StructLayout(LayoutKind.Sequential)]
    struct Bounds
    {
        internal int Left, Top, Right, Bottom;
        internal Rectangle Rect => Right > Left && Bottom > Top &&
            (long)Right - Left <= int.MaxValue && (long)Bottom - Top <= int.MaxValue
            ? Rectangle.FromLTRB(Left, Top, Right, Bottom) : throw InvalidWindow();
    }

    [StructLayout(LayoutKind.Sequential)]
    struct WindowInfo
    {
        internal int Size;
        internal Bounds Window, Client;
        internal uint Style, Extended, Status, BorderWidth, BorderHeight;
        internal ushort Class, Version;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct MonitorInfo
    {
        internal int Size;
        internal Bounds Screen, Work;
        internal uint Flags;
    }

    [DllImport("user32.dll")] static extern bool GetWindowInfo(IntPtr hwnd, ref WindowInfo info);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hwnd, out Bounds bounds);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr hwnd, int mode);
    [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr hwnd, int mode);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] static extern IntPtr MonitorFromWindow(IntPtr hwnd, int flags);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool GetMonitorInfo(IntPtr monitor, ref MonitorInfo info);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr hwnd, int key, out Bounds bounds, int length);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr hwnd, IntPtr after, int x, int y, int width, int height, uint flags);

    internal sealed class Problem : InvalidOperationException
    {
        internal Problem(string instruction) : base(instruction) { }
    }

    static Problem InvalidWindow() => new("Choose a visible app window on this desktop. Refresh if the window changed.");

    ReplayAppPosition(VisionWindowSource source, uint thread, ushort windowClass, ObservationWindows.Size client,
        IntPtr monitor, Rectangle screen, Rectangle work, Rectangle outer, Rectangle frame,
        ReplayAppPosition neighbor = null, VisionWindowSource content = null)
    {
        if (!screen.Contains(work) || frame.Width <= 0 || frame.Height <= 0) throw InvalidWindow();
        if (!work.Contains(frame))
            throw new Problem("Move the whole window inside one monitor, clear of the taskbar.");
        if (!outer.Contains(frame))
            throw new Problem("The visible frame extends outside the window. Restore it and preview again.");
        this.source = source;
        this.content = content;
        this.thread = thread;
        this.windowClass = windowClass;
        this.client = client;
        this.monitor = monitor;
        this.screen = screen;
        this.work = work;
        this.outer = outer;
        this.frame = frame;
        this.neighbor = neighbor;
    }

    internal static ReplayAppPosition Read(VisionWindowSource source, VisionWindowSource keepClear = null)
    {
        var other = keepClear == null ? null : Read(keepClear);
        using var pixels = new ReplayTarget.Physical();
        if (source == null || source.Window == IntPtr.Zero || source.Pid <= 0) throw InvalidWindow();
        var hwnd = source.Window;
        using var owner = Process.GetProcessById(source.Pid);
        using var self = Process.GetCurrentProcess();
        if (owner.Id == self.Id || owner.SessionId != self.SessionId ||
            owner.StartTime.ToUniversalTime().ToFileTimeUtc() != source.CreationFileTime) throw InvalidWindow();

        const uint caption = 0x00C00000;
        const uint excluded = 0x40000000 | 0x08000000; // child, disabled
        const uint excludedEx = 0x1 | 0x80 | 0x08000000; // dialog frame, tool, no-activate
        var window = new WindowInfo { Size = Marshal.SizeOf<WindowInfo>() };
        uint thread = GetWindowThreadProcessId(hwnd, out var pid);
        if (thread == 0 || pid != source.Pid || !GetWindowInfo(hwnd, ref window) ||
            !ObservationWindows.Measure(hwnd, source.Pid, out var client))
            throw InvalidWindow();
        if (GetAncestor(hwnd, 2) != hwnd || GetWindow(hwnd, 4) != IntPtr.Zero || window.Class is 0 or 32770)
            throw new Problem("Choose the main app window instead of a dialog.");
        if ((window.Style & (0x20000000 | 0x01000000)) != 0)
            throw new Problem("Restore the window from maximized or minimized mode first.");
        if ((window.Style & caption) != caption)
            throw new Problem("Choose a window with a standard title bar.");
        if ((window.Style & excluded) != 0 || (window.Extended & excludedEx) != 0)
            throw new Problem("Choose an enabled app window. Floating tools cannot be placed.");
        VisionWindowSource content = null;
        if (ReplayTarget.IsAppFrame(source))
            content = ReplayTarget.FrameContent(source) ?? throw new Problem("Restore one app inside the Windows frame.");
        else if ((window.Style & 0x80000000) != 0) // WS_POPUP also appears on packaged app frames.
            throw new Problem("Choose the main app window instead of a popup.");

        var monitor = MonitorFromWindow(hwnd, 0);
        var info = new MonitorInfo { Size = Marshal.SizeOf<MonitorInfo>() };
        if (monitor == IntPtr.Zero || !GetMonitorInfo(monitor, ref info) ||
            DwmGetWindowAttribute(hwnd, 9 /* DWMWA_EXTENDED_FRAME_BOUNDS */, out var visible, Marshal.SizeOf<Bounds>()) != 0 ||
            !GetWindowRect(hwnd, out var outer) || outer.Rect != window.Window.Rect ||
            GetWindowThreadProcessId(hwnd, out pid) != thread || pid != source.Pid || owner.HasExited)
            throw InvalidWindow();
        return new ReplayAppPosition(source, thread, window.Class, client, monitor, info.Screen.Rect, info.Work.Rect,
            outer.Rect, visible.Rect, other, content);
    }

    static int Fraction(int offset, int space) => space == 0 ? 500 : (int)((offset * 1000L + space / 2) / space);
    static int Offset(int fraction, int space) => (int)((space * (long)fraction + 500) / 1000);
    static bool Valid(int x, int y) => x is >= 0 and <= 1000 && y is >= 0 and <= 1000;
    internal int Horizontal => Fraction(frame.Left - work.Left, work.Width - frame.Width);
    internal int Vertical => Fraction(frame.Top - work.Top, work.Height - frame.Height);
    internal string Description => Describe(Horizontal, Vertical);

    internal static string Describe(int x, int y)
    {
        if (!Valid(x, y)) throw new ArgumentOutOfRangeException();
        static string Percent(int value) => (value / 10.0).ToString("0.#", CultureInfo.InvariantCulture) + "%";
        string across = x switch { 0 => "left", 500 => "center", 1000 => "right", _ => Percent(x) + " across" };
        string down = y switch { 0 => "top", 500 => "center", 1000 => "bottom", _ => Percent(y) + " down" };
        return across + " · " + down;
    }

    Point Destination(int x, int y) => new(work.Left + Offset(x, work.Width - frame.Width),
        work.Top + Offset(y, work.Height - frame.Height));

    // The closest non-overlapping location must lie in one of four strips.
    // Project the demonstrated point onto each feasible strip. No pixel scan,
    // resize, new lesson or move of the other app.
    internal bool TryGoal(int horizontal, int vertical, out Point goal)
    {
        goal = default;
        if (!Valid(horizontal, vertical)) return false;
        var point = Destination(horizontal, vertical);
        if (neighbor == null) { goal = point; return true; }
        if (source.Window == neighbor.source.Window || monitor != neighbor.monitor ||
            screen != neighbor.screen || work != neighbor.work) return false;
        var other = neighbor.frame;
        if (!other.IntersectsWith(new Rectangle(point, frame.Size))) { goal = point; return true; }
        var best = point;
        long distance = long.MaxValue;
        void Consider(int x, int y)
        {
            long delta = Math.Abs((long)point.X - x) + Math.Abs((long)point.Y - y);
            if (delta >= distance) return;
            best = new Point(x, y);
            distance = delta;
        }
        if (other.Left - work.Left >= frame.Width) Consider(other.Left - frame.Width, point.Y);
        if (work.Right - other.Right >= frame.Width) Consider(other.Right, point.Y);
        if (other.Top - work.Top >= frame.Height) Consider(point.X, other.Top - frame.Height);
        if (work.Bottom - other.Bottom >= frame.Height) Consider(point.X, other.Bottom);
        if (distance == long.MaxValue) return false;
        goal = best;
        return true;
    }

    internal string Side(Point goal)
    {
        if (neighbor == null) throw new InvalidOperationException();
        var box = new Rectangle(goal, frame.Size);
        return box.Right <= neighbor.frame.Left ? "left of" : box.Left >= neighbor.frame.Right ?
            "right of" : box.Bottom <= neighbor.frame.Top ? "above" : "below";
    }

    internal string DescribeGoal(Point goal) => $"{Side(goal)} {Neighbor.Label}";

    internal bool At(int horizontal, int vertical) => TryGoal(horizontal, vertical, out var point) && At(point);
    internal bool At(Point point) =>
        Math.Abs(frame.X - point.X) <= 2 && Math.Abs(frame.Y - point.Y) <= 2 &&
        neighbor?.frame.IntersectsWith(frame) != true;

    bool SameNeighbor(ReplayAppPosition other) => neighbor == null ? other.neighbor == null :
        neighbor.Same(other.neighbor);

    bool SameEnvironment(ReplayAppPosition other) => other != null && source.SameWindow(other.source) &&
        (content == null ? other.content == null : content.SameWindow(other.content)) &&
        thread == other.thread && windowClass == other.windowClass && monitor == other.monitor &&
        screen == other.screen && work == other.work && client.Dpi == other.client.Dpi &&
        client.Width == other.client.Width && client.Height == other.client.Height &&
        outer.Size == other.outer.Size && frame.Size == other.frame.Size &&
        frame.X - outer.X == other.frame.X - other.outer.X && frame.Y - outer.Y == other.frame.Y - other.outer.Y;

    internal bool Same(ReplayAppPosition other) => SameEnvironment(other) && frame.Location == other.frame.Location;

    internal bool SamePair(ReplayAppPosition other) => Same(other) && SameNeighbor(other);

    // A search never needs permission to move. Only offer the extra action
    // for a pair of ordinary, restored windows with an actual free position.
    internal static ReplayAppPosition Offer(VisionWindowSource target, VisionWindowSource input, ReplayAppLesson lesson)
    {
        if (input == null || lesson?.Action != ReplayAppAction.Position) return null;
        try
        {
            var pair = Read(target, input);
            return pair.TryGoal(lesson.Horizontal.Value, lesson.Vertical.Value, out var goal) && !pair.At(goal) ? pair : null;
        }
        catch (Exception ex) when (ex is InvalidOperationException or ArgumentException or Win32Exception or OverflowException)
        { return null; }
    }

    internal Point ShiftTo(ReplayAppPosition other) =>
        new(checked(other.frame.X - frame.X), checked(other.frame.Y - frame.Y));

    // A thousandth of the available width can span several physical pixels.
    // Undo belongs to one live window, so keep its exact origin until readback.
    bool CanRestore(ReplayAppPosition restore, int horizontal, int vertical) =>
        SameEnvironment(restore) && restore.Horizontal == horizontal && restore.Vertical == vertical;

    internal bool Reached(ReplayAppPosition after, int horizontal, int vertical, ReplayAppPosition restore = null) =>
        SameEnvironment(after) && (restore == null ? SameNeighbor(after) && after.At(horizontal, vertical) :
            CanRestore(restore, horizontal, vertical) && restore.Same(after));

    bool TryDestination(int horizontal, int vertical, ReplayAppPosition restore, out Point goal)
    {
        goal = default;
        if (restore != null)
        {
            if (!CanRestore(restore, horizontal, vertical) || Same(restore)) return false;
            goal = restore.frame.Location;
        }
        else
        {
            if (!TryGoal(horizontal, vertical, out goal) || At(goal)) return false;
        }
        return work.Contains(new Rectangle(goal, frame.Size));
    }

    // SetWindowPos uses the outer origin. Keep the visible DWM frame within
    // the work area even when the invisible border extends past a screen edge.
    Point OuterOrigin(Point goal) => new(checked(goal.X - (frame.X - outer.X)), checked(goal.Y - (frame.Y - outer.Y)));

    internal bool Move(int horizontal, int vertical, uint mark, CancellationToken stop, ReplayAppPosition restore = null)
    {
        bool Ready() => !stop.IsCancellationRequested && mark != 0 && ControlWindow.Foreground(source) &&
            !ControlWindow.Escape && !ReplayTarget.Mouse.Modified && !ReplayTarget.Mouse.AnyButton &&
            ControlWindow.InputMark() == mark;
        if (!Thread.CurrentThread.IsBackground || !TryDestination(horizontal, vertical, restore, out var goal) || !Ready())
            return false;
        using var pixels = new ReplayTarget.Physical();
        try
        {
            var point = OuterOrigin(goal);
            var fresh = Read(source, restore == null ? Neighbor : null);
            if (!Same(fresh) || restore == null && !SameNeighbor(fresh) || !Ready()) return false;
            const uint flags = 0x0001 | 0x0004 | 0x0010 | 0x0200; // NOSIZE | NOZORDER | NOACTIVATE | NOOWNERZORDER
            return SetWindowPos(source.Window, IntPtr.Zero, point.X, point.Y, 0, 0, flags);
        }
        catch (Exception ex) when (ex is InvalidOperationException or ArgumentException or Win32Exception or OverflowException)
        { return false; }
    }

    internal static void SelfTest()
    {
        static void Check(bool ok)
        {
            if (!ok) throw new InvalidOperationException("Replay window position check failed.");
        }
        var screen = new Rectangle(-1920, -1080, 1920, 1080);
        var work = new Rectangle(-1920, -1040, 1920, 1040);
        ReplayAppPosition Sample(int x, int y, int width = 920, int height = 540, uint dpi = 96, int handle = 1,
            Rectangle? display = null, Rectangle? area = null, ReplayAppPosition neighbor = null,
            VisionWindowSource content = null)
        {
            var source = new VisionWindowSource(1, new IntPtr(handle), 123, "");
            var visible = new Rectangle(x, y, width, height);
            return new ReplayAppPosition(source, 1, 1, new ObservationWindows.Size(width, height - 30, dpi),
                new IntPtr(2), display ?? screen, area ?? work, Rectangle.Inflate(visible, 8, 8), visible, neighbor, content);
        }
        var start = Sample(-1920, -790);
        Check(start.Description == "left · center" && start.Same(Sample(-1920, -790)));
        var lesson = Sample(-1720, -690);
        Check(lesson.Description == "20% across · 70% down" && !start.Same(lesson));
        var smaller = Sample(-1920, -1040, 420, 240);
        Check(smaller.Destination(lesson.Horizontal, lesson.Vertical) == new Point(-1620, -480));
        Check(smaller.OuterOrigin(smaller.Destination(0, 0)) == new Point(-1928, -1048));
        Check(smaller.Destination(1000, 1000) == new Point(-420, -240));
        Check(start.Reached(Sample(-1718, -692), 200, 700) && !start.Reached(Sample(-1717, -690), 200, 700));
        Check(!start.Reached(Sample(-1720, -690, dpi: 144), 200, 700) &&
            !start.Reached(Sample(-1720, -690, handle: 2), 200, 700) && !start.Reached(smaller, 0, 0));
        Check(!start.At(-1, 500) && !start.At(0, 1001) && Sample(-1920, -1040, 1920, 1040).Horizontal == 500);

        var left = Sample(-1920, -1040, handle: 2);
        var pair = Sample(-1600, -800, neighbor: left);
        Check(pair.SamePair(Sample(-1600, -800, neighbor: left)) &&
            !pair.SamePair(Sample(-1600, -800, neighbor: Sample(-1919, -1040, handle: 2))) &&
            !pair.SamePair(Sample(-1600, -800)) && !pair.SamePair(null));
        Check(pair.ShiftTo(Sample(-1000, -1040, neighbor: left)) == new Point(600, -240));
        Check(pair.Side(new Point(-1000, -1040)) == "right of" &&
            Sample(-1920, -1040, neighbor: Sample(-1000, -1040, handle: 2)).Side(new Point(-1920, -1040)) == "left of");
        Check(pair.TryGoal(0, 0, out var fit) && fit == new Point(-1000, -1040) &&
            pair.TryGoal(1000, 1000, out fit) && fit == new Point(-920, -540));
        Check(pair.Reached(Sample(-1000, -1040, neighbor: left), 0, 0) &&
            !pair.Reached(Sample(-1001, -1040, neighbor: left), 0, 0) && // Even one pixel of overlap matters.
            !pair.Reached(Sample(-1000, -1040, neighbor: Sample(-1920, -1039, handle: 2)), 0, 0));
        Check(!Sample(-1600, -800, neighbor: start).TryGoal(0, 0, out _) &&
            !Sample(-1600, -800, neighbor: Sample(-1500, -800, handle: 2)).TryGoal(0, 0, out _));
        Check(Sample(-1600, -800, 420, 240, neighbor: left).TryGoal(0, 500, out fit) &&
            fit == new Point(-1920, -500));
        Check(Sample(-1000, -1040, neighbor: left).Reached(start, start.Horizontal, start.Vertical, start));
        var hosted = Sample(-1920, -790, content: new VisionWindowSource(3, new IntPtr(5), 456, ""));
        Check(!hosted.Same(start) && !start.Same(hosted) &&
            !hosted.Same(Sample(-1920, -790, content: new VisionWindowSource(3, new IntPtr(5), 457, ""))) &&
            hosted.Same(Sample(-1920, -790, content: new VisionWindowSource(3, new IntPtr(5), 456, ""))));

        // 7000 px of travel: both 3500 and 3503 round to 50%. Only 3503 is the original.
        ReplayAppPosition Wide(int offset, int workHeight = 2120) => Sample(-7680 + offset, 840, 680, 520,
            display: new Rectangle(-7680, 0, 7680, 2160), area: new Rectangle(-7680, 40, 7680, workHeight));
        var original = Wide(3503);
        var centered = Wide(3500);
        Check(original.Horizontal == 500 && original.Vertical == 500 && !original.At(500, 500));
        Check(!centered.TryDestination(500, 500, null, out _) &&
            centered.TryDestination(500, 500, original, out var goal) && centered.OuterOrigin(goal) == original.outer.Location);
        Check(centered.Reached(Wide(3503), 500, 500, original) &&
            !centered.Reached(Wide(3502), 500, 500, original) && !centered.Reached(centered, 500, 500, original));
        Check(!centered.TryDestination(500, 500, centered, out _) && !centered.TryDestination(499, 500, original, out _) &&
            !Wide(3500, 2100).TryDestination(500, 500, original, out _) &&
            !start.TryDestination(200, 700, Sample(-1720, -690, handle: 2), out _) &&
            !start.TryDestination(0, 0, smaller, out _));
        try { Sample(-1921, -1040); }
        catch (InvalidOperationException) { return; }
        throw new InvalidOperationException("Off-screen Replay position accepted.");
    }
}
