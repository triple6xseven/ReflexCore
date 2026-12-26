using ReflexCore.Vision;
using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows;
using System.Windows.Interop;
using System.Windows.Threading;
using Mouse = ReflexCore.Studio.ReplayTarget.Mouse;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    ReplayDesk replay;

    void ShowReplay()
    {
        if (replay == null) { ShowLimitNotice("Open ReflexReplay in the desktop edition of Studio."); return; }
        replay.Show();
    }

    sealed partial class ReplayDesk : IDisposable
    {
        const int BaseId = 0x5400, EscapeId = BaseId + 10;
        const int Record = 0, Play = 1, Next = 2;
        readonly StudioWindow studio;
        readonly HwndSource source;
        readonly ReplayStore store;
        readonly DispatcherTimer timer = new(DispatcherPriority.Input) { Interval = TimeSpan.FromMilliseconds(12) };
        readonly Stopwatch clock = new();
        readonly byte[] packet = new byte[128];
        readonly VisionWindowSource[] bindings = new VisionWindowSource[ReplayLibrary.Count];
        readonly bool[] registered = new bool[3 + ReplayLibrary.Count];
        ReplayLibrary library;
        ReplayTake take, pending;
        ReplayTarget target;
        VisionWindowSource recordingWindow;
        Mutex lease;
        DateTime since;
        int role, next, pace, first, readyAt, lastProgress;
        bool listening, held, escape, blocked, disposed;
        bool Busy => target != null;
        bool Listening => Busy && listening && role == Record;
        string Name => $"{library.Active + 1}  ·  {library.Selected.Name}";
        string status = "Choose a window, then show ReflexReplay what to repeat.";

        [DllImport("user32.dll")] static extern bool RegisterHotKey(IntPtr h, int id, uint modifiers, uint key);
        [DllImport("user32.dll")] static extern bool UnregisterHotKey(IntPtr h, int id);

        internal ReplayDesk(StudioWindow studio, IntPtr hwnd, string folder)
        {
            this.studio = studio;
            source = HwndSource.FromHwnd(hwnd);
            store = new ReplayStore(folder);
            try { library = store.Load(); }
            catch (Exception)
            {
                library = new ReplayLibrary();
                blocked = true;
                status = "Could not read the encrypted library. Your files were left untouched.";
            }
            studio.replaySkills.Text = blocked ? "Local demonstrations unavailable." : library.LearningSummary();
            source.AddHook(Receive);
            timer.Tick += Tick;
            if (!Bind(library.Shortcuts, library.Keys))
                status = "A shortcut is in use. Replay shortcuts are off until you apply a different set.";
        }

        bool Commit(Action change, Action revert)
        {
            if (blocked || disposed) return false;
            change();
            try { store.Save(library); }
            catch (Exception)
            {
                revert();
                Say("Could not save this change. The previous preset is still active.");
                return false;
            }
            studio.replaySkills.Text = library.LearningSummary();
            return true;
        }

        bool Bind(bool enable, int[] keys)
        {
            for (int i = 0; i < registered.Length; ++i)
                if (registered[i])
                {
                    UnregisterHotKey(source.Handle, BaseId + i);
                    registered[i] = false;
                }
            if (!enable) return true;
            for (int i = 0; i < keys.Length; ++i)
            {
                if (keys[i] == 0) continue;
                if (!RegisterHotKey(source.Handle, BaseId + i, 0x4006, (uint)(0x6F + keys[i])))
                {
                    Bind(false, keys);
                    return false;
                }
                registered[i] = true;
            }
            return true;
        }

        internal void Configure(bool enable, int[] keys)
        {
            if (Busy || blocked) return;
            var old = library.Keys;
            bool wasOn = library.Shortcuts, live = registered.Any(x => x);
            if (keys.Length != old.Length || keys.Any(k => k < 0 || k > 11) ||
                keys.Where(k => k > 0).Distinct().Count() != keys.Count(k => k > 0) ||
                (enable && keys.All(k => k == 0)))
            { Say("Choose distinct shortcuts. Set unused ones to Off."); return; }
            if (!Bind(enable, keys))
            {
                Bind(live, old);
                Say("Windows could not register that combination. Choose a different F key.");
                return;
            }
            if (!Commit(() => { library.Keys = keys; library.Shortcuts = enable; },
                        () => { library.Keys = old; library.Shortcuts = wasOn; }))
            { Bind(live, old); return; }
            Say(enable ? "Shortcuts saved and active." : "Global shortcuts are off.");
        }

        IntPtr Receive(IntPtr w, int msg, IntPtr wp, IntPtr lp, ref bool handled)
        {
            if (disposed || blocked) return IntPtr.Zero;
            try
            {
                if (msg == 0x312)
                {
                    int id = wp.ToInt32() - BaseId;
                    if (wp.ToInt32() == EscapeId && escape)
                    {
                        handled = true;
                        Stop();
                    }
                    else if ((uint)id < registered.Length && registered[id])
                    {
                        handled = true;
                        Shortcut(id);
                    }
                }
                else if (msg == 0xFF && listening && Mouse.Packet(lp, packet, out int buttons, out int wheel, out bool motion))
                    Observe(buttons, wheel, motion);
            }
            catch (Exception) { Finish("Stopped. Could not read the current input or window."); }
            return IntPtr.Zero; // WM_INPUT still goes through DefWindowProc.
        }

        void Shortcut(int id)
        {
            if (Busy)
            {
                if (id == Record && Listening) SaveRecording();
                else if (id == Play || id == Record) Stop();
                return;
            }
            if (id >= Next)
            {
                Select(id == Next ? (library.Active + 1) % ReplayLibrary.Count : id - Next - 1);
                return;
            }
            var front = ReplayTarget.Front;
            var selected = id == Record
                ? ObservationWindows.Choices().FirstOrDefault(c => c.Window == front)
                : bindings[library.Active];
            if (selected == null || selected.Window != front)
            {
                Say(id == Record ? "Focus an app window to record." : "Focus the selected window first. Choose it in ReflexReplay after restarting.");
                return;
            }
            Begin(id, selected);
        }

        void Select(int slot)
        {
            if (Busy || blocked || (uint)slot >= ReplayLibrary.Count) return;
            int old = library.Active;
            if (slot != old && !Commit(() => library.Active = slot, () => library.Active = old)) return;
            ShowSlot();
            Say(library.Selected.Take == null ? "Empty preset selected." : "Preset selected.");
        }

        void Begin(int mode, VisionWindowSource selected)
        {
            if (Busy || blocked || disposed) return;
            var current = library.Selected.Take;
            if (selected == null) { Say("Choose the exact window first."); return; }
            if (mode == Play && current == null) { Say("Record a demonstration first."); return; }
            if (studio.control != null || studio.gameX?.HasControl == true)
            { Say("Another session controls the pointer."); return; }
            try
            {
                PausePreview();
                target = new ReplayTarget(selected);
                if (mode == Play && current.App != target.App)
                { Finish("Choose a window of the recorded app."); return; }
                var gate = new Mutex(true, @"Local\ReflexCore.SupervisedPractice", out var owns);
                if (!owns) { gate.Dispose(); Finish("Another session controls the pointer."); return; }
                lease = gate;
                role = mode;
                take = current;
                since = DateTime.UtcNow;
                next = 0; first = readyAt = -1; lastProgress = -1000;
                recordingWindow = mode == Record ? selected : null;
                escape = RegisterHotKey(source.Handle, EscapeId, 0x4000, 27);
                clock.Restart();
                timer.Start();
                Say($"Switch to {target.Name} within 10 seconds. Release the keys.");
            }
            catch (Exception) { Finish("This window is no longer available. Refresh the list."); }
        }

        void Tick(object sender, EventArgs e)
        {
            if (!Busy) return;
            try
            {
                if (Mouse.StopKey || studio.control != null || VisionPreview.GlobalStop(studio.projectRoot, since))
                { Stop(); return; }
                int now = (int)clock.ElapsedMilliseconds;
                if (!listening)
                {
                    if (now > 10000) { Finish("Timed out waiting for the selected window."); return; }
                    if (!target.Foreground || Mouse.Modified || Mouse.AnyButton) { readyAt = -1; return; }
                    if (readyAt < 0) readyAt = now;
                    if (now - readyAt < 240) return; // Let the activation click and shortcut settle.
                    if (!target.Measure(false)) { Finish("Window unavailable."); return; }
                    if (role == Record)
                        take = new ReplayTake { Width = target.Width, Height = target.Height, App = target.App };
                    else
                    {
                        take.Validate();
                        if (!take.Fits(target.Width, target.Height))
                        { Finish($"Restore the recorded aspect ratio ({take.Width} × {take.Height})."); return; }
                        pending = null;
                        pace = RequestedPace(take);
                    }
                    if (!Mouse.Listen(source.Handle, true))
                    { Finish("Mouse input is already in use. Recording and playback stopped."); return; }
                    listening = true;
                    studio.logs.Record(role == Record ? OperationalEvent.ReplayRecording : OperationalEvent.ReplayPlaying);
                    clock.Restart();
                    Say(role == Record ? "Recording · Click, drag or scroll." : $"Playing once at {ReplayTake.Rate(pace)}%.");
                    return;
                }
                if (!target.Foreground) { LeaveWindow(); return; }
                if (!target.Measure(true)) { Finish("Window moved or resized. Start again in its new position."); return; }
                if (Listening)
                {
                    if (now >= ReplayTake.MaxTime || take.Steps.Count == ReplayTake.Limit)
                    { SaveRecording(); return; }
                    if (now - lastProgress >= 500) Progress($"Recording · {take.GestureText} · {now / 1000}s", now);
                    return;
                }
                if (Mouse.Modified || (!target.Held && Mouse.AnyButton)) { Stop(); return; }
                var step = take.Steps[next];
                int due = step.Ms * 100 / ReplayTake.Rate(pace);
                if (now < due) return;
                if (now - due > 300)
                { Finish("Timing slipped. Stopped before sending late actions."); return; }
                // A short burst can contain several points from a single drag.
                // Keep dispatch bounded and yield to cancellation between gestures.
                for (int count = 0; count < 8; ++count)
                {
                    step = take.Steps[next];
                    if (step.Ms * 100 / ReplayTake.Rate(pace) > clock.ElapsedMilliseconds) break;
                    if (!target.Send(step, take)) { Finish("Stopped. The target or control changed."); return; }
                    if (++next == take.Steps.Count)
                    {
                        pending = take;
                        ratedPace = pace;
                        Finish($"Sent {take.GestureText} at {ReplayTake.Rate(pace)}%. Did it work?", OperationalEvent.ReplayDispatched);
                        return;
                    }
                    if (!target.Held) break;
                }
                if (now - lastProgress >= 120) Progress($"Playing · {next}/{take.Steps.Count} steps · {ReplayTake.Rate(pace)}%", now);
            }
            catch (Exception) { Finish("Stopped. Could not confirm the window."); }
        }

        void Observe(int buttons, int wheel, bool motion)
        {
            if (!Busy || !listening || (!motion && buttons == 0)) return;
            if (Mouse.StopKey || role == Play) { Stop(); return; }
            if (!target.Foreground) { LeaveWindow(); return; }
            if (buttons == 0 && !held) return; // Never collect idle pointer paths.
            if (Mouse.Modified || (buttons & ~0x403) != 0)
            { Finish("Only plain left clicks, drags and vertical scrolling are supported."); return; }
            int now = (int)clock.ElapsedMilliseconds;
            if (first < 0) first = now;
            int at = now - first;
            if (buttons == 0)
            {
                if (at - take.Duration < 25) return;
                Append(ReplayOp.Move, at);
                return;
            }
            if ((buttons & 1) != 0)
            {
                if (held) { Stop(); return; }
                if (!Append(ReplayOp.Press, at)) return;
                held = true;
            }
            if ((buttons & 2) != 0)
            {
                if (!held) { Stop(); return; }
                if (!Append(ReplayOp.Release, at)) return;
                held = false;
            }
            if ((buttons & 0x400) != 0)
            {
                if (held || wheel is 0 or < -1200 or > 1200) { Stop(); return; }
                Append(ReplayOp.Wheel, at, wheel);
            }
        }

        bool Append(ReplayOp op, int at, int wheel = 0)
        {
            if (take.Steps.Count >= ReplayTake.Limit || at > ReplayTake.MaxTime)
            { Finish("Recording limit reached mid-gesture. Previous preset kept."); return false; }
            var step = target.Sample(op, at, wheel);
            if (step == null) { LeaveWindow(); return false; }
            take.Steps.Add(step);
            return true;
        }

        void LeaveWindow()
        {
            if (Listening && !held && take.Steps.Count > 0) SaveRecording();
            else Finish("Left the selected window. Stopped.");
        }

        void SaveRecording()
        {
            if (!Listening) return;
            if (held || take.Steps.Count == 0)
            { Finish("No complete recording. Previous preset kept."); return; }
            var slot = library.Selected;
            var old = slot.Take;
            var previous = slot.Previous;
            var saved = take;
            var recorded = recordingWindow;
            Release();
            if (!Commit(() => { slot.Previous = old; slot.Take = saved; },
                        () => { slot.Previous = previous; slot.Take = old; }))
            {
                studio.logs.Record(OperationalEvent.ReplayStopped);
                return;
            }
            studio.logs.Record(OperationalEvent.ReplaySaved);
            bindings[library.Active] = recorded;
            pending = null;
            ShowSlot();
            Say($"Saved {saved.GestureText} · {saved.Duration / 1000.0:0.0}s.");
        }

        int ratedPace;
        void Rate(bool success)
        {
            if (Busy || pending == null || library.Selected.Take != pending) return;
            var rating = success ? pending.Worked : pending.Missed;
            if (!Commit(() => rating[ratedPace]++, () => rating[ratedPace]--)) return;
            studio.logs.Record(success ? OperationalEvent.ReplayWorked : OperationalEvent.ReplayMissed);
            pending = null;
            Say($"Feedback saved. Adaptive speed is now {ReplayTake.Rate(library.Selected.Take.SuggestedPace())}%.");
        }

        internal void Stop()
        {
            if (Busy) Finish("Stopped. Pointer released.");
        }

        void Release()
        {
            timer.Stop();
            clock.Stop();
            if (listening) Mouse.Listen(source.Handle, false);
            if (escape) UnregisterHotKey(source.Handle, EscapeId);
            listening = held = escape = false;
            target?.Dispose();
            recordingWindow = null;
            target = null;
            take = null;
            lease?.ReleaseMutex();
            lease?.Dispose();
            lease = null;
        }

        void Finish(string message, OperationalEvent result = OperationalEvent.ReplayStopped)
        {
            Release();
            // Report the transition only. Names, gestures and UI messages stay private.
            studio.logs.Record(result);
            Say(message);
        }

        public void Dispose()
        {
            if (disposed) return;
            disposed = true;
            PausePreview();
            Release();
            Bind(false, library.Keys);
            source.RemoveHook(Receive);
            HideNotice();
        }
    }
}
