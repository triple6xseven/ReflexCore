using ReflexCore.Vision;
using System;
using System.Diagnostics;
using System.IO;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;

namespace ReflexCore.Studio
{
    // One owner per explicitly selected window. Never share a live feed,
    // a queued wake-up, or a bitmap between two operator sessions.
    internal sealed partial class VisionPreview : IDisposable
    {
        private readonly VisionFrameDispatch delivery;
        private readonly Action<VisionFrameInfo, byte[]> observe, copy;
        private readonly Func<VisionWindowSource, IDisposable> indicator;
        private IDisposable light;
        private VisionFrameInfo litFrame;
        private readonly double lifetime;
        private readonly bool renderImage;
        private readonly int widthLimit;
        private readonly string root;
        private long nextStop;
        private int clientWidth, clientHeight;
        private bool measured;

        internal readonly VisionWindowSource Source;
        internal readonly VisionFrameSession Session;
        internal VisionFrameInfo Frame { get; private set; }
        internal WriteableBitmap Image { get; private set; }
        internal long Sequence { get; private set; }
        internal long Superseded { get; private set; }

        internal VisionPreview(string project, VisionWindowSource source, int fps, int width,
            double maximumAgeMs, Dispatcher ui, Action update, Action<VisionFrameInfo, byte[]> onFrame,
            Func<VisionWindowSource, IDisposable> indicator = null, bool renderImage = true)
        {
            ui.VerifyAccess();
            root = project;
            Source = source;
            lifetime = maximumAgeMs;
            widthLimit = width;
            this.indicator = indicator;
            this.renderImage = renderImage;
            observe = onFrame;
            copy = CopyFrame;
            Session = new VisionFrameSession(project, source, fps, width);
            try { delivery = new VisionFrameDispatch(Session, ui, update); }
            catch { Session.Dispose(); throw; }
        }

        internal void Schedule() { delivery.Schedule(); }

        internal static bool GlobalStop(string project, DateTime since)
        {
            return File.GetLastWriteTimeUtc(Path.Combine(project, "data", "bridge", "global-stop.signal")) >= since;
        }

        internal bool StopRequested(DateTime since)
        {
            long now = Stopwatch.GetTimestamp();
            if (now < nextStop) return false;
            nextStop = now + Stopwatch.Frequency / 4;
            return GlobalStop(root, since);
        }

        // Oracle supplies independently measured physical client dimensions.
        // The game preview uses the native client crop without an extra probe.
        internal bool Present(int? width = null, int? height = null)
        {
            measured = width.HasValue || height.HasValue;
            clientWidth = width.GetValueOrDefault();
            clientHeight = height.GetValueOrDefault();
            Session.WithPendingPreview(Sequence, copy);
            // The producer can reset while a consumer submits a detector job.
            if (Frame != null && Fits(Frame) && Frame.IsFresh(lifetime) && Session.CanPresent(Frame))
            {
                // A detached view mirrors this owner. Only a fresh presented
                // frame may start the light and it follows the source window.
                if (light == null && indicator != null) light = indicator(Source);
                if (light != null) litFrame = Frame;
                return true;
            }
            // An unchanged window can send only heartbeats. Drop the pixels
            // and keep a light only for the same, still healthy capture.
            Clear(true);
            return false;
        }

        private bool Fits(VisionFrameInfo data)
        {
            if (!measured) return true;
            return clientWidth > 0 && clientHeight > 0 && data.Width == Math.Min(clientWidth, widthLimit) &&
                data.Height == (long)clientHeight * data.Width / clientWidth;
        }

        private void CopyFrame(VisionFrameInfo data, byte[] buffer)
        {
            if (!Fits(data) || !data.IsFresh(lifetime)) return;
            bool same = Frame != null && Frame.Generation == data.Generation;
            // Field lab draws only numeric results. It does not need a full
            // WPF surface or GPU upload for the camera image.
            WriteableBitmap target = null;
            if (renderImage)
            {
                target = same ? Image : new WriteableBitmap(data.Width, data.Height, 96, 96, PixelFormats.Bgra32, null);
                target.WritePixels(new Int32Rect(0, 0, data.Width, data.Height), buffer, data.Stride, 0);
            }
            if (!Session.IsCurrentFrame(data, lifetime)) { Clear(); return; }
            if (same) Superseded += data.Sequence - Sequence - 1;
            Sequence = data.Sequence;
            Image = target;
            Frame = data;
            // Only a synchronous borrower can inspect these pixels.
            observe(data, buffer);
        }

        internal void Clear(bool allowIdle = false)
        {
            // Keep the high-water mark. A cleared frame cannot be offered twice.
            Image = null;
            Frame = null;
            if (allowIdle && litFrame != null && Fits(litFrame) && Session.CanPresent(litFrame)) return;
            if (light != null) light.Dispose();
            light = null;
            litFrame = null;
        }

        public void Dispose()
        {
            delivery.Dispose();
            Session.Dispose();
            Clear();
        }
    }
}
