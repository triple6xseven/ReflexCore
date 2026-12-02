using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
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

    // One bounded OpenCV request at a time. Results refer to the actual captured frame.
    public sealed class VisionPersonDetector : IDisposable
    {
        public const int MaxResultAgeMilliseconds = 350;
        private const int WorkerWidth = 416;
        private const int MaxResponse = 4096;
        private readonly int interval;
        private readonly Process child;
        private readonly SafeFileHandle job;
        private readonly Stopwatch clock = Stopwatch.StartNew();
        private Task<VisionPeopleResult> pending;
        private VisionPeopleResult latest;
        private long resultGeneration = -1;
        private byte[] workPixels;
        private long submitted = -1000;
        private bool disposed;
        private volatile bool ready;

        public int RequestedHz { get; private set; }

        public string Status
        {
            get
            {
                if (disposed || child.HasExited) return "Person detector unavailable";
                if (pending != null && pending.IsFaulted) return "Person detector failed";
                if (pending != null && !pending.IsCompleted && clock.ElapsedMilliseconds - submitted > 5000)
                    return "Person detector is stalled";
                return ready ? "Visual person candidates" : "Starting local person detector";
            }
        }

        public string ResultStatus(VisionPeopleResult result, long generation)
        {
            string worker = Status;
            if (worker != "Visual person candidates") return worker;
            if (result != null)
                return result.Boxes.Count == 0 ? "No visual person candidates in the latest frame" :
                    result.Boxes.Count + " visual person candidate(s)";
            return resultGeneration == generation && generation >= 0
                ? "Person detections stale" : "Waiting for a fresh detection result";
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
            string python = ResolveInterpreter();
            job = DetectorJob.Create();
            try
            {
                child = Process.Start(new ProcessStartInfo {
                    FileName = python, Arguments = "-u \"" + worker + "\" \"" + assets + "\"",
                    UseShellExecute = false, CreateNoWindow = true,
                    RedirectStandardInput = true, RedirectStandardOutput = true, RedirectStandardError = true
                });
                if (!DetectorJob.AssignProcessToJobObject(job, child.Handle))
                    throw new Win32Exception(Marshal.GetLastWin32Error());
                // Drain diagnostics without persisting user or machine information.
                child.ErrorDataReceived += (sender, args) => {};
                child.BeginErrorReadLine();
            }
            catch
            {
                if (child != null)
                {
                    try { if (!child.HasExited) child.Kill(); } catch (InvalidOperationException) {}
                    child.Dispose();
                }
                job.Dispose();
                throw;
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
        public bool Submit(VisionFrameInfo frame, byte[] bgra)
        {
            if (disposed || child.HasExited || frame == null || frame.AgeMilliseconds > MaxResultAgeMilliseconds)
                return false;
            FinishPending();
            if (pending != null || clock.ElapsedMilliseconds - submitted < interval) return false;

            int width = Math.Min(WorkerWidth, frame.Width);
            int height = frame.Height * width / frame.Width;
            if (height > WorkerWidth)
            {
                height = WorkerWidth;
                width = Math.Max(1, frame.Width * height / frame.Height);
            }
            if (height < 1 || bgra.Length != frame.Stride * frame.Height) return false;
            int bytes = checked(width * height * 4);
            if (workPixels == null || workPixels.Length != bytes) workPixels = new byte[bytes];
            for (int y = 0; y < height; y++)
            {
                int source = y * frame.Height / height * frame.Stride;
                int destination = y * width * 4;
                for (int x = 0; x < width; x++, destination += 4)
                {
                    int i = source + (x * frame.Width / width) * 4;
                    workPixels[destination] = bgra[i];
                    workPixels[destination + 1] = bgra[i + 1];
                    workPixels[destination + 2] = bgra[i + 2];
                    workPixels[destination + 3] = 255;
                }
            }
            byte[] pixels = workPixels;
            submitted = clock.ElapsedMilliseconds;
            pending = Task.Run(() => Detect(frame, width, height, pixels));
            return true;
        }

        public VisionPeopleResult Latest(long generation)
        {
            FinishPending();
            if (latest != null && (latest.Frame.Generation != generation ||
                                   latest.Frame.AgeMilliseconds > MaxResultAgeMilliseconds))
                latest = null;
            return latest;
        }

        private void FinishPending()
        {
            if (pending == null || !pending.IsCompleted) return;
            if (pending.Status == TaskStatus.RanToCompletion)
            {
                latest = pending.Result;
                resultGeneration = latest.Frame.Generation;
                pending = null;
            }
            else if (pending.IsFaulted)
            {
                pending.Exception.Handle(error => true); // Observe the failed request before stopping its worker.
                Dispose();
            }
        }

        private VisionPeopleResult Detect(VisionFrameInfo frame, int width, int height, byte[] pixels)
        {
            var input = new BinaryWriter(child.StandardInput.BaseStream);
            input.Write(width); input.Write(height); input.Write(pixels); input.Flush();
            if (!ready)
            {
                if (ReadResponse() != "READY") throw new InvalidDataException("Invalid person detector startup response");
                ready = true;
            }
            var boxes = new JavaScriptSerializer { MaxJsonLength = MaxResponse, RecursionLimit = 8 }
                .Deserialize<double[][]>(ReadResponse()) ?? new double[0][];
            if (boxes.Length > 16) throw new InvalidDataException("Person detector returned too many boxes");
            var result = new List<VisionPersonBox>(boxes.Length);
            double sx = frame.Width / (double)width, sy = frame.Height / (double)height;
            foreach (double[] box in boxes)
            {
                if (box == null || box.Length != 5 || !Finite(box[0]) || !Finite(box[1]) || !Finite(box[2]) ||
                    !Finite(box[3]) || !Finite(box[4]) || box[0] < 0 || box[1] < 0 || box[2] < 1 || box[3] < 1 ||
                    box[0] + box[2] > width || box[1] + box[3] > height || box[4] < 0 || box[4] > 1)
                    continue;
                result.Add(new VisionPersonBox(box[0] * sx, box[1] * sy, box[2] * sx, box[3] * sy, box[4]));
            }
            return new VisionPeopleResult(frame, result);
        }

        private string ReadResponse()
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
            latest = null;
            job.Dispose();
            try { if (!child.HasExited) child.WaitForExit(500); }
            catch (InvalidOperationException) {}
            child.Dispose();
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
