using ReflexCore.Vision;
using System;
using System.ComponentModel;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Threading;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    FieldWatch fieldWatch;

    // One opt-in window, one native reader, one in-flight frame. This
    // observer has no controller, bridge, input token or history writer.
    sealed class FieldWatch : IDisposable
    {
        readonly StudioWindow studio;
        readonly VisionPreview preview;
        readonly StrategySnapshot.Reader reader;
        readonly Action<StrategySnapshot.Scan> report;
        readonly Action<string> end;
        readonly DispatcherTimer heartbeat;
        readonly DateTime started = DateTime.UtcNow;
        readonly bool wide;
        byte[] source, normalized;
        bool busy, stopped;
        VisionFrameInfo displayed;
        ObservationWindows.Size client;
        long layout;
        StrategyViewport viewport;
        bool unreadable, minimized;
        internal string SizeLabel
        {
            get
            {
                var area = viewport;
                string label = $"Window {client}";
                if (area == null) return label;
                if (area.FrameWidth != client.Width || area.FrameHeight != client.Height)
                    label += $" · capture {area.FrameWidth} × {area.FrameHeight}";
                if (area.Padded) label += $" · field {area.Width} × {area.Height}";
                return area.Width == 960 && area.Height == 540 ? label : label + " → 960 × 540";
            }
        }
        internal string Waiting => minimized
            ? "Paused · Restore the selected window to resume watching."
            : client.Width != 0 && !StrategyViewport.CanContain(client.Width, client.Height)
            ? $"Paused at {client} · Show a landscape window at least 480 × 270. Watching resumes automatically."
            : unreadable ? $"Paused at {client} · Waiting for a 16∶9 field or matching black bars on both sides."
            : "Watching locally · Waiting for a fresh frame…";

        internal FieldWatch(StudioWindow studio, VisionWindowSource window, bool wide,
            Action<StrategySnapshot.Scan> report, Action<string> end)
        {
            this.studio = studio;
            this.wide = wide;
            this.report = report;
            this.end = end;
            reader = new StrategySnapshot.Reader(studio.projectRoot);
            try
            {
                preview = new VisionPreview(studio.projectRoot, window, 3, 960, 500,
                    studio.Dispatcher, Tick, Read, studio.CaptureLight, renderImage: false);
                heartbeat = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(250) };
                heartbeat.Tick += (_, _) => Tick();
                heartbeat.Start();
            }
            catch { preview?.Dispose(); reader.Dispose(); throw; }
        }

        void ResetView(ObservationWindows.Size size, bool paused)
        {
            layout++;
            client = size;
            minimized = paused;
            viewport = null;
            unreadable = false;
            displayed = null;
            report(null);
        }

        void Tick()
        {
            if (stopped) return;
            if (studio.active != GameXPage || !studio.IsVisible ||
                studio.WindowState == WindowState.Minimized || studio.control != null)
            {
                end("Stopped watching the field.");
                return;
            }
            preview.Refresh(started, () =>
            {
                var window = preview.Source;
                if (!ObservationWindows.Measure(window.Window, window.Pid, out var size))
                {
                    if (ObservationWindows.Minimized(window.Window, window.Pid))
                    {
                        if (!minimized)
                        {
                            preview.Clear();
                            ResetView(default, true);
                        }
                        return;
                    }
                    end("Selected window unavailable. Choose Watch window again.");
                    return;
                }
                if (minimized || size.Width != client.Width || size.Height != client.Height || size.Dpi != client.Dpi)
                    ResetView(size, false);
                // During a drag, clear the old map and wait for a valid
                // client crop. No manual restart or window adjustment.
                if (!StrategyViewport.CanContain(size.Width, size.Height))
                {
                    preview.Clear();
                    return;
                }
                preview.Present(size.Width, size.Height);
                if (displayed != null && !preview.Session.IsCurrentFrame(displayed, 1250))
                {
                    displayed = null;
                    report(null);
                }
            }, (reason, _) => end(reason));
        }

        internal static bool Expected(Exception ex) =>
            ex is IOException or InvalidDataException or UnauthorizedAccessException or
                ArgumentException or InvalidOperationException or NotSupportedException or
                FormatException or Win32Exception or COMException or System.Security.SecurityException;

        async void Read(VisionFrameInfo frame, byte[] pixels)
        {
            if (stopped || busy) return;
            busy = true;
            long capturedLayout = layout;
            try
            {
                var area = StrategyViewport.Resolve(pixels, frame.Width, frame.Height, viewport);
                if (area == null)
                {
                    if (!unreadable)
                    {
                        unreadable = true;
                        viewport = null;
                        displayed = null;
                        report(null);
                    }
                    return;
                }
                unreadable = false;
                if (viewport != null && viewport != area)
                {
                    displayed = null;
                    report(null);
                }
                viewport = area;
                // Capture buffers are borrowed only during this callback.
                int length = frame.Width * frame.Height * 4;
                if (source?.Length != length) source = new byte[length];
                Buffer.BlockCopy(pixels, 0, source, 0, length);
                var scan = await Task.Run(() =>
                {
                    var bytes = source;
                    if (area.Padded || frame.Width != 960 || frame.Height != 540)
                    {
                        bytes = normalized ??= new byte[960 * 540 * 4];
                        area.Normalize(source, bytes);
                    }
                    double ms = frame.AgeMilliseconds;
                    return ms > 500 ? null : reader.Read(bytes, wide, frame.Captured100ns, (int)(ms * 1000));
                });
                if (stopped || scan == null || capturedLayout != layout || !preview.Session.IsCurrentFrame(frame, 950)) return;
                displayed = frame;
                report(scan);
                if (scan.seq >= 1799) end("Watch session complete. Choose Watch window to start again.");
            }
            catch (Exception ex) when (Expected(ex))
            {
                if (!stopped) end("Field reader stopped. Check the window size and installed reader.");
            }
            finally
            {
                busy = false;
                if (stopped) reader.Dispose();
            }
        }

        public void Dispose()
        {
            if (stopped) return;
            stopped = true;
            heartbeat.Stop();
            reader.Cancel();
            preview.Dispose();
            if (!busy) reader.Dispose();
        }
    }
}
