using ReflexCore.Vision;
using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace ReflexCore.Studio;

// The reader sees normalized pixels on stdin. It receives no window handle,
// input grant, profile or score history. Watch mode reuses one child per source.
internal static class StrategySnapshot
{
    const int Width = 960, Height = 540;

    internal sealed class Scan
    {
        public int seq { get; set; }
        public int us { get; set; }
        public int routes { get; set; }
        public int edge { get; set; }
        public bool home { get; set; }
        public int[][] map { get; set; }
        public int[][] visible { get; set; }
        public int[][] row { get; set; }

        internal void Validate(int expected = 1)
        {
            if (seq != expected || us <= 0 || routes is < 0 or > 4032 || edge is < 0 or > 2 || map?.Length != 16 ||
                visible == null || visible.Length > 26 || row == null || row.Length > 7 ||
                row.Length == 0 && routes > 0 ||
                home && (edge != 2 || row.Length != 0 || visible.Length != 0) ||
                map.Where((line, i) => line?.Length != 5 || line[0] != i ||
                    line.Any(v => v < 0 || v > 0x3fffffff) || (line[4] & ~line[3]) != 0).Any() ||
                visible.Any(p => p?.Length != 2 || p[0] is < 20 or > 940 || p[1] is < 26 or > 86) ||
                row.Any(p => p?.Length != 2 || p[0] is < 192 or > 768 || p[1] is < 54 or > 426))
                throw new InvalidDataException("Field reader returned inconsistent scan data.");
        }
    }

    // Same geometry as the Rust textured-field test, with four synthetic
    // cells. No art, user captures or baked-in detector result.
    internal static byte[] Sample()
    {
        var pixels = new byte[Width * Height * 4];
        for (int y = 0; y < Height; y++)
        for (int x = 0; x < Width; x++)
        {
            int at = 4 * (y * Width + x);
            int d = 3 * Math.Abs(x - 480) + 4 * Math.Abs(y - 235);
            bool texture = d > 686 && x < 540 && (x - 220) * (x - 220) + (y - 235) * (y - 235) > 324 ||
                d < 640 && x < 385 && Math.Abs(y - 235) < 60;
            byte tone = (byte)(texture ? (x / 3 + y / 3) % 2 == 0 ? 10 : 235 : 100);
            if (y >= 466) tone = (byte)(x >= 358 && x < 601 && (x - 358) % 60 < 2 ? 230 : 30);
            bool rim = Math.Abs(d - 670) < 5;
            pixels[at] = rim ? (byte)70 : tone;
            pixels[at + 1] = rim ? (byte)72 : tone;
            pixels[at + 2] = rim ? (byte)153 : tone;
            pixels[at + 3] = 255;
        }
        return pixels;
    }

    // At the width cap the ideal height is exactly 540. Flooring a
    // downscaled client within two physical rows still yields 538..542.
    internal static bool Fits(int w, int h) =>
        w is >= 480 and <= 4096 && h is >= 270 and <= 2304 &&
        Math.Abs(9 * w - 16 * h) <= 32;

    internal static byte[] Load(string path)
    {
        if (!Path.IsPathRooted(path) || new Uri(path).IsUnc ||
            (File.GetAttributes(path) & FileAttributes.ReparsePoint) != 0) throw new InvalidDataException();
        using var input = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read);
        if (input.Length is < 16 or > 16 * 1024 * 1024) throw new InvalidDataException();
        BitmapDecoder decoder = Path.GetExtension(path).Equals(".png", StringComparison.OrdinalIgnoreCase)
            ? new PngBitmapDecoder(input, BitmapCreateOptions.IgnoreColorProfile, BitmapCacheOption.OnDemand)
            : new JpegBitmapDecoder(input, BitmapCreateOptions.IgnoreColorProfile, BitmapCacheOption.OnDemand);
        var frame = decoder.Frames[0];
        int w = frame.PixelWidth, h = frame.PixelHeight;
        if (!Fits(w, h))
            throw new InvalidDataException();
        var bitmap = new FormatConvertedBitmap(frame, PixelFormats.Bgra32, null, 0);
        var src = new byte[4 * w * h];
        bitmap.CopyPixels(src, 4 * w, 0);
        if (w == Width && h == Height) return src;
        return Normalize(src, w, h, new byte[4 * Width * Height]);
    }

    internal static byte[] Normalize(byte[] src, int w, int h, byte[] pixels)
    {
        if (!Fits(w, h) ||
            src?.Length != 4 * w * h || pixels?.Length != 4 * Width * Height) throw new InvalidDataException();
        if (w == Width && h == Height)
        {
            Buffer.BlockCopy(src, 0, pixels, 0, src.Length);
            return pixels;
        }
        for (int y = 0; y < Height; y++)
        {
            int sy = (2 * y + 1) * h / (2 * Height);
            for (int x = 0; x < Width; x++)
            {
                int sx = (2 * x + 1) * w / (2 * Width);
                int from = 4 * (sy * w + sx), to = 4 * (y * Width + x);
                pixels[to] = src[from];
                pixels[to + 1] = src[from + 1];
                pixels[to + 2] = src[from + 2];
                pixels[to + 3] = src[from + 3];
            }
        }
        return pixels;
    }

    internal static Scan Analyze(string root, byte[] pixels, bool wide)
    {
        using var session = new Reader(root);
        return session.Read(pixels, wide, 1, 0, true);
    }

    internal sealed class Reader : IDisposable
    {
        readonly VisionWorker worker;
        readonly BinaryWriter input;
        readonly char[] buffer = new char[4096];
        readonly JavaScriptSerializer codec = new() { MaxJsonLength = 4096, RecursionLimit = 8 };
        int sequence;

        internal Reader(string root)
        {
            if (string.IsNullOrEmpty(root) ||
                !Path.IsPathRooted(root)) throw new InvalidDataException();
            var folder = Path.Combine(root, "target", "release");
            string reader = Path.Combine(folder, "reflex-strategy-field.exe");
            foreach (var item in new[] { root, Path.Combine(root, "target"), folder, reader })
                if ((File.GetAttributes(item) & FileAttributes.ReparsePoint) != 0) throw new InvalidDataException();
            var start = new ProcessStartInfo(reader)
            {
                WorkingDirectory = folder, UseShellExecute = false, CreateNoWindow = true,
                RedirectStandardInput = true, RedirectStandardOutput = true, RedirectStandardError = true
            };
            start.EnvironmentVariables.Remove("REFLEX_GAME_X_AIR");
            worker = new VisionWorker(start);
            try { input = new BinaryWriter(worker.Child.StandardInput.BaseStream, Encoding.ASCII); }
            catch { Dispose(); throw; }
        }

        // At most one read in flight. A timed-out job is retired, never
        // reused. The native survey accepts 1,800 requests per process.
        internal Scan Read(byte[] pixels, bool wide, long captureStamp, int ageUs, bool once = false)
        {
            if (pixels?.Length != Width * Height * 4 || sequence >= 1799 ||
                captureStamp <= 0 || ageUs is < 0 or > 500000) throw new InvalidDataException();
            using var deadline = new Timer(_ => worker.Stop(true), null, 5000, Timeout.Infinite);
            input.Write(wide ? 24 : 25);
            input.Write((long)++sequence);
            input.Write(captureStamp);
            input.Write(ageUs);
            input.Write(0);
            input.Write(pixels);
            input.Flush();
            if (once) input.Close();
            var process = worker.Child;
            int n = 0;
            while (true)
            {
                int c = process.StandardOutput.Read();
                if (c == '\n') break;
                if (c < 0) throw new InvalidDataException(worker.TimedOut
                    ? "Field reader timed out." : "Field reader closed before completing the reply.");
                if (n >= buffer.Length) throw new InvalidDataException("Field reader exceeded the reply limit.");
                buffer[n++] = (char)c;
            }
            if (worker.TimedOut) throw new InvalidDataException("Field reader timed out.");
            if (n == 0) throw new InvalidDataException("Field reader returned an empty line.");
            if (once && (!process.WaitForExit(1000) || process.ExitCode != 0 || process.StandardOutput.Read() != -1))
                throw new InvalidDataException("Field reader did not finish cleanly after one scan.");
            var scan = codec.Deserialize<Scan>(new string(buffer, 0, n))
                ?? throw new InvalidDataException("Field reader returned no scan.");
            scan.Validate(sequence);
            return scan;
        }

        internal void Cancel() => worker.Stop(false);
        public void Dispose()
        {
            Cancel();
            worker.Child.Dispose();
        }
    }
}
