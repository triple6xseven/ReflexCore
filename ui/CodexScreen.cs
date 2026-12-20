using ReflexCore.Vision;
using System;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Threading.Tasks;

namespace ReflexCore.Studio;

// A single foreground observation. No global keyboard hook, clipboard access,
// browser storage, Codex config, conversation search or background screen reads.
internal static class CodexScreen
{
    [StructLayout(LayoutKind.Sequential)] struct Area { public int Left, Top, Right, Bottom; }
    delegate bool Visit(IntPtr hwnd, IntPtr context);
    [DllImport("user32.dll")] internal static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out int id);
    [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr hwnd);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr hwnd, out Area rect);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr hwnd, ref Point point);
    [DllImport("user32.dll")] static extern bool EnumWindows(Visit visitor, IntPtr ignored);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hwnd, out Area rect);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool IsIconic(IntPtr hwnd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr hwnd, StringBuilder title, int size);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr hwnd, uint flag, out int value, uint size);

    internal static string App(IntPtr hwnd)
    {
        if (hwnd == IntPtr.Zero || GetWindowThreadProcessId(hwnd, out int id) == 0) return "";
        try
        {
            using var process = Process.GetProcessById(id);
            return process.ProcessName.ToLowerInvariant();
        }
        catch (Exception ex) when (ex is ArgumentException or InvalidOperationException or System.ComponentModel.Win32Exception)
        { return ""; }
    }

    internal static bool NoteInFront(IntPtr hwnd)
    {
        var title = new StringBuilder(160);
        if (GetWindowText(hwnd, title, title.Capacity) <= 0) return false;
        string value = title.ToString();
        return value.Equals("ladno.txt", StringComparison.OrdinalIgnoreCase) ||
               value.StartsWith("ladno.txt - ", StringComparison.OrdinalIgnoreCase);
    }

    internal static bool StillSelected(IntPtr hwnd, int pid) =>
        GetForegroundWindow() == hwnd && GetWindowThreadProcessId(hwnd, out int id) != 0 && id == pid &&
        IsWindowVisible(hwnd) && !IsIconic(hwnd);

    // Refuse the whole observation when another visible top-level window
    // covers the relevant region. Leave the user's focus and mouse in place.
    static bool Clear(IntPtr hwnd, Rectangle region)
    {
        bool reached = false;
        EnumWindows((other, _) =>
        {
            if (other == hwnd) { reached = true; return false; }
            if (!IsWindowVisible(other) || IsIconic(other) || !GetWindowRect(other, out var r)) return true;
            if (!region.IntersectsWith(Rectangle.FromLTRB(r.Left, r.Top, r.Right, r.Bottom))) return true;
            return DwmGetWindowAttribute(other, 14, out int cloaked, 4) == 0 && cloaked != 0;
        }, IntPtr.Zero);
        return reached;
    }

    static Rectangle Locate(IntPtr hwnd, int pid, bool footer)
    {
        if (!StillSelected(hwnd, pid) || !GetClientRect(hwnd, out var r)) throw new OperationCanceledException();
        double scale = GetDpiForWindow(hwnd) / 96d;
        if (scale < 1 || scale > 3) throw new InvalidDataException();
        int w = (int)Math.Round((footer ? 204 : CodexUsage.Width) * scale);
        int h = (int)Math.Round((footer ? 44 : CodexUsage.Height) * scale);
        var origin = new Point(0, r.Bottom - h);
        if (w > r.Right || h > r.Bottom || !ClientToScreen(hwnd, ref origin)) throw new InvalidDataException();
        var area = new Rectangle(origin.X, origin.Y, w, h);
        if (!System.Windows.Forms.Screen.FromRectangle(area).Bounds.Contains(area) || !Clear(hwnd, area))
            throw new InvalidOperationException("Make the usage menu fully visible.");
        return area;
    }

    static byte[] Capture(IntPtr hwnd, int pid, out Rectangle bounds, bool footer = false)
    {
        IntPtr previous = SetThreadDpiAwarenessContext(new IntPtr(-4));
        try
        {
            bounds = Locate(hwnd, pid, footer);
            using var display = new Bitmap(bounds.Width, bounds.Height, PixelFormat.Format32bppArgb);
            using (var g = Graphics.FromImage(display))
                g.CopyFromScreen(bounds.Location, Point.Empty, bounds.Size, CopyPixelOperation.SourceCopy);
            if (Locate(hwnd, pid, footer) != bounds) throw new OperationCanceledException();
            var size = new Size(CodexUsage.Width, CodexUsage.Height);
            using var tile = new Bitmap(size.Width, size.Height, PixelFormat.Format32bppArgb);
            using (var g = Graphics.FromImage(tile))
            {
                g.InterpolationMode = System.Drawing.Drawing2D.InterpolationMode.HighQualityBilinear;
                var target = footer ? new Rectangle(0, size.Height - 44, 204, 44) : new Rectangle(Point.Empty, size);
                if (display.Size == target.Size) g.DrawImageUnscaled(display, target.Location);
                else g.DrawImage(display, target);
            }
            var data = tile.LockBits(new Rectangle(Point.Empty, size), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
            try
            {
                if (data.Stride != size.Width * 4) throw new InvalidDataException();
                var raw = new byte[data.Stride * size.Height];
                Marshal.Copy(data.Scan0, raw, 0, raw.Length);
                return raw;
            }
            finally { tile.UnlockBits(data); }
        }
        finally { if (previous != IntPtr.Zero) SetThreadDpiAwarenessContext(previous); }
    }

    static bool SameRegions(byte[] a, byte[] b)
    {
        var first = CodexUsage.Tile(a, 0);
        var last = CodexUsage.Tile(b, 0);
        for (int i = 0; i < first.Length; i += 4)
            if (Math.Abs(first[i] - last[i]) > 12) return false;
        return true;
    }

    internal static int SelectedOwner(IntPtr window)
    {
        if (App(window) is not ("codex" or "chatgpt") || GetWindowThreadProcessId(window, out int pid) == 0 ||
            !StillSelected(window, pid)) throw new OperationCanceledException();
        return pid;
    }

    // A readable name is a display hint only. The usage reply supplies the account key.
    // In direct mode the menu and chat area never enter the label reader.
    internal static async Task<string> FooterAsync(string root, IntPtr window, CancellationToken token)
    {
        int pid = SelectedOwner(window);
        try
        {
            token.ThrowIfCancellationRequested();
            long stamp = VisionFrameInfo.Now100ns();
            var first = Capture(window, pid, out var area, true);
            var pair = await CodexUsage.RecognizeAsync(root, first, stamp, false, token, true).ConfigureAwait(false);
            if (pair.Length != 2 || pair[0].Profile == null ||
                !string.Equals(pair[0].Profile, pair[1].Profile, StringComparison.OrdinalIgnoreCase)) return null;
            var last = Capture(window, pid, out var checkedArea, true);
            return checkedArea == area && SameRegions(first, last) ? pair[0].Profile : null;
        }
        catch (Exception ex) when (ex is InvalidOperationException or TimeoutException or InvalidDataException or
            IOException or ExternalException) { return null; }
    }

    internal static async Task<CodexLimit> ReadAsync(string root, IntPtr window, CancellationToken token)
    {
        token.ThrowIfCancellationRequested();
        int pid = SelectedOwner(window);
        using var owner = Process.GetProcessById(pid);
        var started = owner.StartTime;
        Rectangle? area = null;
        bool Current() => !owner.HasExited && owner.StartTime == started && StillSelected(window, pid);
        (byte[], DateTimeOffset, long) Observe()
        {
            if (!Current()) throw new OperationCanceledException();
            var seen = DateTimeOffset.Now;
            long stamp = VisionFrameInfo.Now100ns();
            var pixels = Capture(window, pid, out var bounds);
            if (area.HasValue && area.Value != bounds) throw new OperationCanceledException();
            area = bounds;
            return (pixels, seen, stamp);
        }
        return await ReadStableAsync(root, Observe, Current, token).ConfigureAwait(false);
    }

    // Only the foreground adapter supplies observations. Discard both OCR passes
    // on expiry. A later frame may corroborate visibility, never extend the old stamp.
    internal static async Task<CodexLimit> ReadStableAsync(string root,
        Func<(byte[] Pixels, DateTimeOffset Seen, long Stamp)> observe, Func<bool> current, CancellationToken token)
    {
        token.ThrowIfCancellationRequested();
        var first = observe();
        var frame = first;
        for (int attempt = 0; ; attempt++)
        {
            CodexUsage.Pass[] normal, contrast;
            try
            {
                normal = await CodexUsage.RecognizeAsync(root, frame.Pixels, frame.Stamp, false, token).ConfigureAwait(false);
                if (normal.Length != 2 || normal[0].Profile == null ||
                    !string.Equals(normal[0].Profile, normal[1].Profile, StringComparison.OrdinalIgnoreCase)) return null;
                if (!current()) throw new OperationCanceledException();
                contrast = await CodexUsage.RecognizeAsync(root, frame.Pixels, frame.Stamp, true, token).ConfigureAwait(false);
            }
            catch (CodexUsage.ExpiredFrameException) when (attempt == 0)
            {
                token.ThrowIfCancellationRequested();
                if (!current()) throw new OperationCanceledException();
                frame = observe();
                if (frame.Stamp <= first.Stamp || !SameRegions(first.Pixels, frame.Pixels))
                    throw new OperationCanceledException();
                continue;
            }

            var result = CodexUsage.Agree(normal.Concat(contrast).ToArray(), frame.Seen);
            if (result == null) return null;
            token.ThrowIfCancellationRequested();
            var latest = observe();
            if (!SameRegions(first.Pixels, latest.Pixels) || !SameRegions(frame.Pixels, latest.Pixels) ||
                VisionFrameInfo.Now100ns() - frame.Stamp > 10000000 || !current()) throw new OperationCanceledException();
            return result;
        }
    }
}
