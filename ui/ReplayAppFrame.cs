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
    [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr window, int relation);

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
        var frames = Frames(group);
        return frames == null ? null : Labels(frames);
    }

    // Identically placed editors can share a process and dimensions. Show
    // the stack at picker creation only. Stacking must never assign a role
    // in a later task. Give up on a changing or incomplete snapshot.
    internal static string[] EditorStack(VisionWindowSource[] group)
    {
        if (group.Length < 2 || !group.All(IsEditor)) return null;
        var labels = new string[group.Length];
        int next = 0;
        var current = GetWindow(group[0].Window, 0 /* GW_HWNDFIRST */);
        for (int count = 0; count < 512 && current != IntPtr.Zero; ++count)
        {
            int index = Array.FindIndex(group, w => w.Window == current);
            if (index >= 0)
            {
                if (labels[index] != null || !WindowPresent(group[index])) return null;
                labels[index] = next == 0 ? "Front" : next == group.Length - 1 ? "Back" :
                    group.Length == 3 ? "Middle" : $"{next + 1} of {group.Length} from front";
                if (++next == group.Length) return labels;
            }
            current = GetWindow(current, 2 /* GW_HWNDNEXT */);
        }
        return null;
    }

    static System.Drawing.Rectangle[] Frames(VisionWindowSource[] group)
    {
        var frames = new System.Drawing.Rectangle[group.Length];
        for (int i = 0; i < group.Length; i++)
        {
            if (!GetWindowRect(group[i].Window, out var r)) return null;
            frames[i] = System.Drawing.Rectangle.FromLTRB(r.Left, r.Top, r.Right, r.Bottom);
        }
        return frames;
    }

    static string[] Labels(System.Drawing.Rectangle[] frames) =>
        PositionHints(frames.Select(r => (long)r.Left + r.Right).ToArray(),
                      frames.Select(r => (long)r.Top + r.Bottom).ToArray());

    internal static bool IsEditor(VisionWindowSource w) =>
        w.Label.StartsWith("Notepad ", StringComparison.OrdinalIgnoreCase);

    // A cascade can name the same windows again. It cannot teach the role
    // of a replacement. Only transfer a clearly separated row or column.
    internal static string[] GuideRoles(VisionWindowSource[] editors, bool sameWindows = false)
    {
        if (editors.Length != 3 || editors.Any(w => w == null || !IsEditor(w) || w.Pid != editors[0].Pid ||
            !ObservationWindows.Measure(w.Window, w.Pid, out _))) return null;
        return sameWindows ? WindowHints(editors) : GuidePositions(Frames(editors));
    }

    // Map by window lifetime first. A partially replaced set is ambiguous
    // even if the remaining apps happen to have the previous geometry.
    internal static int[] PreviousRoles(VisionWindowSource[] previous, VisionWindowSource[] current)
    {
        if (previous?.Length != 3 || current.Length != 3 || previous.Any(w => w == null)) return null;
        var matches = previous.Select(old => Array.FindIndex(current, old.SameWindow)).ToArray();
        if (matches.All(i => i == -1)) return Array.Empty<int>();
        return matches.All(i => i >= 0) && matches.Distinct().Count() == 3 ? matches : null;
    }

    internal static string[] GuidePositions(System.Drawing.Rectangle[] frames)
    {
        if (frames?.Length != 3 || frames.Any(r => r.Width <= 0 || r.Height <= 0)) return null;
        var labels = Labels(frames);
        if (labels == null) return null;
        bool row = labels.Contains("Left");
        var sorted = frames.OrderBy(r => row ? r.Left : r.Top).ToArray();
        int common = frames.Min(r => row ? r.Bottom : r.Right) - frames.Max(r => row ? r.Top : r.Left);
        if (common < frames.Min(r => row ? r.Height : r.Width) / 2) return null;
        for (int i = 1; i < sorted.Length; i++)
        {
            var a = sorted[i - 1];
            var b = sorted[i];
            int overlap = row ? a.Right - b.Left : a.Bottom - b.Top;
            int shorter = row ? Math.Min(a.Width, b.Width) : Math.Min(a.Height, b.Height);
            if (overlap > shorter / 5) return null;
        }
        return labels;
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
