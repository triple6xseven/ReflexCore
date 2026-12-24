using ReflexCore.Vision;
using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Threading;
using System.Threading.Tasks;

namespace ReflexCore.Studio;

// A foreground handoff is never a grant. Both agents pin a source first.
internal static class ControlWindow
{
    internal static bool Current(VisionWindowSource source)
    {
        if (source == null || !ObservationWindows.Measure(source.Window, source.Pid, out _)) return false;
        try
        {
            using var process = Process.GetProcessById(source.Pid);
            return process.StartTime.ToUniversalTime().ToFileTimeUtc() == source.CreationFileTime &&
                process.MainWindowHandle == source.Window;
        }
        catch (Exception ex) when (ex is InvalidOperationException or ArgumentException or
                                       System.ComponentModel.Win32Exception) { return false; }
    }

    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();

    [StructLayout(LayoutKind.Sequential)]
    struct InputStamp { public uint Size, Last; }

    [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref InputStamp stamp);

    internal static uint InputMark()
    {
        var stamp = new InputStamp { Size = (uint)Marshal.SizeOf<InputStamp>() };
        if (!GetLastInputInfo(ref stamp)) throw new InvalidOperationException();
        return stamp.Last;
    }

    internal static async Task<bool> Focus(VisionWindowSource source, uint mark, CancellationToken cancel)
    {
        cancel.ThrowIfCancellationRequested();
        if (InputMark() != mark || !ObservationWindows.Measure(source.Window, source.Pid, out _)) return false;
        using var process = Process.GetProcessById(source.Pid);
        if (process.StartTime.ToUniversalTime().ToFileTimeUtc() != source.CreationFileTime ||
            process.MainWindowHandle != source.Window || InputMark() != mark) return false;
        // A foreground request can complete asynchronously. Request it once,
        // then observe. Never steal the window back or reset the input mark.
        if (GetForegroundWindow() != source.Window) SetForegroundWindow(source.Window);
        var clock = Stopwatch.StartNew();
        while (clock.ElapsedMilliseconds < 480)
        {
            cancel.ThrowIfCancellationRequested();
            if (InputMark() != mark || process.HasExited) return false;
            if (GetForegroundWindow() == source.Window)
                return ObservationWindows.Measure(source.Window, source.Pid, out _);
            await Task.Delay(30, cancel);
        }
        return false;
    }

    [DllImport("user32.dll")] static extern short GetAsyncKeyState(int key);
    internal static bool Escape => GetAsyncKeyState(0x1B) < 0;
    internal static bool Foreground(VisionWindowSource source) => GetForegroundWindow() == source.Window;
}
