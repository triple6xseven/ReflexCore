using ReflexCore.Vision;
using System;
using System.Threading;
using System.Windows.Threading;

namespace ReflexCore.Studio
{
    // One queued UI update per capture, regardless of the producer's rate.
    // The timer still handles Stop, missing heartbeats and detector expiry
    // when the source has no new pixels. Only the UI thread borrows pixels.
    internal sealed class VisionFrameDispatch : IDisposable
    {
        private readonly VisionFrameSession session;
        private readonly Dispatcher dispatcher;
        private readonly DispatcherTimer timer;
        private readonly Action deliver;
        private readonly Action scheduled;
        private int queued;
        private volatile bool stopped;

        internal VisionFrameDispatch(VisionFrameSession source, Dispatcher ui, Action update)
        {
            ui.VerifyAccess();
            dispatcher = ui;
            session = source;
            deliver = update;
            scheduled = DeliverLatest;
            timer = new DispatcherTimer(DispatcherPriority.Background, ui) {
                Interval = TimeSpan.FromMilliseconds(100)
            };
            timer.Tick += Tick;
            session.PreviewReady += Schedule;
            timer.Start();
            Schedule();
        }

        // A completed recognition can wake this same bounded delivery slot.
        // No worker owns a reference to pixels or makes a presentation decision.
        internal void Schedule()
        {
            if (stopped || dispatcher.HasShutdownStarted || Interlocked.Exchange(ref queued, 1) != 0) return;
            dispatcher.BeginInvoke(DispatcherPriority.Background, scheduled);
        }

        private void DeliverLatest()
        {
            Interlocked.Exchange(ref queued, 0);
            if (!stopped) deliver();
        }

        private void Tick(object sender, EventArgs e)
        {
            if (!stopped && Volatile.Read(ref queued) == 0) deliver();
        }

        public void Dispose()
        {
            dispatcher.VerifyAccess();
            if (stopped) return;
            stopped = true;
            session.PreviewReady -= Schedule;
            timer.Stop();
            timer.Tick -= Tick;
        }
    }
}
