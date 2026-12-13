using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using Microsoft.Win32.SafeHandles;

namespace ReflexCore.Vision
{
    public sealed class VisionPersonBox
    {
        public readonly double X, Y, Width, Height, Score;

        internal VisionPersonBox(double x, double y, double width, double height, double score)
        {
            X = x; Y = y; Width = width; Height = height; Score = score;
        }
    }

    public sealed class VisionPeopleResult
    {
        public readonly VisionFrameInfo Frame;
        public readonly ReadOnlyCollection<VisionPersonBox> Boxes;

        internal VisionPeopleResult(VisionFrameInfo frame, List<VisionPersonBox> boxes)
        {
            Frame = frame;
            Boxes = boxes.AsReadOnly();
        }
    }

    public enum VisionDetectorState
    {
        Starting, Ready, Stopping, AwaitingFreshFrame, RetryLimit, InvalidResponse, Failed, Stopped
    }

    // One bounded OpenCV request at a time. Results refer to the actual captured frame.
    public sealed class VisionPersonDetector : IDisposable
    {
        public const int MaxResultAgeMilliseconds = 350;
        private const int WorkerWidth = 416;
        private const int MaxResponse = 4096;
        private const int DeadlineMilliseconds = 5000;
        private readonly int interval;
        private readonly ProcessStartInfo launch;
        private readonly Stopwatch clock = Stopwatch.StartNew();
        private Worker worker;
        private Task<VisionPeopleResult> pending;
        private VisionPeopleResult latest;
        private VisionFrameInfo submittedFrame;
        private long resultGeneration = -1, observedGeneration;
        private byte[] workPixels;
        private long submitted = -1000;
        private bool disposed, retried;
        private VisionDetectorState? fault;

        public int RequestedHz { get; private set; }

        public VisionDetectorState State
        {
            get
            {
                FinishPending();
                if (disposed) return VisionDetectorState.Stopped;
                if (fault.HasValue) return fault.Value;
                if (worker == null) return VisionDetectorState.AwaitingFreshFrame;
                if (worker.TimedOut) return VisionDetectorState.Stopping;
                return worker.Ready ? VisionDetectorState.Ready : VisionDetectorState.Starting;
            }
        }

        internal bool Unavailable
        {
            get { FinishPending(); return disposed || fault.HasValue; }
        }

        public string Status
        {
            get
            {
                switch (State)
                {
                    case VisionDetectorState.Ready: return "Visual person candidates";
                    case VisionDetectorState.Stopped: return "Person detector stopped";
                    case VisionDetectorState.Stopping: return "Person detector timed out. Stopping worker.";
                    case VisionDetectorState.AwaitingFreshFrame: return "Detector timed out. Waiting for a fresh frame to retry once.";
                    case VisionDetectorState.RetryLimit: return "Person detector timed out twice. Toggle detection to retry.";
                    case VisionDetectorState.InvalidResponse: return "Person detector returned an invalid response";
                    case VisionDetectorState.Failed: return "Person detector failed. Check the local model and Python.";
                    default: return retried ? "Restarting person detector once" : "Starting local person detector";
                }
            }
        }

        public string ResultStatus(VisionPeopleResult result, long generation)
        {
            if (State != VisionDetectorState.Ready) return Status;
            string detail = retried ? " (restarted once after timeout)" : "";
            if (result != null && result.Frame.Generation == generation && generation == observedGeneration &&
                result.Frame.IsFresh(MaxResultAgeMilliseconds))
                return (result.Boxes.Count == 0 ? "No visual person candidates in the latest frame" :
                    result.Boxes.Count + " visual person candidate(s)") + detail;
            return (resultGeneration == generation && generation >= 0
                ? "Person detections stale" : "Waiting for a fresh detection result") + detail;
        }

        public VisionPersonDetector(string project, int hz)
        {
            if (hz < 1 || hz > 10) throw new ArgumentOutOfRangeException("hz");
            RequestedHz = hz;
            interval = (1000 + hz - 1) / hz;
            string assets = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "ReflexCore", "vision");
            string worker = Path.GetFullPath(Path.Combine(project, "tools", "reflexvision_players.py"));
            if (!File.Exists(worker) || !File.Exists(Path.Combine(assets, "yolox_tiny.onnx")))
                throw new FileNotFoundException("The optional local person detector is not installed.");
            launch = new ProcessStartInfo {
                FileName = ResolveInterpreter(), Arguments = "-u \"" + worker + "\" \"" + assets + "\"",
                UseShellExecute = false, CreateNoWindow = true,
                RedirectStandardInput = true, RedirectStandardOutput = true, RedirectStandardError = true
            };
            this.worker = new Worker(launch);
        }

        // Every attempt has its own kill-on-close job. An expired timer can
        // never close a replacement job or terminate a different request.
        private sealed class Worker
        {
            internal readonly Process Child;
            private readonly SafeFileHandle job;
            internal volatile bool Ready, TimedOut;

            internal Worker(ProcessStartInfo launch)
            {
                job = DetectorJob.Create();
                try
                {
                    Child = Process.Start(launch);
                    if (!DetectorJob.AssignProcessToJobObject(job, Child.Handle))
                        throw new Win32Exception(Marshal.GetLastWin32Error());
                    Child.ErrorDataReceived += (sender, args) => {};
                    Child.BeginErrorReadLine();
                }
                catch
                {
                    if (Child != null)
                    {
                        try { if (!Child.HasExited) Child.Kill(); } catch (InvalidOperationException) {}
                        Child.Dispose();
                    }
                    job.Dispose();
                    throw;
                }
            }

            internal void Stop(bool timeout)
            {
                if (timeout) TimedOut = true;
                job.Dispose();
            }
        }

        private sealed class Request
        {
            private int finished;
            private readonly Worker owner;
            private readonly long start = Stopwatch.GetTimestamp();

            internal Request(Worker worker) { owner = worker; }

            internal void Expire(object unused)
            {
                if (Interlocked.CompareExchange(ref finished, 1, 0) == 0) owner.Stop(true);
            }

            internal Task<VisionPeopleResult> Start(VisionFrameInfo frame, int width, int height, byte[] pixels)
            {
                var timer = new Timer(Expire, null, DeadlineMilliseconds, Timeout.Infinite);
                return Task.Run(() =>
                {
                    try { return Detect(owner, frame, width, height, pixels); }
                    finally
                    {
                        if (Stopwatch.GetTimestamp() - start >= Stopwatch.Frequency * DeadlineMilliseconds / 1000)
                            Expire(null);
                        if (Interlocked.Exchange(ref finished, 1) != 0) owner.Stop(true);
                        timer.Dispose();
                    }
                });
            }
        }

        private static string ResolveInterpreter()
        {
            using (var probe = Process.Start(new ProcessStartInfo {
                FileName = "py.exe", Arguments = "-3 -c \"import sys; print(sys.executable)\"",
                UseShellExecute = false, CreateNoWindow = true, RedirectStandardOutput = true
            }))
            {
                if (!probe.WaitForExit(1500))
                {
                    probe.Kill();
                    throw new InvalidOperationException("Python launcher timed out");
                }
                string path = probe.StandardOutput.ReadLine();
                if (probe.ExitCode != 0 || String.IsNullOrEmpty(path) || path.Length > 1024 ||
                    !Path.IsPathRooted(path) || !String.Equals(Path.GetFileName(path), "python.exe", StringComparison.OrdinalIgnoreCase) ||
                    !File.Exists(path))
                    throw new FileNotFoundException("The Python launcher did not resolve a local interpreter.");
                return path;
            }
        }

        // Calls from one presentation loop only. The input array is borrowed from capture.
        internal bool CanSubmit(VisionFrameInfo frame)
        {
            FinishPending();
            if (disposed || fault != null || pending != null || frame == null ||
                frame.Generation < observedGeneration || !frame.IsFresh(MaxResultAgeMilliseconds) ||
                clock.ElapsedMilliseconds - submitted < interval) return false;
            if (submittedFrame != null &&
                (frame.Capture != submittedFrame.Capture || frame.Generation < submittedFrame.Generation ||
                 frame.Sequence <= submittedFrame.Sequence || frame.Captured100ns <= submittedFrame.Captured100ns ||
                 (frame.Generation == submittedFrame.Generation &&
                    (frame.Width != submittedFrame.Width || frame.Height != submittedFrame.Height)))) return false;
            return worker == null || !worker.TimedOut;
        }

        public bool Submit(VisionFrameInfo frame, byte[] bgra)
        {
            if (!CanSubmit(frame) || bgra == null || (long)frame.Stride * frame.Height != bgra.Length) return false;
            if (worker == null)
            {
                retried = true;
                try { worker = new Worker(launch); }
                catch (Win32Exception) { fault = VisionDetectorState.Failed; return false; }
                catch (InvalidOperationException) { fault = VisionDetectorState.Failed; return false; }
            }
            if (worker.TimedOut) return false;

            int width = Math.Min(WorkerWidth, frame.Width);
            int height = (int)((long)frame.Height * width / frame.Width);
            if (height > WorkerWidth)
            {
                height = WorkerWidth;
                width = Math.Max(1, (int)((long)frame.Width * height / frame.Height));
            }
            if (height < 1) return false;
            int bytes = checked(width * height * 4);
            if (workPixels == null || workPixels.Length != bytes) workPixels = new byte[bytes];
            for (int y = 0; y < height; y++)
            {
                int source = (int)((long)y * frame.Height / height) * frame.Stride;
                int destination = y * width * 4;
                for (int x = 0; x < width; x++, destination += 4)
                {
                    int i = source + (int)((long)x * frame.Width / width) * 4;
                    workPixels[destination] = bgra[i];
                    workPixels[destination + 1] = bgra[i + 1];
                    workPixels[destination + 2] = bgra[i + 2];
                    workPixels[destination + 3] = 255;
                }
            }
            if (!frame.IsFresh(MaxResultAgeMilliseconds)) return false;
            submitted = clock.ElapsedMilliseconds;
            submittedFrame = frame;
            observedGeneration = frame.Generation;
            pending = new Request(worker).Start(frame, width, height, workPixels);
            return true;
        }

        public VisionPeopleResult Latest(long generation)
        {
            FinishPending();
            if (generation < observedGeneration) return null;
            observedGeneration = generation;
            if (latest != null && (latest.Frame.Generation != generation ||
                                   !latest.Frame.IsFresh(MaxResultAgeMilliseconds)))
                latest = null;
            return latest;
        }

        private void FinishPending()
        {
            if (disposed || worker == null) return;
            bool completed = pending != null && pending.IsCompleted;
            if (worker.TimedOut)
            {
                latest = null;
                if (!worker.Child.HasExited) return;
                Retire();
                if (retried) fault = VisionDetectorState.RetryLimit;
                return;
            }
            if ((completed && pending.IsFaulted) || (pending == null && worker.Child.HasExited))
            {
                fault = pending != null && pending.IsFaulted &&
                    pending.Exception.GetBaseException() is InvalidDataException
                    ? VisionDetectorState.InvalidResponse : VisionDetectorState.Failed;
                Retire();
                return;
            }
            if (!completed) return;
            latest = pending.Result;
            resultGeneration = latest.Frame.Generation;
            pending = null;
        }

        private void Retire()
        {
            var owner = worker;
            if (owner == null) return;
            owner.Stop(false);
            if (pending == null) owner.Child.Dispose();
            else pending.ContinueWith(done =>
            {
                if (done.IsFaulted) done.Exception.Handle(error => true);
                owner.Child.Dispose();
            }, TaskScheduler.Default);
            pending = null;
            latest = null;
            workPixels = null;
            worker = null;
        }

        private static VisionPeopleResult Detect(Worker worker, VisionFrameInfo frame, int width, int height, byte[] pixels)
        {
            var child = worker.Child;
            var input = new BinaryWriter(child.StandardInput.BaseStream);
            input.Write(width); input.Write(height); input.Write(pixels); input.Flush();
            if (!worker.Ready)
            {
                if (ReadResponse(child) != "READY") throw new InvalidDataException("Invalid person detector startup response");
                worker.Ready = true;
            }
            double[][] boxes;
            try
            {
                boxes = new JavaScriptSerializer { MaxJsonLength = MaxResponse, RecursionLimit = 8 }
                    .Deserialize<double[][]>(ReadResponse(child));
            }
            catch (ArgumentException error) { throw new InvalidDataException("Invalid boxes", error); }
            if (boxes == null || boxes.Length > 16) throw new InvalidDataException("Invalid person detector result");
            var result = new List<VisionPersonBox>(boxes.Length);
            double sx = frame.Width / (double)width, sy = frame.Height / (double)height;
            foreach (double[] box in boxes)
            {
                if (box == null || box.Length != 5 || !Finite(box[0]) || !Finite(box[1]) || !Finite(box[2]) ||
                    !Finite(box[3]) || !Finite(box[4]) || box[0] < 0 || box[1] < 0 || box[2] < 1 || box[3] < 1 ||
                    box[0] + box[2] > width || box[1] + box[3] > height || box[4] < 0 || box[4] > 1)
                    throw new InvalidDataException("Invalid person detector box");
                result.Add(new VisionPersonBox(box[0] * sx, box[1] * sy, box[2] * sx, box[3] * sy, box[4]));
            }
            return new VisionPeopleResult(frame, result);
        }

        private static string ReadResponse(Process child)
        {
            var output = child.StandardOutput;
            var line = new StringBuilder(128);
            for (int i = 0; i <= MaxResponse; i++)
            {
                int next = output.Read();
                if (next == '\n') return line.ToString().TrimEnd('\r');
                if (next < 0) break;
                line.Append((char)next);
            }
            throw new InvalidDataException("Person detector response is missing or oversized");
        }

        private static bool Finite(double value) { return !Double.IsNaN(value) && !Double.IsInfinity(value); }

        public void Dispose()
        {
            if (disposed) return;
            disposed = true;
            Retire();
        }

        private static class DetectorJob
        {
            [StructLayout(LayoutKind.Sequential)]
            private struct BasicLimit
            {
                internal long ProcessTime, JobTime;
                internal uint Flags;
                internal UIntPtr MinWorkingSet, MaxWorkingSet;
                internal uint ActiveProcessLimit;
                internal UIntPtr Affinity;
                internal uint Priority, Scheduling;
            }

            [StructLayout(LayoutKind.Sequential)]
            private struct Io { internal ulong Reads, Writes, Other, ReadBytes, WriteBytes, OtherBytes; }

            [StructLayout(LayoutKind.Sequential)]
            private struct ExtendedLimit
            {
                internal BasicLimit Basic;
                internal Io Io;
                internal UIntPtr ProcessMemory, JobMemory, PeakProcessMemory, PeakJobMemory;
            }

            [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
            private static extern SafeFileHandle CreateJobObject(IntPtr attributes, string name);
            [DllImport("kernel32.dll", SetLastError = true)]
            private static extern bool SetInformationJobObject(SafeFileHandle job, int informationClass, ref ExtendedLimit info, uint size);
            [DllImport("kernel32.dll", SetLastError = true)]
            internal static extern bool AssignProcessToJobObject(SafeFileHandle job, IntPtr process);

            internal static SafeFileHandle Create()
            {
                SafeFileHandle handle = CreateJobObject(IntPtr.Zero, null);
                if (handle.IsInvalid) throw new Win32Exception(Marshal.GetLastWin32Error());
                var limit = new ExtendedLimit { Basic = new BasicLimit { Flags = 0x2000 } }; // Kill on close.
                if (SetInformationJobObject(handle, 9, ref limit, (uint)Marshal.SizeOf(typeof(ExtendedLimit))))
                    return handle;
                int error = Marshal.GetLastWin32Error();
                handle.Dispose();
                throw new Win32Exception(error);
            }
        }
    }
}
