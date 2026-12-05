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

        public override string ToString() { return Label; }
    }

    public sealed class VisionFrameInfo
    {
        public readonly int Width, Height, Stride;
        public readonly long Sequence, Generation, Captured100ns;

        internal VisionFrameInfo(int width, int height, long sequence, long generation, long captured)
        {
            Width = width; Height = height; Stride = width * 4;
            Sequence = sequence; Generation = generation; Captured100ns = captured;
        }

        public double AgeMilliseconds
        {
            get
            {
                return Math.Max(0, PresentationAgeMilliseconds);
            }
        }

        internal double PresentationAgeMilliseconds
        {
            get
            {
                double now = (double)Stopwatch.GetTimestamp() / Stopwatch.Frequency;
                return now * 1000 - Captured100ns * 0.0001;
            }
        }
    }

    public enum VisionCaptureState
    {
        Live = 0, NoNewFrame = 1, Minimized = 2, SourceLost = 3, Unsupported = 4,
        AccessDenied = 5, GeometryUnavailable = 6, DeviceReset = 7, Starting,
        ProtocolError, Unresponsive, Stopped
    }

    // One bounded pair of frame buffers. The reader drains the child regardless of UI rate.
    public sealed class VisionFrameSession : IDisposable
    {
        private const uint Magic = 0x31465652; // RVF1
        private const int MaxWidth = 1280, MaxHeight = 2160;
        private readonly object gate = new object();
        private readonly VisionWindowSource source;
        private readonly Process child;
        private readonly Task receive;
        private byte[] latest, spare;
        private VisionFrameInfo info;
        private long generation, lastSequence;
        private long checkedAt = Stopwatch.GetTimestamp();
        private VisionCaptureState state = VisionCaptureState.Starting;
        private bool disposed;

        public int RequestedFps { get; private set; }
        public string Backend { get { return "Windows Graphics Capture"; } }
        public long Generation { get { lock (gate) return generation; } }

        public VisionCaptureState State
        {
            get
            {
                lock (gate)
                {
                    if ((state == VisionCaptureState.Starting || state == VisionCaptureState.Live ||
                         state == VisionCaptureState.NoNewFrame || state == VisionCaptureState.Minimized) &&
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
                    case VisionCaptureState.SourceLost: return "Selected window closed or replaced. Select a source again.";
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

        public VisionFrameSession(string project, VisionWindowSource source, int fps, int width = 640)
        {
            if (source == null) throw new ArgumentNullException("source");
            if (fps < 1 || fps > 60) throw new ArgumentOutOfRangeException("fps");
            if (width < 160 || width > MaxWidth) throw new ArgumentOutOfRangeException("width");
            this.source = source;
            RequestedFps = fps;
            string tool = Path.GetFullPath(Path.Combine(project, "target", "release", "reflex-vision-capture.exe"));
            if (!File.Exists(tool)) throw new FileNotFoundException("Build the ReflexVision window-capture helper before starting capture.");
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

        // The consumer must use the borrowed buffer only for the duration of this call.
        public bool WithLatest(long afterSequence, Action<VisionFrameInfo, byte[]> copy)
        {
            if (copy == null) throw new ArgumentNullException("copy");
            lock (gate)
            {
                if (disposed || info == null || state != VisionCaptureState.Live || info.Sequence <= afterSequence || info.AgeMilliseconds > 2000)
                    return false;
                copy(info, latest);
                return true;
            }
        }

        // A displayed frame can be one of several from this generation, but a
        // frame from a previous generation cannot witness current presentation.
        internal bool IsCurrentFrame(VisionFrameInfo displayed, double maximumAgeMilliseconds)
        {
            uint pid;
            if (GetWindowThreadProcessId(source.Window, out pid) == 0 || pid != (uint)source.Pid || IsIconic(source.Window))
                return false;
            try
            {
                using (var process = Process.GetProcessById(source.Pid))
                    if (process.StartTime.ToUniversalTime().ToFileTimeUtc() != source.CreationFileTime)
                        return false;
            }
            catch (ArgumentException) { return false; }
            catch (InvalidOperationException) { return false; }
            catch (Win32Exception) { return false; }
            lock (gate)
            {
                var age = displayed.PresentationAgeMilliseconds;
                return !disposed && info != null &&
                    (state == VisionCaptureState.Live || state == VisionCaptureState.NoNewFrame) &&
                    displayed.Generation == generation && displayed.Sequence <= info.Sequence &&
                    age >= 0 && age <= maximumAgeMilliseconds;
            }
        }

        private void ReadPackets(Stream stream)
        {
            try
            {
                using (var input = new BinaryReader(stream))
                {
                    for (;;)
                    {
                        if (input.ReadUInt32() != Magic) throw new InvalidDataException();
                        uint code = input.ReadUInt32();
                        int width = input.ReadInt32(), height = input.ReadInt32();
                        long nextGeneration = input.ReadInt64(), sequence = input.ReadInt64(), captured = input.ReadInt64();
                        if (code > (uint)VisionCaptureState.DeviceReset || nextGeneration < generation || sequence < lastSequence)
                            throw new InvalidDataException();
                        if (code == (uint)VisionCaptureState.Live)
                        {
                            if (width < 1 || width > MaxWidth || height < 1 || height > MaxHeight ||
                                captured < 1 || sequence <= lastSequence)
                                throw new InvalidDataException();
                            int needed = width * height * 4;
                            if (spare == null || spare.Length != needed) spare = new byte[needed];
                            int cursor = 0;
                            while (cursor < needed)
                            {
                                int received = input.Read(spare, cursor, needed - cursor);
                                if (received == 0) throw new EndOfStreamException();
                                cursor += received;
                            }
                        }
                        else if (width != 0 || height != 0 || captured != 0) throw new InvalidDataException();
                        lock (gate)
                        {
                            if (disposed) return;
                            if (code == (uint)VisionCaptureState.Live)
                            {
                                var swap = latest;
                                latest = spare;
                                spare = swap;
                                info = new VisionFrameInfo(width, height, sequence, nextGeneration, captured);
                            }
                            generation = nextGeneration;
                            lastSequence = sequence;
                            checkedAt = Stopwatch.GetTimestamp();
                            state = (VisionCaptureState)code;
                            if (state != VisionCaptureState.Live && state != VisionCaptureState.NoNewFrame) info = null;
                        }
                    }
                }
            }
            catch (EndOfStreamException) { FinishReader(false); }
            catch (IOException) { FinishReader(true); }
            catch (ObjectDisposedException) { FinishReader(false); }
        }

        private void FinishReader(bool badProtocol)
        {
            lock (gate)
            {
                info = null;
                if (disposed) return;
                if (badProtocol) state = VisionCaptureState.ProtocolError;
                else if (state == VisionCaptureState.Starting || state == VisionCaptureState.Live ||
                         state == VisionCaptureState.NoNewFrame || state == VisionCaptureState.Minimized)
                    state = VisionCaptureState.SourceLost;
            }
        }

        public void Dispose()
        {
            lock (gate)
            {
                if (disposed) return;
                disposed = true;
                info = null;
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
