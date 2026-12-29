using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading.Tasks;

namespace ReflexCore.Vision
{
    public sealed class VisionWindowSource
    {
        public int Pid { get; private set; }
        public IntPtr Window { get; private set; }
        public long CreationFileTime { get; private set; }
        public string Label { get; private set; }
        public string SandboxIdentity { get { return "Unverified"; } }

        internal VisionWindowSource(int pid, IntPtr window, long creationFileTime, string label)
        {
            Pid = pid;
            Window = window;
            CreationFileTime = creationFileTime;
            Label = label;
        }

        // Labels and client size may change. A reused PID or HWND alone
        // does not identify a source, nor does identity authorize input.
        internal bool SameWindow(VisionWindowSource other)
        {
            return other != null && Window == other.Window && Pid == other.Pid &&
                CreationFileTime == other.CreationFileTime;
        }

        public override string ToString() { return Label; }
    }

    public sealed class VisionFrameInfo
    {
        public readonly int Width, Height, Stride;
        public readonly long Sequence, Generation, Captured100ns;
        internal readonly object Capture;
        private readonly bool validStamp;
        internal const uint Magic = 0x31465652; // RVF1
        internal const int MaxWidth = 1280, MaxHeight = 2160;

        internal static int PixelBytes(int width, int height)
        {
            if (width < 1 || width > MaxWidth || height < 1 || height > MaxHeight)
                throw new InvalidDataException();
            return width * height * 4;
        }

        // Oracle sends the same live envelope that the capture helper supplies.
        internal void WriteLive(BinaryWriter writer, byte[] pixels)
        {
            if (!validStamp || Generation <= 0 || Sequence <= 0 ||
                pixels == null || pixels.Length != PixelBytes(Width, Height))
                throw new InvalidDataException();
            writer.Write(Magic);
            writer.Write((uint)VisionCaptureState.Live);
            writer.Write(Width);
            writer.Write(Height);
            writer.Write(Generation);
            writer.Write(Sequence);
            writer.Write(Captured100ns);
            writer.Write(pixels);
        }

        internal VisionFrameInfo(int width, int height, long sequence, long generation, long captured)
            : this(width, height, sequence, generation, captured, null) {}

        internal VisionFrameInfo(int width, int height, long sequence, long generation, long captured, object capture)
        {
            Width = width; Height = height; Stride = width * 4;
            Sequence = sequence; Generation = generation; Captured100ns = captured;
            Capture = capture;
            validStamp = captured > 0 && captured <= Now100ns();
        }

        // Same QPC domain and integer 100 ns units as WGC SystemRelativeTime.
        internal static long Now100ns()
        {
            if (!Stopwatch.IsHighResolution) return 0;
            long ticks = Stopwatch.GetTimestamp(), hz = Stopwatch.Frequency;
            return (ticks / hz) * 10000000 + (ticks % hz) * 10000000 / hz;
        }

        public double AgeMilliseconds
        {
            get
            {
                long now = Now100ns();
                if (!validStamp || Captured100ns > now || Sequence <= 0 || Generation <= 0 ||
                    Width <= 0 || Height <= 0 || Width > Int32.MaxValue / 4) return Double.PositiveInfinity;
                return (now - Captured100ns) / 10000.0;
            }
        }

        // Rechecking a completed observation cannot change its source or
        // timestamp. Only another frame in the same client geometry can help.
        internal bool CanVerifyOnNewer(VisionFrameInfo current, double limit)
        {
            return current != null && Capture != null && ReferenceEquals(Capture, current.Capture) &&
                Sequence < current.Sequence && Captured100ns < current.Captured100ns &&
                Generation == current.Generation && Width == current.Width && Height == current.Height &&
                IsFresh(limit) && current.IsFresh(limit);
        }

        internal bool IsFresh(double limit)
        {
            return limit >= 0 && !Double.IsInfinity(limit) && AgeMilliseconds <= limit;
        }
    }

    public enum VisionCaptureState
    {
        Live = 0, NoNewFrame = 1, Minimized = 2, SourceLost = 3, Unsupported = 4,
        AccessDenied = 5, GeometryUnavailable = 6, DeviceReset = 7, Starting,
        ProtocolError, Unresponsive, Stopped
    }

    // All operations are called under the session gate. The single reader owns
    // a detached write buffer until a complete packet is accepted; a borrower
    // owns its slot until the synchronous callback returns.
    internal sealed class VisionFrameSlots
    {
        private readonly byte[][] slots = new byte[3][];
        private int latest = -1, borrowed = -1;
        private bool retired;

        internal bool HasBorrower { get { return borrowed >= 0; } }
        internal bool HasLatest { get { return latest >= 0 && !retired; } }

        // A borrower keeps a local reference through its callback. Drop the
        // session's references without changing its bytes or handing out its slot.
        internal void Discard()
        {
            Array.Clear(slots, 0, slots.Length);
            latest = -1;
        }
        internal int RetainedBytes
        {
            get
            {
                int total = 0;
                foreach (var slot in slots) if (slot != null) total += slot.Length;
                return total;
            }
        }

        internal int Take(int needed, out byte[] spare)
        {
            if (retired) throw new InvalidOperationException("Capture slots are retired.");
            int free = -1;
            for (int i = 0; i < slots.Length; i++)
            {
                if (i == latest || i == borrowed) continue;
                if (free < 0) free = i;
                if (slots[i] != null && slots[i].Length == needed) { free = i; break; }
            }
            spare = slots[free];
            slots[free] = null;
            if (spare != null && spare.Length != needed) spare = null;
            return free;
        }

        internal void Publish(int writing, byte[] pixels)
        {
            if (retired || writing == latest || writing == borrowed || slots[writing] != null)
                throw new InvalidOperationException("Write slot is not owned by the reader.");
            slots[writing] = pixels;
            latest = writing;
            // Obsolete unborrowed geometry has no further use. An old borrowed
            // frame remains intact until its callback finishes.
            for (int i = 0; i < slots.Length; i++)
                if (i != latest && i != borrowed && slots[i] != null && slots[i].Length != pixels.Length)
                    slots[i] = null;
        }

        internal byte[] BorrowLatest()
        {
            if (retired || latest < 0 || borrowed >= 0) throw new InvalidOperationException("No borrowable frame.");
            borrowed = latest;
            return slots[borrowed];
        }

        internal void Release()
        {
            int slot = borrowed;
            borrowed = -1;
            if (slot >= 0 && (retired || (latest >= 0 && slots[slot] != null && slots[slot].Length != slots[latest].Length)))
                slots[slot] = null;
        }

        // Transient invalidation permits same-sized buffers to be reused, but
        // never exposes the previous frame as current.
        internal void Invalidate() { latest = -1; }

        internal void Retire()
        {
            retired = true;
            Discard();
        }
    }

    // One reader and one synchronous borrower. A third slot is allocated only
    // when the reader laps the borrower. Never overwrite a buffer still in use.
    public sealed partial class VisionFrameSession : IDisposable
    {
        private readonly object gate = new object();
        private readonly VisionWindowSource source;
        private readonly Process child;
        private readonly Task receive;
        private readonly object identity = new object();
        private readonly VisionFrameSlots frames = new VisionFrameSlots();
        private VisionFrameInfo info;
        private long generation, lastSequence;
        private long checkedAt = Stopwatch.GetTimestamp();
        private VisionCaptureState state = VisionCaptureState.Starting;
        private bool disposed;

        public int RequestedFps { get; private set; }
        public string Backend { get { return "Windows Graphics Capture"; } }
        public long Generation { get { lock (gate) return generation; } }
        // Wake a subscriber without holding the capture gate or handing
        // pixels across threads. It must still acquire and verify the frame.
        internal event Action FrameReady;
        // Packet listeners may need every heartbeat. Only presentation may
        // coalesce unchanged status; the UI timer independently handles expiry.
        internal event Action PreviewReady;

        // Source buffers still owned by this session, not process RSS or a
        // caller's in-flight borrow. No pixels or handles leave this property.
        internal int RetainedPixelBytes
        {
            get
            {
                lock (gate) return frames.RetainedBytes;
            }
        }

        // The helper may resume after a resize or device reset, or end the
        // stream with that same status. Every resumable state needs liveness.
        private static bool ExpectsPackets(VisionCaptureState value)
        {
            return value == VisionCaptureState.Starting || value == VisionCaptureState.Live ||
                value == VisionCaptureState.NoNewFrame || value == VisionCaptureState.Minimized ||
                value == VisionCaptureState.GeometryUnavailable || value == VisionCaptureState.DeviceReset;
        }

        public VisionCaptureState State
        {
            get
            {
                lock (gate)
                {
                    if (ExpectsPackets(state) &&
                        (Stopwatch.GetTimestamp() - checkedAt) / (double)Stopwatch.Frequency > 3)
                        return VisionCaptureState.Unresponsive;
                    return state;
                }
            }
        }

        public string Status
        {
            get
            {
                switch (State)
                {
                    case VisionCaptureState.Live: return "Live";
                    case VisionCaptureState.NoNewFrame: return "No new frame from the selected window";
                    case VisionCaptureState.Minimized: return "Capture paused. Restore the selected window.";
                    case VisionCaptureState.SourceLost: return "Capture ended. Restore the window or select a source again.";
                    case VisionCaptureState.Unsupported: return "Window capture unavailable. Check Windows 10 1903+ and Direct3D support.";
                    case VisionCaptureState.AccessDenied: return "Windows denied access to the selected source";
                    case VisionCaptureState.GeometryUnavailable: return "Waiting for supported client dimensions";
                    case VisionCaptureState.DeviceReset: return "Graphics device reset. Reconnecting to the same window.";
                    case VisionCaptureState.Starting: return "Starting window capture";
                    case VisionCaptureState.ProtocolError: return "Capture helper returned invalid data";
                    case VisionCaptureState.Unresponsive: return "Capture helper is unresponsive. Stop and start capture again.";
                    default: return "Capture stopped";
                }
            }
        }

        [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr window, out uint pid);
        [DllImport("user32.dll")] [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool IsIconic(IntPtr window);

        public static VisionWindowSource[] Enumerate()
        {
            var results = new List<VisionWindowSource>();
            foreach (string name in new[] { "hl", "cstrike" })
            {
                foreach (Process game in Process.GetProcessesByName(name))
                {
                    using (game)
                    {
                        try
                        {
                            IntPtr window = game.MainWindowHandle;
                            if (window == IntPtr.Zero) continue;
                            uint owner;
                            if (GetWindowThreadProcessId(window, out owner) == 0 || owner != (uint)game.Id) continue;
                            results.Add(new VisionWindowSource(game.Id, window, game.StartTime.ToUniversalTime().ToFileTimeUtc(),
                                String.Format("CS 1.6 · {0} · PID {1} · HWND 0x{2:x}", game.ProcessName, game.Id, window.ToInt64())));
                        }
                        catch (InvalidOperationException) {}
                        catch (Win32Exception) {}
                    }
                }
            }
            return results.OrderBy(item => item.Pid).Take(16).ToArray();
        }

        internal static VisionWindowSource Bind(int pid, IntPtr window, string label)
        {
            if (pid <= 0 || window == IntPtr.Zero) throw new ArgumentException("Select a capture window.");
            using (Process process = Process.GetProcessById(pid))
            {
                uint owner;
                if (GetWindowThreadProcessId(window, out owner) == 0 || owner != (uint)pid)
                    throw new ArgumentException("The selected source identity changed.");
                return new VisionWindowSource(pid, window, process.StartTime.ToUniversalTime().ToFileTimeUtc(), label);
            }
        }

        // A linked desktop adapter can request more source detail before
        // the stream opens. The standalone reader has no such policy.
        static partial void ConfigureCaptureWidth(ref int width);

        public VisionFrameSession(string project, VisionWindowSource source, int fps, int width = 640)
        {
            if (source == null) throw new ArgumentNullException("source");
            if (fps < 1 || fps > 60) throw new ArgumentOutOfRangeException("fps");
            ConfigureCaptureWidth(ref width);
            if (width < 160 || width > VisionFrameInfo.MaxWidth) throw new ArgumentOutOfRangeException("width");
            this.source = source;
            RequestedFps = fps;
            string tool = Path.GetFullPath(Path.Combine(project, "target", "release", "reflex-vision-capture.exe"));
            if (!File.Exists(tool)) throw new FileNotFoundException("The ReflexVision capture helper is missing. Restore the complete ReflexCore installation.");
            var launch = new ProcessStartInfo {
                FileName = tool, WorkingDirectory = Path.GetDirectoryName(tool),
                Arguments = String.Format(System.Globalization.CultureInfo.InvariantCulture, "{0} {1} {2} {3} {4}",
                    unchecked((ulong)source.Window.ToInt64()), source.Pid, source.CreationFileTime, fps, width),
                UseShellExecute = false, CreateNoWindow = true, RedirectStandardOutput = true
            };
            child = Process.Start(launch);
            try
            {
                var stream = child.StandardOutput.BaseStream;
                receive = Task.Run(() => ReadPackets(stream));
            }
            catch { Dispose(); throw; }
        }

        // Sample only the worker owned by this session. A missing sample
        // does not imply zero load or prove that a frame is current.
        internal bool TryReadUsage(out double cpuMilliseconds, out long workingSetBytes)
        {
            cpuMilliseconds = 0;
            workingSetBytes = 0;
            if (disposed) return false;
            try
            {
                child.Refresh();
                if (child.HasExited) return false;
                cpuMilliseconds = child.TotalProcessorTime.TotalMilliseconds;
                workingSetBytes = child.WorkingSet64;
                return true;
            }
            catch (InvalidOperationException) { return false; }
            catch (Win32Exception) { return false; }
        }

        // Do not retain or modify pixels. Busy or recursive consumers skip a frame.
        public bool WithLatest(long afterSequence, Action<VisionFrameInfo, byte[]> copy)
        {
            return Borrow(afterSequence, false, copy);
        }

        // A coalesced WPF wake-up may arrive after an idle heartbeat. The
        // preview can still consume an unseen real sequence once, using its
        // original timestamp. General-purpose readers remain live-only.
        internal bool WithPendingPreview(long afterSequence, Action<VisionFrameInfo, byte[]> copy)
        {
            return Borrow(afterSequence, true, copy);
        }

        // A consumer may recheck pixels already on display after an idle
        // heartbeat. Never expose a newer, unseen or retired frame here.
        internal bool WithIdlePresentedFrame(VisionFrameInfo displayed, double maximumAge, Action<VisionFrameInfo, byte[]> copy)
        {
            return displayed != null && Borrow(0, false, copy, displayed, maximumAge);
        }

        private bool Borrow(long afterSequence, bool preview, Action<VisionFrameInfo, byte[]> copy,
            VisionFrameInfo displayed = null, double maximumAge = 2000)
        {
            if (copy == null) throw new ArgumentNullException("copy");
            VisionFrameInfo captured;
            byte[] pixels;
            lock (gate)
            {
                bool eligible = displayed == null
                    ? state == VisionCaptureState.Live || (preview && state == VisionCaptureState.NoNewFrame)
                    : state == VisionCaptureState.NoNewFrame && ReferenceEquals(displayed, info);
                if (disposed || frames.HasBorrower || !frames.HasLatest || info == null || !eligible ||
                    info.Sequence <= afterSequence || !info.IsFresh(maximumAge))
                    return false;
                captured = info;
                pixels = frames.BorrowLatest();
            }
            try
            {
                if (displayed == null ? !CanPresent(captured) : !IsCurrentFrame(captured, maximumAge)) return false;
                copy(captured, pixels);
                return true;
            }
            finally { lock (gate) frames.Release(); }
        }

        // Static display can outlive the observation's freshness deadline.
        internal bool CanPresent(VisionFrameInfo displayed)
        {
            uint pid;
            if (displayed == null || displayed.Capture != identity ||
                GetWindowThreadProcessId(source.Window, out pid) == 0 || pid != (uint)source.Pid || IsIconic(source.Window))
                return false;
            lock (gate)
            {
                return !disposed && info != null && (state == VisionCaptureState.Live || state == VisionCaptureState.NoNewFrame) &&
                    (Stopwatch.GetTimestamp() - checkedAt) / (double)Stopwatch.Frequency <= 3 &&
                    displayed.Generation == generation && displayed.Sequence <= info.Sequence &&
                    displayed.Captured100ns <= info.Captured100ns &&
                    displayed.Width == info.Width && displayed.Height == info.Height;
            }
        }

        // A displayed frame can be one of several from this generation, but a
        // frame from a previous generation cannot witness current presentation.
        internal bool IsCurrentFrame(VisionFrameInfo displayed, double maximumAgeMilliseconds)
        {
            if (displayed == null || displayed.Capture != identity) return false;
            try
            {
                using (var process = Process.GetProcessById(source.Pid))
                    if (process.StartTime.ToUniversalTime().ToFileTimeUtc() != source.CreationFileTime)
                        return false;
            }
            catch (ArgumentException) { return false; }
            catch (InvalidOperationException) { return false; }
            catch (Win32Exception) { return false; }
            return CanPresent(displayed) && displayed.IsFresh(maximumAgeMilliseconds);
        }

        // Only zero bytes at a packet boundary can indicate a clean exit.
        // Partial reads are legal on the pipe, including within the magic.
        private static bool TryFill(BinaryReader input, byte[] buffer)
        {
            int offset = 0;
            while (offset < buffer.Length)
            {
                int count = input.Read(buffer, offset, buffer.Length - offset);
                if (count == 0)
                {
                    if (offset == 0) return false;
                    throw new EndOfStreamException();
                }
                offset += count;
            }
            return true;
        }

        private void ReadPackets(Stream stream)
        {
            try
            {
                using (var input = new BinaryReader(stream))
                {
                    long lastCapture = 0;
                    var prefix = new byte[sizeof(uint)];
                    for (;;)
                    {
                        if (!TryFill(input, prefix)) { FinishReader(false); return; }
                        if (BitConverter.ToUInt32(prefix, 0) != VisionFrameInfo.Magic) throw new InvalidDataException();
                        uint code = input.ReadUInt32();
                        int width = input.ReadInt32(), height = input.ReadInt32();
                        long nextGeneration = input.ReadInt64(), sequence = input.ReadInt64(), captured = input.ReadInt64();
                        if (code > (uint)VisionCaptureState.DeviceReset || nextGeneration <= 0 ||
                            nextGeneration < generation)
                            throw new InvalidDataException();
                        int writing = -1;
                        byte[] spare = null;
                        if (code == (uint)VisionCaptureState.Live)
                        {
                            int needed = VisionFrameInfo.PixelBytes(width, height);
                            if (sequence <= lastSequence || captured <= lastCapture || captured > VisionFrameInfo.Now100ns())
                                throw new InvalidDataException();
                            lock (gate)
                            {
                                if (disposed) return;
                                if (info != null && nextGeneration == generation &&
                                    (info.Width != width || info.Height != height))
                                    throw new InvalidDataException();
                                writing = frames.Take(needed, out spare);
                            }
                            // Allocation and I/O stay outside the capture gate. The
                            // detached buffer cannot be borrowed or retained by Stop.
                            if (spare == null) spare = new byte[needed];
                            if (!TryFill(input, spare)) throw new EndOfStreamException();
                        }
                        else if (width != 0 || height != 0 || captured != 0 || sequence != lastSequence)
                            throw new InvalidDataException();
                        bool wakePreview;
                        lock (gate)
                        {
                            if (disposed) return;
                            if (code == (uint)VisionCaptureState.Live)
                            {
                                if (nextGeneration != generation) frames.Discard();
                                frames.Publish(writing, spare);
                                lastCapture = captured;
                                info = new VisionFrameInfo(width, height, sequence, nextGeneration, captured, identity);
                                if (!info.IsFresh(2000)) code = (uint)VisionCaptureState.NoNewFrame;
                            }
                            else if (info != null && nextGeneration == generation && code != (uint)VisionCaptureState.NoNewFrame)
                                throw new InvalidDataException();
                            else if (nextGeneration != generation || code != (uint)VisionCaptureState.NoNewFrame)
                            {
                                info = null;
                                frames.Discard();
                            }
                            // The identity metadata is sufficient for a static
                            // display. Past the maximum ordinary borrow age,
                            // a healthy idle heartbeat no longer needs pixels.
                            if (code == (uint)VisionCaptureState.NoNewFrame && frames.HasLatest && info != null && !info.IsFresh(2000))
                                frames.Discard();
                            wakePreview = code == (uint)VisionCaptureState.Live ||
                                generation != nextGeneration || state != (VisionCaptureState)code;
                            generation = nextGeneration;
                            lastSequence = sequence;
                            checkedAt = Stopwatch.GetTimestamp();
                            state = (VisionCaptureState)code;
                            if (state == VisionCaptureState.SourceLost || state == VisionCaptureState.Unsupported ||
                                state == VisionCaptureState.AccessDenied)
                            {
                                frames.Retire();
                                return;
                            }
                        }
                        NotifyReader(wakePreview);
                    }
                }
            }
            catch (InvalidDataException) { FinishReader(true); }
            catch (IOException) { FinishReader(true); }
            catch (ObjectDisposedException) { FinishReader(false); }
            finally
            {
                // Even an unexpected reader or subscriber failure must not
                // leave frame ownership or reusable buffers behind.
                FinishReader(false);
                NotifyReader(true);
            }
        }

        private void NotifyReader(bool wakePreview)
        {
            var preview = PreviewReady;
            if (wakePreview && preview != null) preview();
            var notify = FrameReady;
            if (notify != null) notify();
        }

        private void FinishReader(bool badProtocol)
        {
            lock (gate)
            {
                info = null;
                frames.Retire();
                if (disposed) return;
                if (badProtocol) state = VisionCaptureState.ProtocolError;
                else if (ExpectsPackets(state)) state = VisionCaptureState.SourceLost;
            }
        }

        public void Dispose()
        {
            lock (gate)
            {
                if (disposed) return;
                disposed = true;
                info = null;
                frames.Retire();
                state = VisionCaptureState.Stopped;
            }
            if (child != null)
            {
                try { if (!child.HasExited) { child.Kill(); child.WaitForExit(500); } }
                catch (InvalidOperationException) {}
                catch (Win32Exception) {}
                child.Dispose();
            }
            GC.KeepAlive(receive);
        }
    }
}
