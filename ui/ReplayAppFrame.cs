using ReflexCore.Vision;
using System;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;

namespace ReflexCore.Studio;

internal sealed partial class ReplayTarget
{
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string className, string title);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);

    // A packaged app may have its own CoreWindow immediately inside the
    // Windows frame process. Bind both lifetimes for tab-position lessons
    // only. Other controls and ordinary coordinate replay stay single-PID.
    internal static VisionWindowSource FrameContent(VisionWindowSource frame)
    {
        const string core = "Windows.UI.Core.CoreWindow";
        if (!WindowPresent(frame) || ClassName(frame.Window) != "ApplicationFrameWindow") return null;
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

    // For two windows of the same editor, give the operator a visual cue
    // without inspecting either title. Only the original window ID binds.
    internal static string RelativePosition(VisionWindowSource item, VisionWindowSource other)
    {
        if (item.Pid != other.Pid || item.SameWindow(other) ||
            !GetWindowRect(item.Window, out var a) || !GetWindowRect(other.Window, out var b)) return "";
        long dx = (long)a.Left + a.Right - b.Left - b.Right;
        long dy = (long)a.Top + a.Bottom - b.Top - b.Bottom;
        if (Math.Max(Math.Abs(dx), Math.Abs(dy)) < 32) return "";
        return Math.Abs(dx) >= Math.Abs(dy) ? (dx < 0 ? "Left" : "Right") : (dy < 0 ? "Upper" : "Lower");
    }
}
