using ReflexCore.Vision;
using System;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;

namespace ReflexCore.Studio;

internal sealed partial class ReplayTarget
{
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string className, string title);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);

    internal static bool IsAppFrame(VisionWindowSource frame) => ClassName(frame.Window) == "ApplicationFrameWindow";

    // A packaged app may have its own CoreWindow immediately inside the
    // Windows frame process. Bind both lifetimes for placement, tab lessons
    // and Calculator reads. Ordinary coordinate replay stays single-PID.
    internal static VisionWindowSource FrameContent(VisionWindowSource frame)
    {
        const string core = "Windows.UI.Core.CoreWindow";
        if (!WindowPresent(frame) || !IsAppFrame(frame)) return null;
        var child = FindWindowEx(frame.Window, IntPtr.Zero, core, null);
        if (child == IntPtr.Zero || FindWindowEx(frame.Window, child, core, null) != IntPtr.Zero ||
            GetAncestor(child, 2) != frame.Window || !IsWindowVisible(child) ||
            GetWindowThreadProcessId(child, out uint pid) == 0 || pid is 0 or > int.MaxValue || pid == frame.Pid)
            return null;
        using var owner = Process.GetProcessById(frame.Pid);
        using var content = Process.GetProcessById((int)pid);
        using var self = Process.GetCurrentProcess();
        if (pid == self.Id || content.SessionId != self.SessionId || owner.SessionId != self.SessionId ||
            owner.StartTime.ToUniversalTime().ToFileTimeUtc() != frame.CreationFileTime ||
            !string.Equals(owner.MainModule.FileName, Path.Combine(Environment.SystemDirectory,
                "ApplicationFrameHost.exe"), StringComparison.OrdinalIgnoreCase)) return null;
        return new VisionWindowSource(content.Id, child, content.StartTime.ToUniversalTime().ToFileTimeUtc(),
            content.ProcessName);
    }

    // Distinguish a standard Win32 dialog from its owner, and packaged
    // apps sharing a host. Never inspect window titles or bind by label.
    internal static VisionWindowSource AppChoice(VisionWindowSource source)
    {
        const string host = "ApplicationFrameHost";
        try
        {
            if (!source.Label.StartsWith(host + " ", StringComparison.OrdinalIgnoreCase))
                return !source.Label.StartsWith("(dialog) ", StringComparison.Ordinal) && ClassName(source.Window) == "#32770" ?
                    new VisionWindowSource(source.Pid, source.Window, source.CreationFileTime, "(dialog) " + source.Label) :
                    source;
            var content = FrameContent(source);
            if (content != null)
                return new VisionWindowSource(source.Pid, source.Window, source.CreationFileTime,
                    content.Label + " (Windows frame)" + source.Label.Substring(host.Length));
        }
        catch (Exception ex) when (ex is Win32Exception or InvalidOperationException or ArgumentException)
        { /* A closed or inaccessible content window cannot supply a label. */ }
        return source;
    }

    internal static VisionWindowSource RefreshChoice(VisionWindowSource source)
    {
        if (!ObservationWindows.Measure(source.Window, source.Pid, out var size)) return null;
        using var owner = Process.GetProcessById(source.Pid);
        var label = ObservationWindows.Describe(owner.ProcessName, size, source.Pid, source.Window);
        var current = VisionFrameSession.Bind(source.Pid, source.Window, label);
        return source.SameWindow(current) ? AppChoice(current) : null;
    }

    // Take one geometry snapshot per group for the picker. Window titles
    // and document contents are deliberately not part of these hints.
    internal static string[] WindowHints(VisionWindowSource[] group)
    {
        if (group.Length < 2) return null;
        var x = new long[group.Length];
        var y = new long[group.Length];
        for (int i = 0; i < group.Length; i++)
        {
            if (!GetWindowRect(group[i].Window, out var r)) return null;
            x[i] = (long)r.Left + r.Right;
            y[i] = (long)r.Top + r.Bottom;
        }
        return PositionHints(x, y);
    }

    // Coordinates are doubled centers. Use one unambiguous axis across
    // the group, or keep the regular window labels when centers coincide.
    internal static string[] PositionHints(long[] x, long[] y)
    {
        string[] Along(long[] values, bool horizontal)
        {
            var order = Enumerable.Range(0, values.Length).OrderBy(i => values[i]).ToArray();
            var labels = new string[order.Length];
            for (int i = 0; i < order.Length; i++)
            {
                if (i > 0 && values[order[i]] - values[order[i - 1]] < 32) return null;
                labels[order[i]] = i == 0 ? (horizontal ? "Left" : "Upper") :
                    i == order.Length - 1 ? (horizontal ? "Right" : "Lower") :
                    order.Length == 3 ? "Middle" :
                    $"{i + 1} of {order.Length} from {(horizontal ? "left" : "top")}";
            }
            return labels;
        }
        return x.Max() - x.Min() >= y.Max() - y.Min() ?
            Along(x, true) ?? Along(y, false) : Along(y, false) ?? Along(x, true);
    }
}
