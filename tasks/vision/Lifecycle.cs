using System;
using System.Diagnostics;
using System.IO;
using System.Threading;
using System.Windows.Forms;
using System.Windows.Threading;
using ReflexCore.Studio;
using ReflexCore.Vision;

public static class Lifecycle
{
    static void Check(bool success, string stage)
    {
        if (!success) throw new InvalidDataException(stage);
    }

    static void Wait(Func<bool> done, string message)
    {
        Check(SpinWait.SpinUntil(done, 3500), message);
    }

    static void Wire(string root, VisionWindowSource source, string mode, ref VisionFrameInfo previous)
    {
        string key = @"Local\ReflexVisionTest_" + Guid.NewGuid().ToString("N");
        Environment.SetEnvironmentVariable("RV_NEXT", key);
        Environment.SetEnvironmentVariable("RV_TEST", mode);
        using (var step = new EventWaitHandle(false, EventResetMode.AutoReset, key))
        using (var capture = new VisionFrameSession(root, source, 60))
        {
            step.Set();
            Wait(() => capture.State == VisionCaptureState.Live, "First frame " + mode);
            VisionFrameInfo first = null;
            Check(capture.WithLatest(0, (frame, bytes) =>
            {
                Check(bytes[0] == 1 && bytes[bytes.Length-1] == 1, "First pixels");
                first = frame;
            }), mode);
            Check(capture.IsCurrentFrame(first, 2000), "Expected current frame");
            Check(!capture.CanPresent(previous), "Frame crossed session boundary");
            previous = first;

            if (mode == "borrow")
            {
                Check(capture.WithLatest(0, (frame, bytes) =>
                {
                    Check(!capture.WithLatest(0, (later, pixels) => {}), "Reentrant borrower");
                    for (int i = 2; i <= 5; i++)
                    {
                        step.Set();
                        Wait(() => capture.Generation == i, "Reader blocked by borrower");
                        Check(bytes[0] == 1 && bytes[bytes.Length-1] == 1, "Borrowed pixels changed");
                    }
                    Check(!capture.CanPresent(frame), "Borrow crossed generation");
                }), "Borrow missing");
                bool threw = false;
                try { capture.WithLatest(1, (frame, bytes) => { throw new ArgumentException(); }); }
                catch (ArgumentException) { threw = true; }
                Check(threw && capture.WithLatest(1, (f, p) => Check(f.Sequence == 5 && p[0] == 5, "Latest pixels")), "Borrow was not released");
                Check(capture.WithLatest(1, (f,p) =>
                {
                    capture.Dispose();
                    Check(capture.RetainedPixelBytes == 0 && p[0] == 5 && p[p.Length-1] == 5,
                        "Stop kept slot references or modified the caller's borrow");
                }), "Stop during borrow missing");
                Check(!capture.CanPresent(first) && capture.State == VisionCaptureState.Stopped &&
                    capture.RetainedPixelBytes == 0, "Stopped frame or retained storage");
                return;
            }

            step.Set();
            if (mode == "heartbeat")
            {
                Wait(() => capture.State == VisionCaptureState.NoNewFrame, mode);
                Wait(() => first.AgeMilliseconds > 700, "Clock");
                Check(capture.CanPresent(first) && !capture.IsCurrentFrame(first, 700), "Static image or age");
                Check(!capture.WithLatest(0, (f, p) => {}), "Heartbeat became a new frame");
                Wait(() => capture.State == VisionCaptureState.Unresponsive, "Missing heartbeat");
                Check(!capture.CanPresent(first), "Stalled helper treated as static content");
                return;
            }
            if (mode == "reset")
            {
                Wait(() => capture.State == VisionCaptureState.DeviceReset, mode);
                Check(!capture.CanPresent(first) && capture.RetainedPixelBytes == 0, "Stale reset frame or retained storage");
                step.Set();
                Wait(() => capture.WithLatest(1, (f, p) => Check(f.Generation == 2 && p[0] == 3, "Reset frame")), mode);
                Check(!capture.CanPresent(first), "Retired generation restored");
                return;
            }
            if (mode == "geometry-stall")
            {
                Wait(() => capture.State == VisionCaptureState.GeometryUnavailable, mode);
                Wait(() => capture.State == VisionCaptureState.Unresponsive, "Missing geometry heartbeat");
                Check(!capture.CanPresent(first), "Stale geometry");
                return;
            }
            var expected = mode == "lost" || mode == "clean-eof" || mode == "reset-eof" || mode == "geometry-eof"
                ? VisionCaptureState.SourceLost : VisionCaptureState.ProtocolError;
            Wait(() => capture.State == expected, mode);
            Check(!capture.CanPresent(first) && !capture.WithLatest(0, (f,p) => {}) &&
                capture.RetainedPixelBytes == 0, "Fault left usable or retained pixels");
        }
    }

    static void CheckIdleStorage(string root, VisionWindowSource source)
    {
        string key = @"Local\ReflexVisionTest_" + Guid.NewGuid().ToString("N");
        Environment.SetEnvironmentVariable("RV_NEXT", key);
        Environment.SetEnvironmentVariable("RV_TEST", "idle-storage");
        using (var step = new EventWaitHandle(false, EventResetMode.AutoReset, key))
        using (var capture = new VisionFrameSession(root, source, 60))
        {
            int packets = 0, wakes = 0;
            capture.FrameReady += () => Interlocked.Increment(ref packets);
            capture.PreviewReady += () => Interlocked.Increment(ref wakes);
            Action<int> send = index =>
            {
                step.Set();
                Wait(() => Volatile.Read(ref packets) == index, "Idle-storage packet " + index);
            };
            send(1); send(2);
            VisionFrameInfo displayed = null;
            int bytes = VisionFrameInfo.PixelBytes(160, 96);
            Check(capture.RetainedPixelBytes == 2 * bytes, "Warm ring");
            Check(capture.WithLatest(1, (f,p) => displayed = f), "Missing live frame");
            send(3);
            Check(capture.WithIdlePresentedFrame(displayed, 650, (f,p) =>
            {
                send(4);
                Check(p[0] == 2 && capture.RetainedPixelBytes == 2 * bytes, "Fresh idle evidence");
                Wait(() => displayed.AgeMilliseconds > 2000, "Age did not advance");
                send(5); send(6);
                Check(capture.RetainedPixelBytes == 0 && p[0] == 2 && p[p.Length-1] == 2,
                    "Retired storage kept or corrupted an in-flight borrow");
            }), "Fresh idle borrow missing");
            Check(Volatile.Read(ref wakes) == 3 && capture.CanPresent(displayed) &&
                !capture.WithPendingPreview(0, (f,p) => {}) &&
                !capture.WithIdlePresentedFrame(displayed, 60000, (f,p) => {}),
                "Repeated heartbeat woke preview or revived released pixels");
            send(7);
            Check(capture.RetainedPixelBytes == bytes && Volatile.Read(ref wakes) == 4 &&
                capture.WithLatest(2, (f,p) => Check(f.Sequence == 3 && p[0] == 7, "Wrong restored frame")),
                "New sequence failed to rebuild the ring");
            send(8);
            Check(!capture.CanPresent(displayed) && capture.RetainedPixelBytes == 32 * 16 * 4 &&
                Volatile.Read(ref wakes) == 5, "Previous geometry survived new live generation");
        }
    }

    static void CheckDispatch(string root, VisionWindowSource source)
    {
        string key = @"Local\ReflexVisionTest_" + Guid.NewGuid().ToString("N");
        Environment.SetEnvironmentVariable("RV_NEXT", key);
        Environment.SetEnvironmentVariable("RV_TEST", "dispatch");
        var ui = Dispatcher.CurrentDispatcher;
        using (var step = new EventWaitHandle(false, EventResetMode.AutoReset, key))
        using (var capture = new VisionFrameSession(root, source, 60))
        {
            int calls = 0;
            long seen = 0;
            Action draw = () =>
            {
                ui.VerifyAccess();
                calls++;
                capture.WithLatest(seen, (frame, pixels) =>
                {
                    seen = frame.Sequence;
                    Check(pixels[0] == seen && capture.CanPresent(frame), "Dispatched frame");
                });
            };
            // Do not pump the UI while the producer laps it. Releasing an
            // earlier subscription must also invalidate its queued callback.
            using (new VisionFrameDispatch(capture, ui, () => { calls += 100; })) {}
            using (var subscription = new VisionFrameDispatch(capture, ui, draw))
            {
                int published = 0;
                capture.FrameReady += () => Interlocked.Increment(ref published);
                for (int i = 1; i <= 4; ++i)
                {
                    step.Set();
                    Wait(() => Volatile.Read(ref published) == i, "Producer waiting for UI");
                }
                ui.Invoke(DispatcherPriority.Background, new Action(() => {}));
                Check(calls == 1 && seen == 4, "Expected one coalesced latest frame");
                // Recognition may finish after the last repaint. It shares
                // the capture wake-up and cannot invent another frame.
                var producer = new Thread(() =>
                {
                    subscription.Schedule();
                    subscription.Schedule();
                });
                producer.Start();
                Check(producer.Join(2500), "Recognition waited for presentation");
                ui.Invoke(DispatcherPriority.Background, new Action(() => {}));
                Check(calls == 2 && seen == 4, "Recognition wake lost or duplicated");
                step.Set();
                Wait(() => Volatile.Read(ref published) == 5, "Post-drain notification");
                var run = new DispatcherFrame();
                ui.BeginInvoke(DispatcherPriority.ApplicationIdle, new Action(() => run.Continue = false));
                Dispatcher.PushFrame(run);
                Check(seen == 5, "Subsequent frame lost");
                step.Set();
                Wait(() => Volatile.Read(ref published) == 6, "Dispose with an update queued");
                subscription.Schedule();
            }
            ui.Invoke(DispatcherPriority.ApplicationIdle, new Action(() => {}));
            Check(seen == 5, "Callback ran after disposal");
        }
    }

    static void CheckPreview(string root, VisionWindowSource source)
    {
        Check(source.SameWindow(VisionFrameSession.Bind(source.Pid, source.Window, "New label")) &&
            !source.SameWindow(new VisionWindowSource(source.Pid, source.Window, source.CreationFileTime + 1, "Test")) &&
            !source.SameWindow(new VisionWindowSource(source.Pid, IntPtr.Zero, source.CreationFileTime, "Test")),
            "Source identity");

        string key = @"Local\ReflexVisionTest_" + Guid.NewGuid().ToString("N");
        Environment.SetEnvironmentVariable("RV_NEXT", key);
        Environment.SetEnvironmentVariable("RV_TEST", "preview");
        var ui = Dispatcher.CurrentDispatcher;
        int published = 0, observed = 0, callbacks = 0;
        using (var step = new EventWaitHandle(false, EventResetMode.AutoReset, key))
        {
            Action<int> send = i =>
            {
                step.Set();
                Wait(() => Volatile.Read(ref published) == i, "Preview frame " + i);
            };
            // A stream exposes disposal through CanRead without creating UI.
            MemoryStream light = null;
            int starts = 0;
            var preview = new VisionPreview(root, source, 60, 160, 2000, ui, () => callbacks++, (data, pixels) =>
            {
                Check(data.Sequence == pixels[0], "Borrowed pixels");
                observed++;
                if (data.Sequence == 5) send(6); // Reset before the observer returns.
            }, window =>
            {
                Check(source.SameWindow(window) && (light == null || !light.CanRead), "Duplicate or unbound light");
                starts++;
                return light = new MemoryStream();
            });
            using (preview)
            {
                preview.Session.FrameReady += () => Interlocked.Increment(ref published);
                send(1);
                Check(!preview.Present(0, 0) && !preview.Present(320, 190) && observed == 0 &&
                    preview.Image == null && preview.Sequence == 0 && starts == 0, "Invalid client was observed");
                Check(preview.Present(320, 192) && observed == 1, "Measured preview");
                var original = preview.Image;
                Check(preview.Present() && observed == 1 && starts == 1 && light.CanRead, "Duplicate observer");
                send(2);
                send(3);
                Check(preview.Present() && preview.Image == original && preview.Sequence == 3 &&
                    preview.Superseded == 1 && observed == 2, "Same generation reuse");
                byte[] sample = new byte[4];
                preview.Image.CopyPixels(new System.Windows.Int32Rect(0, 0, 1, 1), sample, 4, 0);
                Check(sample[0] == 3, "Latest pixel was not displayed");
                send(4);
                Check(preview.Present() && preview.Image != original && preview.Frame.Generation == 2,
                    "Old bitmap survived reset");
                send(5);
                Check(!preview.Present() && preview.Image == null && preview.Frame == null && !light.CanRead,
                    "Stale observer or light published");
                Check(preview.Present() && preview.Frame.Sequence == 6 && observed == 5 &&
                    starts == 2 && light.CanRead, "Post-reset recovery");
                Check(!preview.Present(100, 100) && !preview.Present() && observed == 5,
                    "Old frame offered twice after resize");
            }
            preview.Schedule();
            ui.Invoke(DispatcherPriority.ApplicationIdle, new Action(() => {}));
            Check(callbacks == 0 && preview.Frame == null && preview.Image == null &&
                preview.Session.State == VisionCaptureState.Stopped && !light.CanRead, "Disposed callback or session");
        }
    }

    static void CheckDelayedPreview(string root, VisionWindowSource source, bool expired)
    {
        string key = @"Local\ReflexVisionTest_" + Guid.NewGuid().ToString("N");
        Environment.SetEnvironmentVariable("RV_NEXT", key);
        Environment.SetEnvironmentVariable("RV_TEST", expired ? "expired-preview" : "pending-preview");
        var ui = Dispatcher.CurrentDispatcher;
        int published = 0, observed = 0;
        VisionPreview view = null;
        MemoryStream light = null;
        using (var step = new EventWaitHandle(false, EventResetMode.AutoReset, key))
        using (view = new VisionPreview(root, source, 60, 160, 650, ui,
            () => view.Present(320, 192), (data, pixels) =>
            {
                Check(data.Sequence == 1 && data.Generation == 1 && pixels[0] == 1, "Wrong pending pixels");
                observed++;
            }, window => light = new MemoryStream()))
        {
            view.Session.FrameReady += () => Interlocked.Increment(ref published);
            Action<int> send = index =>
            {
                step.Set();
                Wait(() => Volatile.Read(ref published) == index, "Delayed preview packet " + index);
            };
            // Hold the dispatcher until the heartbeat has overtaken the first image.
            send(1);
            send(2);
            Check(view.Session.State == VisionCaptureState.NoNewFrame && observed == 0 &&
                !view.Session.WithLatest(0, (f, p) => { }), "Heartbeat entered live-only path");
            ui.Invoke(DispatcherPriority.ApplicationIdle, new Action(() => { }));
            if (expired)
            {
                Check(view.Image == null && view.Sequence == 0 && observed == 0 && light == null,
                    "Heartbeat revived an old frame or started a light");
                return;
            }
            Check(view.Image != null && view.Sequence == 1 && observed == 1, "Unseen frame skipped");
            var firstLight = light;
            Wait(() => !view.Frame.IsFresh(650), "Idle frame deadline");
            Check(!view.Present() && view.Image == null && view.Frame == null && observed == 1,
                "Heartbeat repeated a consumed frame");
            Check(!view.Present() && firstLight != null && firstLight == light && light.CanRead,
                "Idle capture lost or replaced its light");
            send(3);
            send(4);
            Check(!view.Present() && view.Frame == null && observed == 1 && !firstLight.CanRead,
                "Reset kept a pending frame or light");
        }
    }

    static void CheckIdleCorroboration(string root, VisionWindowSource source)
    {
        string key = @"Local\ReflexVisionTest_" + Guid.NewGuid().ToString("N");
        Environment.SetEnvironmentVariable("RV_NEXT", key);
        Environment.SetEnvironmentVariable("RV_TEST", "idle-ocr");
        const int limit = 650;
        using (var step = new EventWaitHandle(false, EventResetMode.AutoReset, key))
        using (var view = new VisionPreview(root, source, 60, 160, limit, Dispatcher.CurrentDispatcher,
            () => {}, (data, pixels) => {}))
        {
            int published = 0;
            view.Session.FrameReady += () => Interlocked.Increment(ref published);
            Action<int> send = index =>
            {
                step.Set();
                Wait(() => Volatile.Read(ref published) == index, "OCR corroboration packet " + index);
            };
            send(1);
            Check(view.Present(), "First image must be available to submit for OCR");
            var first = view.Frame;
            send(2);
            Check(view.Present() && view.Frame.Sequence == 2, "Second image must already be on display");
            var second = view.Frame;
            Action<VisionFrameInfo, byte[]> unexpected = (f, p) => Check(false, "Unexpected idle borrow");
            Check(!view.Session.WithIdlePresentedFrame(second, limit, unexpected), "Live path changed");

            send(3);
            Check(view.Session.State == VisionCaptureState.NoNewFrame, "Missing idle heartbeat");
            Check(!view.Session.WithLatest(0, unexpected), "Heartbeat entered live-only path");
            Check(!view.Session.WithIdlePresentedFrame(first, limit, unexpected), "Unshown pixels offered");
            var other = new VisionFrameInfo(second.Width, second.Height, second.Sequence,
                second.Generation, second.Captured100ns, new object());
            Check(!view.Session.WithIdlePresentedFrame(other, limit, unexpected), "Foreign capture accepted");

            int matched = 0;
            Check(view.Session.WithIdlePresentedFrame(second, limit, (f, pixels) =>
            {
                Check(f == second && first.CanVerifyOnNewer(f, limit), "Changed frame identity or deadline");
                Check(pixels[0] == 2 && pixels[1] == 0, "Corroboration did not use the shown pixels");
                ++matched;
            }) && matched == 1, "Fresh idle comparison unavailable");
            Check(!first.CanVerifyOnNewer(other, limit), "Cross-source comparison");
            var changed = new VisionFrameInfo(second.Width, second.Height, second.Sequence,
                second.Generation + 1, second.Captured100ns, second.Capture);
            var resized = new VisionFrameInfo(second.Width + 1, second.Height, second.Sequence,
                second.Generation, second.Captured100ns, second.Capture);
            var stale = new VisionFrameInfo(first.Width, first.Height, first.Sequence,
                first.Generation, first.Captured100ns - 10000000, first.Capture);
            Check(!first.CanVerifyOnNewer(changed, limit) && !first.CanVerifyOnNewer(resized, limit) &&
                !stale.CanVerifyOnNewer(second, limit), "Reset, size change or expiry did not invalidate OCR");
            Wait(() => !second.IsFresh(limit), "Idle frame deadline");
            Check(!view.Session.WithIdlePresentedFrame(second, limit, unexpected), "Heartbeat renewed shown frame");
            send(4);
            Check(!view.Session.WithIdlePresentedFrame(second, 2000, unexpected), "Reset restored shown frame");
        }
    }

    static void CheckOraclePacket()
    {
        var frame = new VisionFrameInfo(2, 1, 7, 3, 11);
        using (var stream = new MemoryStream())
        using (var writer = new BinaryWriter(stream))
        {
            frame.WriteLive(writer, new byte[] { 1, 2, 3, 4, 5, 6, 7, 8 });
            var packet = stream.ToArray();
            Check(packet.Length == 48 && BitConverter.ToUInt32(packet, 0) == 0x31465652 &&
                BitConverter.ToInt32(packet, 4) == 0 && BitConverter.ToInt32(packet, 8) == 2 &&
                BitConverter.ToInt32(packet, 12) == 1 && BitConverter.ToInt64(packet, 16) == 3 &&
                BitConverter.ToInt64(packet, 24) == 7 && BitConverter.ToInt64(packet, 32) == 11 &&
                BitConverter.ToUInt64(packet, 40) == 0x0807060504030201UL, "Oracle live packet");
            Action<VisionFrameInfo, int> refuse = (info, length) =>
            {
                try { info.WriteLive(writer, new byte[length]); }
                catch (InvalidDataException)
                {
                    Check(stream.Length == 48, "Partial Oracle header");
                    return;
                }
                throw new InvalidDataException("Invalid Oracle frame accepted");
            };
            refuse(frame, 7);
            refuse(frame, 9);
            refuse(new VisionFrameInfo(1281, 1, 7, 3, 11), 1281 * 4);
            refuse(new VisionFrameInfo(1, 2161, 7, 3, 11), 2161 * 4);
            refuse(new VisionFrameInfo(2, 1, 0, 3, 11), 8);
            refuse(new VisionFrameInfo(2, 1, 7, -1, 11), 8);
            refuse(new VisionFrameInfo(2, 1, 7, 3, long.MaxValue), 8);
        }
    }

    public static void Run(string root)
    {
        SlotOwnership.Run();
        CheckOraclePacket();
        var modes = new[] { "borrow", "reset-eof", "geometry-eof", "geometry-stall", "heartbeat", "reset",
            "lost", "magic", "sequence", "generation", "time", "future", "size", "gap",
            "clean-eof", "prefix-eof", "header-eof", "pixels-eof" };
        using (var window = new Form())
        using (var self = Process.GetCurrentProcess())
        {
            var source = VisionFrameSession.Bind(self.Id, window.Handle, "Test");
            try
            {
                using (new VisionFrameSession(Path.Combine(root, "incomplete"), source, 60))
                    throw new InvalidDataException("A missing capture helper started a session");
            }
            catch (FileNotFoundException ex)
            {
                Check(ex.Message.Contains("Restore the complete ReflexCore installation"), "Capture recovery guidance");
            }
            VisionFrameInfo prior = null;
            foreach (string mode in modes) Wire(root, source, mode, ref prior);
            CheckIdleStorage(root, source);
            CheckDispatch(root, source);
            CheckPreview(root, source);
            CheckDelayedPreview(root, source, false);
            CheckDelayedPreview(root, source, true);
            CheckIdleCorroboration(root, source);
            Check(!new VisionFrameInfo(160, 96, 1, 1, PacketFixture.Now() + 10000000).IsFresh(2000), "Future date");
            Check(!new VisionFrameInfo(160, 96, 0, 1, PacketFixture.Now()).IsFresh(2000), "Missing sequence");
        }
    }

    static VisionFrameInfo Frame(int sequence)
    {
        return new VisionFrameInfo(320, 180, sequence, sequence, PacketFixture.Now());
    }

    public static void Held(string root, string mode)
    {
        Environment.SetEnvironmentVariable("RV_TEST", mode);
        using (var detector = new VisionPersonDetector(root, 10))
        {
            var pixels = new byte[320 * 180 * 4];
            Check(!detector.Submit(new VisionFrameInfo(320, 180, 1, 1, PacketFixture.Now() + 10000000), pixels), "Future submission");
            var first = Frame(1);
            Check(detector.Submit(first, pixels), "First request");
            var path = Path.Combine(root, "tools", "owned.pid");
            Wait(() => File.Exists(path) && new FileInfo(path).Length > 0, "Startup");
            using (var owner = Process.GetProcessById(Int32.Parse(File.ReadAllText(path))))
            {
                if (mode == "invalid")
                {
                    Wait(() => detector.Unavailable, "Invalid response not terminal");
                    Check(detector.State == VisionDetectorState.InvalidResponse && detector.Latest(1) == null && owner.WaitForExit(1500), "Invalid response became a negative result");
                    return;
                }
                if (mode == "once")
                {
                    // A held request and its retirement cannot keep the
                    // independent capture reader from publishing new frames.
                    string key = @"Local\ReflexVisionTest_" + Guid.NewGuid().ToString("N");
                    Environment.SetEnvironmentVariable("RV_NEXT", key);
                    using (var target = new Form())
                    using (var self = Process.GetCurrentProcess())
                    using (var step = new EventWaitHandle(false, EventResetMode.AutoReset, key))
                    using (var stream = new VisionFrameSession(Path.GetDirectoryName(root),
                        VisionFrameSession.Bind(self.Id, target.Handle, "Independent"), 60))
                    {
                        step.Set();
                        Wait(() => stream.Generation == 1, "Independent source did not start");
                        Check(owner.WaitForExit(6500), "Request not retired without UI polling");
                        step.Set();
                        Wait(() => stream.WithLatest(1, (f,p) => Check(f.Generation == 2, "Unrelated generation")),
                            "Detector timeout also retired capture");
                    }
                }
                else Check(owner.WaitForExit(6500), "Held request outlived its deadline without UI polling");
                Check(detector.State == VisionDetectorState.AwaitingFreshFrame && detector.Latest(1) == null && !detector.Submit(first, pixels), "Stale retry");
                File.Delete(path);
                Check(detector.Submit(Frame(2), pixels), "Fresh request after timeout");
                if (mode == "once")
                {
                    Wait(() => detector.Latest(2) != null, "Fresh recovery failed");
                    Check(detector.Latest(2).Boxes.Count == 1, "Recovery result");
                    Check(detector.Latest(3) == null && detector.Latest(2) == null, "Old result revived");
                }
                else
                {
                    Wait(() => File.Exists(path) && new FileInfo(path).Length > 0, "Retry");
                    using (var retry = Process.GetProcessById(Int32.Parse(File.ReadAllText(path))))
                        Check(retry.WaitForExit(6500), "Unbounded retry");
                    Check(detector.State == VisionDetectorState.RetryLimit && !detector.Submit(Frame(3), pixels), "Missing retry limit");
                }
            }
        }
    }
}

// Pure deterministic ownership witness, also called by the Windows lifecycle suite.
public static class SlotOwnership
{
    static void Check(bool success, string stage)
    {
        if (!success) throw new InvalidOperationException(stage);
    }

    static byte[] Send(VisionFrameSlots slots, int size, byte mark, ref int allocations)
    {
        byte[] buffer;
        int index = slots.Take(size, out buffer);
        if (buffer == null) { buffer = new byte[size]; allocations++; }
        for (int i = 0; i < size; i++) buffer[i] = mark;
        slots.Publish(index, buffer);
        return buffer;
    }

    public static void Run()
    {
        const int Large = 1280 * 2160 * 4;
        const int Small = 320 * 240 * 4;
        var slots = new VisionFrameSlots();
        int allocated = 0;
        var old = Send(slots, Large, 1, ref allocated);
        Check(Object.ReferenceEquals(old, slots.BorrowLatest()), "old frame borrow");
        var b = Send(slots, Small, 2, ref allocated);
        var c = Send(slots, Small, 3, ref allocated);
        Check(old[0] == 1 && old[old.Length-1] == 1, "borrowed pixels changed during resize");
        Check(slots.RetainedBytes == Large + 2 * Small && slots.HasBorrower, "three-slot bound");
        slots.Release();
        Check(slots.RetainedBytes == 2 * Small, "retired geometry retained");
        var next = Send(slots, Small, 4, ref allocated);
        Check(Object.ReferenceEquals(b, next) && allocated == 3, "matching spare was not reused");
        Check(c[0] == 3 && next[next.Length-1] == 4, "latest/spare alias");

        // Ordinary invalidation drops presentation ownership without dropping
        // the reusable pool, including when a borrow spans the invalidation.
        slots.BorrowLatest();
        slots.Invalidate();
        slots.Release();
        Send(slots, Small, 5, ref allocated);
        Check(allocated == 3 && slots.RetainedBytes <= 2 * Small, "same-size recovery allocated");

        // EOF/Stop releases every session reference. The callback still owns its bytes.
        var borrowed = slots.BorrowLatest();
        slots.Retire();
        Check(slots.RetainedBytes == 0 && slots.HasBorrower && borrowed[0] == 5 && borrowed[Small-1] == 5, "retire destroyed a borrower");
        slots.Release();
        Check(slots.RetainedBytes == 0 && !slots.HasBorrower, "retired slot retained");

        // Stop while a reader is filling a detached spare. No partial frame
        // remains in the session and no late publication can resurrect it.
        var stopped = new VisionFrameSlots();
        Send(stopped, Small, 6, ref allocated);
        Send(stopped, Small, 7, ref allocated);
        byte[] detached;
        int writing = stopped.Take(Small, out detached);
        Check(detached != null && stopped.RetainedBytes == Small, "write buffer was not detached");
        stopped.Retire();
        Check(stopped.RetainedBytes == 0, "stopped session retained idle buffer");
        bool rejected = false;
        try { stopped.Publish(writing, detached); }
        catch (InvalidOperationException) { rejected = true; }
        Check(rejected && stopped.RetainedBytes == 0, "late publish after retire");

        // Both independently owned arrays can be live at Stop. Neither the
        // active borrower nor the detached writer may return to the idle pool.
        var concurrent = new VisionFrameSlots();
        var pinned = Send(concurrent, Small, 8, ref allocated);
        concurrent.BorrowLatest();
        Send(concurrent, Small, 9, ref allocated);
        int pending = concurrent.Take(Small, out detached);
        if (detached == null) detached = new byte[Small];
        detached[0] = 10;
        concurrent.Retire();
        Check(concurrent.RetainedBytes == 0 && concurrent.HasBorrower && pinned[0] == 8 && pinned[Small-1] == 8, "Stop with writer and borrower");
        rejected = false;
        try { concurrent.Publish(pending, detached); }
        catch (InvalidOperationException) { rejected = true; }
        concurrent.Release();
        Check(rejected && concurrent.RetainedBytes == 0, "Stop ownership not released");
    }
}
