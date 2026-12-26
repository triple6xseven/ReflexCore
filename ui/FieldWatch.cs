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
                if (!ObservationWindows.Measure(window.Window, window.Pid, out var size) ||
                    Math.Abs(9L * size.Width - 16L * size.Height) > 48 || size.Width < 480 || size.Height < 270)
                {
                    end("Restore the selected window at 16∶9 and choose Watch window again.");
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
            try
            {
                // Capture buffers are borrowed only during this callback.
                int length = frame.Width * frame.Height * 4;
                if (source?.Length != length) source = new byte[length];
                Buffer.BlockCopy(pixels, 0, source, 0, length);
                var scan = await Task.Run(() =>
                {
                    var bytes = frame.Width == 960 && frame.Height == 540 ? source :
                        StrategySnapshot.Normalize(source, frame.Width, frame.Height, normalized ??= new byte[960 * 540 * 4]);
                    double ms = frame.AgeMilliseconds;
                    return ms > 500 ? null : reader.Read(bytes, wide, frame.Captured100ns, (int)(ms * 1000));
                });
                if (stopped || scan == null || !preview.Session.IsCurrentFrame(frame, 950)) return;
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
