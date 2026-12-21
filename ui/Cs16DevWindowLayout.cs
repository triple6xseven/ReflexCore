using ReflexCore.Vision;
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Runtime.InteropServices;
using Screen = System.Windows.Forms.Screen;

namespace ReflexCore.Studio;

internal sealed class Cs16DevWindowLayout
{
    const string Preferences = "studio-cs16-dev-layout.json";
    readonly Dictionary<string, object> saved = WidgetSettings.Read(Path.Combine(WidgetSettings.Folder, Preferences));
    readonly Dictionary<string, (IntPtr Window, int Pid, long Created)> tracked = new();

    [StructLayout(LayoutKind.Sequential)]
    struct Bounds
    {
        internal int Left, Top, Right, Bottom;
        internal Rectangle Rectangle => System.Drawing.Rectangle.FromLTRB(Left, Top, Right, Bottom);
    }

    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr window, out Bounds bounds);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] static extern bool IsIconic(IntPtr window);
    [DllImport("user32.dll")] static extern bool IsZoomed(IntPtr window);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint pid);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int width, int height, uint flags);

    static bool IsOwned(IntPtr window, int pid, long created)
    {
        if (window == IntPtr.Zero || GetWindowThreadProcessId(window, out uint owner) == 0 || owner != (uint)pid) return false;
        try
        {
            using var process = Process.GetProcessById(pid);
            return !process.HasExited && process.StartTime.ToUniversalTime().ToFileTimeUtc() == created;
        }
        catch (ArgumentException) { return false; }
        catch (InvalidOperationException) { return false; }
        catch (System.ComponentModel.Win32Exception) { return false; }
    }

    internal void Track(string role, VisionWindowSource window) => Track(role, window.Window, window.Pid, window.CreationFileTime);

    internal void Track(string role, IntPtr window, int pid, long created)
    {
        if (!IsOwned(window, pid, created)) return;
        if (tracked.TryGetValue(role, out var current) && current == (window, pid, created)) return;
        tracked[role] = (window, pid, created);
        Restore(role, window, pid, created);
    }

    internal void Restore()
    {
        foreach (var role in tracked)
            Restore(role.Key, role.Value.Window, role.Value.Pid, role.Value.Created);
    }

    void Restore(string role, IntPtr window, int pid, long created)
    {
        if (!IsOwned(window, pid, created)) return;
        if (!IsIconic(window) && !IsZoomed(window) && saved.TryGetValue(role, out var value) &&
            value is string data && TryReadBounds(data, out var position))
        {
            var area = Screen.FromRectangle(position).WorkingArea;
            int width = Math.Min(position.Width, area.Width);
            int height = Math.Min(position.Height, area.Height);
            int left = Math.Max(area.Left, Math.Min(position.Left, area.Right - width));
            int top = Math.Max(area.Top, Math.Min(position.Top, area.Bottom - height));
            const uint noZOrderOrActivation = 0x0004 | 0x0010;
            if (IsOwned(window, pid, created)) SetWindowPos(window, IntPtr.Zero, left, top, width, height, noZOrderOrActivation);
        }
    }

    internal void Reset()
    {
        WidgetSettings.Write(Path.Combine(WidgetSettings.Folder, Preferences), "{}");
        saved.Clear();
    }

    static bool TryReadBounds(string value, out Rectangle position)
    {
        position = Rectangle.Empty;
        var parts = value.Split(',');
        if (parts.Length != 4 || !int.TryParse(parts[0], out int left) ||
            !int.TryParse(parts[1], out int top) || !int.TryParse(parts[2], out int width) ||
            !int.TryParse(parts[3], out int height))
            return false;
        position = new Rectangle(left, top, width, height);
        return CanRestore(position);
    }

    static bool CanRestore(Rectangle position) =>
        position.Left >= -32768 && position.Left <= 32768 && position.Top >= -32768 && position.Top <= 32768 &&
        position.Width >= 160 && position.Width <= 16384 && position.Height >= 120 && position.Height <= 16384;

    internal void Remember()
    {
        var changed = new Dictionary<string, object>();
        foreach (var role in tracked)
        {
            var (window, pid, created) = role.Value;
            if (!IsOwned(window, pid, created) || !IsWindowVisible(window) || IsIconic(window) || IsZoomed(window) ||
                !GetWindowRect(window, out var bounds)) continue;
            var position = bounds.Rectangle;
            if (!CanRestore(position)) continue;
            string value = FormattableString.Invariant($"{position.Left},{position.Top},{position.Width},{position.Height}");
            if (!saved.TryGetValue(role.Key, out var previous) || !Equals(previous, value)) changed[role.Key] = value;
        }
        if (changed.Count == 0) return;
        try
        {
            WidgetSettings.Save(changed, changed.Keys, Preferences);
            foreach (var item in changed) saved[item.Key] = item.Value;
        }
        catch (IOException) { }
        catch (UnauthorizedAccessException) { }
    }
}
