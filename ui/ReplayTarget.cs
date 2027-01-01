using ReflexCore.Vision;
using System;
using System.ComponentModel;
using System.Diagnostics;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Threading.Tasks;
using System.Windows.Automation;

namespace ReflexCore.Studio;

// Live authority is an exact, foreground client, never a saved executable
// name, PID or coordinate. Record only the mouse, only while visibly armed.
internal sealed partial class ReplayTarget : IDisposable
{
    readonly Process process;
    readonly VisionWindowSource source;
    internal readonly string App, Name;
    internal IntPtr Window => source.Window;
    internal VisionWindowSource Source => source;
    internal bool Foreground => GetForegroundWindow() == Window;
    // Cheap liveness check while awaiting focus or an approval. Binding and
    // dispatch also verify the process start time. A sibling need not be main.
    internal static bool WindowPresent(VisionWindowSource choice) =>
        GetWindowThreadProcessId(choice.Window, out uint pid) != 0 && pid == choice.Pid &&
        GetAncestor(choice.Window, 2) == choice.Window;
    internal static IntPtr Front => GetForegroundWindow();

    // A native checkbox provider can temporarily activate its TabPage HWND.
    // After the foreground handoff, accept only descendants of that exact
    // root on its UI thread. Owned dialogs and sibling windows have other roots.
    internal static bool AppFocus(VisionWindowSource choice, IntPtr front)
    {
        if (front == IntPtr.Zero || choice == null) return false;
        if (front == choice.Window) return true;
        if (GetAncestor(front, 2) != choice.Window) return false;
        uint thread = GetWindowThreadProcessId(front, out uint pid);
        return thread != 0 && pid == choice.Pid &&
            GetWindowThreadProcessId(choice.Window, out uint rootPid) == thread && rootPid == pid;
    }
    internal bool Held { get; private set; }
    internal int Width { get; private set; }
    internal int Height { get; private set; }
    Point origin;
    const uint ReplayTag = 0x52435250;

    internal ReplayTarget(VisionWindowSource choice)
    {
        source = choice;
        process = Process.GetProcessById(choice.Pid);
        try
        {
            using var own = Process.GetCurrentProcess();
            if (process.StartTime.ToUniversalTime().ToFileTimeUtc() != choice.CreationFileTime ||
                process.Id == own.Id) throw new InvalidOperationException();
            Name = process.ProcessName;
            using var sha = SHA256.Create();
            string signature = process.MainModule.FileName.ToUpperInvariant() + "\n" + ClassName(Window);
            App = BitConverter.ToString(sha.ComputeHash(Encoding.UTF8.GetBytes(signature))).Replace("-", "");
            if (!Measure(false)) throw new InvalidOperationException();
        }
        catch { process.Dispose(); throw; }
    }

    internal bool Measure(bool same)
    {
        using var dpi = new Physical();
        if (process.HasExited || !ObservationWindows.Measure(Window, process.Id, out var sz) ||
            sz.Width is < 32 or > 32768 || sz.Height is < 32 or > 32768 ||
            (same && (Width != sz.Width || Height != sz.Height))) return false;
        var point = new Point();
        if (!ClientToScreen(Window, ref point)) return false;
        if (same && point != origin) return false;
        Width = sz.Width; Height = sz.Height; origin = point;
        return true;
    }

    static string ClassName(IntPtr w)
    {
        var name = new StringBuilder(256);
        if (GetClassName(w, name, name.Capacity) == 0) throw new Win32Exception();
        // WPF allocates a fresh class suffix on each launch. Keep the
        // wrapper's stable app portion. Never use a title as its identity.
        string value = name.ToString();
        int tail = value.LastIndexOf(';');
        return value.StartsWith("HwndWrapper[", StringComparison.Ordinal) && tail > 0 &&
            value.EndsWith("]", StringComparison.Ordinal) &&
            Guid.TryParse(value.Substring(tail + 1, value.Length - tail - 2), out _)
            ? value.Substring(0, tail) + "]" : value;
    }

    int Surface(Point p) => SurfaceAt(Window, process.Id, p);

    internal static int SurfaceAt(IntPtr window, int processId, Point p, VisionWindowSource tabContent = null)
    {
        var child = WindowFromPoint(p);
        if (child == IntPtr.Zero || GetAncestor(child, 2) != window) return 0;
        GetWindowThreadProcessId(child, out uint pid);
        if (tabContent == null ? pid != processId :
            pid != tabContent.Pid || (child != tabContent.Window && !IsChild(tabContent.Window, child))) return 0;
        // A relative point must still land on the same kind of control.
        int hash = 17;
        foreach (char c in ClassName(child)) hash = unchecked(hash * 31 + c);
        return hash == 0 ? 1 : hash;
    }

    [DllImport("user32.dll")] static extern uint GetMessagePos();

    internal ReplayStep Sample(ReplayOp op, int at, int wheel, bool appGesture = false, VisionWindowSource tabContent = null,
        bool queuedPoint = false)
    {
        using var dpi = new Physical();
        // A short drag can finish before the UI thread samples its press.
        // For this lesson use each input message's original screen point.
        var packed = queuedPoint ? GetMessagePos() : 0;
        if (!(appGesture ? AppFocus(source, Front) : Foreground) || !Measure(true)) return null;
        Point p;
        if (queuedPoint) p = new Point(unchecked((short)packed), unchecked((short)(packed >> 16)));
        else if (!GetCursorPos(out p)) return null;
        int x = p.X - origin.X, y = p.Y - origin.Y;
        if ((uint)x >= Width || (uint)y >= Height) return null;
        int control = appGesture ? SurfaceAt(Window, process.Id, p, tabContent) : Surface(p);
        return control == 0 ? null : new ReplayStep { X = x, Y = y, Op = op, Ms = at, Wheel = wheel, Surface = control };
    }

    // Hover paint follows the last click. Exclude only a known, small
    // pushbutton. Checkboxes, custom surfaces and drag destinations can
    // themselves be the result. Never infer a rectangle around the pointer.
    internal RectangleF LastButton(ReplayTake take, out IntPtr control)
    {
        control = IntPtr.Zero;
        int n = take.Steps.Count;
        if (n < 2) return default;
        var up = take.Steps[n - 1];
        var down = take.Steps[n - 2];
        if (up.Op != ReplayOp.Release || down.Op != ReplayOp.Press || up.Surface != down.Surface)
            return default;
        using var dpi = new Physical();
        var p = new Point(origin.X + ReplayTake.Map(up.X, take.Width, Width),
                          origin.Y + ReplayTake.Map(up.Y, take.Height, Height));
        if (Surface(p) != up.Surface) return default;
        var child = WindowFromPoint(p);
        if (child == Window || child == IntPtr.Zero || GetAncestor(child, 2) != Window) return default;
        var name = ClassName(child);
        if (!(name.Equals("Button", StringComparison.OrdinalIgnoreCase) ||
              name.StartsWith("WindowsForms10.BUTTON.", StringComparison.OrdinalIgnoreCase)) ||
            !GetWindowRect(child, out var r)) return default;
        int w = r.Right - r.Left, h = r.Bottom - r.Top;
        if (w <= 0 || h <= 0 || w * 2 > Width || h * 3 > Height ||
            r.Left < origin.X || r.Top < origin.Y || r.Right > origin.X + Width || r.Bottom > origin.Y + Height)
            return default;
        control = child;
        return new RectangleF((float)(r.Left - origin.X) / Width, (float)(r.Top - origin.Y) / Height,
            (float)w / Width, (float)h / Height);
    }

    // WinForms gives pushbuttons and toggles the same window class and
    // style. Read the accessible role off the dispatcher, never the label.
    internal static Task<bool> IsPushButton(IntPtr control, int pid) => Task.Run(() =>
    {
        try
        {
            var element = AutomationElement.FromHandle(control);
            return element.Current.ProcessId == pid && element.Current.ControlType == ControlType.Button &&
                element.GetCurrentPropertyValue(AutomationElement.IsTogglePatternAvailableProperty) is false;
        }
        catch (Exception) { return false; }
    });

    internal bool Send(ReplayStep step, ReplayTake take) => SendCore(step, take, false);

    // The local button centre comes from this window's second observation.
    // Never replay a coordinate or an app identity from the demonstration.
    internal bool ExportOnce(ReplayExportObservation seen, uint inputMark)
    {
        if (seen == null || !seen.Fresh || !seen.IsFor(source) || Held ||
            seen.Width != Width || seen.Height != Height || ReplayExportBinding.Digest(Name) == null)
            return false;
        var local = new ReplayTake { Width = Width, Height = Height, App = App };
        var step = new ReplayStep { X = seen.X, Y = seen.Y, Surface = seen.Surface, Op = ReplayOp.Press };
        return SendCore(step, local, true, inputMark);
    }

    bool SendCore(ReplayStep step, ReplayTake take, bool completeClick, uint inputMark = 0)
    {
        if (!Foreground || take.App != App || !Measure(true) || !take.Fits(Width, Height) ||
            (!Held && Mouse.AnyButton)) return false;
        using var dpi = new Physical();
        var p = new Point(origin.X + ReplayTake.Map(step.X, take.Width, Width),
                          origin.Y + ReplayTake.Map(step.Y, take.Height, Height));
        if (step.Surface == 0 || Surface(p) != step.Surface || !Foreground || Mouse.StopKey || Mouse.Modified) return false;
        int left = GetSystemMetrics(76), top = GetSystemMetrics(77), w = GetSystemMetrics(78), h = GetSystemMetrics(79);
        if ((uint)(p.X - left) >= w || (uint)(p.Y - top) >= h || w <= 0 || h <= 0) return false;
        var move = new MouseInput {
            X = ReplayTake.Map(p.X - left, w, 65536), Y = ReplayTake.Map(p.Y - top, h, 65536),
            Flags = 0xC001 // absolute move on the virtual desktop
        };
        var command = new MouseInput();
        switch (step.Op)
        {
            case ReplayOp.Press when !Held: command.Flags = 2; break;
            case ReplayOp.Move when Held: break;
            case ReplayOp.Release when Held: command.Flags = 4; break;
            case ReplayOp.Wheel when !Held: command.Flags = 0x800; command.Data = step.Wheel; break;
            default: return false;
        }
        var batch = completeClick ? new[] { move, command, new MouseInput { Flags = 4 } } :
            command.Flags == 0 ? new[] { move } : new[] { move, command };
        for (int i = 0; i < batch.Length; ++i) batch[i].DataBlock.Extra = (UIntPtr)ReplayTag;
        if (completeClick && (ControlWindow.InputMark() != inputMark || Mouse.StopKey ||
            Mouse.Modified || Mouse.AnyButton || !Foreground)) return false;
        uint sent = SendInput((uint)batch.Length, batch, Marshal.SizeOf(typeof(MouseInput)));
        if (completeClick)
        {
            Held = sent == 2; // Dispose releases only our own outstanding down.
            return sent == batch.Length;
        }
        if (sent != batch.Length) return false;
        if (step.Op == ReplayOp.Press) Held = true;
        if (step.Op == ReplayOp.Release) Held = false;
        return true;
    }

    public void Dispose()
    {
        if (Held)
        {
            // Complete our own outstanding down even on cancellation. Never
            // navigate or move the pointer to try to recover lost focus.
            SendInput(1, new[] { new MouseInput { Flags = 4 } }, Marshal.SizeOf(typeof(MouseInput)));
            Held = false;
        }
        process.Dispose();
    }

    [StructLayout(LayoutKind.Sequential)] struct MouseInput
    {
        internal uint Type;
        internal PacketData DataBlock;
        internal int X { set => DataBlock.X = value; }
        internal int Y { set => DataBlock.Y = value; }
        internal int Data { set => DataBlock.Data = value; }
        internal uint Flags { get => DataBlock.Flags; set => DataBlock.Flags = value; }
        [StructLayout(LayoutKind.Sequential)]
        internal struct PacketData
        {
            internal int X, Y, Data;
            internal uint Flags, Time;
            internal UIntPtr Extra;
        }
    }
    internal readonly struct Physical : IDisposable
    {
        readonly IntPtr before;
        public Physical()
        {
            before = SetThreadDpiAwarenessContext(new IntPtr(-4));
            if (before == IntPtr.Zero) throw new Win32Exception();
        }
        public void Dispose() => SetThreadDpiAwarenessContext(before);
    }

    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point point);
    [DllImport("user32.dll")] static extern bool IsChild(IntPtr parent, IntPtr child);
    [StructLayout(LayoutKind.Sequential)] struct Bounds { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr window, out Bounds bounds);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr w, uint flag);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr w, StringBuilder s, int count);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr w, ref Point p);
    [DllImport("user32.dll")] static extern bool GetCursorPos(out Point p);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int index);
    [DllImport("user32.dll")] static extern uint SendInput(uint count, [In] MouseInput[] events, int size);

    // Input registration belongs only to a short recording/playback session.
    // No keyboard device registration or keyboard events are ever collected.
    internal static class Mouse
    {
        [StructLayout(LayoutKind.Sequential)] struct Device
        {
            internal ushort Page, Usage;
            internal uint Flags;
            internal IntPtr Target;
        }

        [DllImport("user32.dll", SetLastError = true)]
        static extern bool RegisterRawInputDevices([In] Device[] devices, uint count, uint size);
        [DllImport("user32.dll")]
        static extern uint GetRegisteredRawInputDevices([Out] Device[] devices, ref uint count, uint size);
        [DllImport("user32.dll")]
        static extern uint GetRawInputData(IntPtr handle, uint command, [Out] byte[] bytes, ref uint size, uint header);
        [DllImport("user32.dll")] static extern short GetAsyncKeyState(int key);

        static bool Down(int key) => GetAsyncKeyState(key) < 0;
        internal static bool StopKey => Down(27);
        internal static bool Modified => Down(16) || Down(17) || Down(18) || Down(91) || Down(92);
        internal static bool AnyButton => Down(1) || Down(2) || Down(4) || Down(5) || Down(6);

        internal static bool Listen(IntPtr owner, bool active)
        {
            if (owner == IntPtr.Zero) return false;
            uint size = (uint)Marshal.SizeOf(typeof(Device)), count = 0;
            if (GetRegisteredRawInputDevices(null, ref count, size) != 0 || count > 128) return false;
            var devices = new Device[count];
            if (count != 0 && GetRegisteredRawInputDevices(devices, ref count, size) != devices.Length) return false;
            foreach (var item in devices)
                if (item.Page == 1 && item.Usage == 2 && (active || item.Target != owner)) return false;
            var device = new Device { Page = 1, Usage = 2, Flags = active ? 0x100u : 1u,
                Target = active ? owner : IntPtr.Zero };
            return RegisterRawInputDevices(new[] { device }, 1, size);
        }

        internal static bool Packet(IntPtr handle, byte[] bytes, out int buttons, out int wheel, out bool motion)
        {
            buttons = wheel = 0;
            motion = false;
            uint count = (uint)bytes.Length;
            int start = IntPtr.Size * 2 + 8;
            uint n = GetRawInputData(handle, 0x10000003, bytes, ref count, (uint)start);
            if (n > bytes.Length || n < start + 24 || BitConverter.ToInt32(bytes, 0) != 0) return false;
            if (BitConverter.ToUInt32(bytes, start + 20) == ReplayTag) return false;
            buttons = BitConverter.ToUInt16(bytes, start + 4);
            wheel = BitConverter.ToInt16(bytes, start + 6);
            motion = BitConverter.ToInt32(bytes, start + 12) != 0 || BitConverter.ToInt32(bytes, start + 16) != 0;
            return true;
        }
    }
}
