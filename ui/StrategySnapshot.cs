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

// A file or a generated calibration chart, never a window. The child sees
// normalized pixels over stdin. No profile, control session or score history.
internal static class StrategySnapshot
{
    const int Width = 960, Height = 540;

    internal sealed class Scan
    {
        public int seq { get; set; }
        public int us { get; set; }
        public int edge { get; set; }
        public int[][] map { get; set; }
        public int[][] visible { get; set; }
        public int[][] row { get; set; }

        internal void Validate()
        {
            if (seq != 1 || us <= 0 || edge is < 0 or > 2 || map?.Length != 16 ||
                visible == null || visible.Length > 26 || row == null || row.Length > 7 ||
                map.Where((line, i) => line?.Length != 5 || line[0] != i ||
                    line.Any(v => v < 0 || v > 0x3fffffff) || (line[4] & ~line[3]) != 0).Any() ||
                visible.Any(p => p?.Length != 2 || p[0] is < 20 or > 940 || p[1] is < 26 or > 86) ||
                row.Any(p => p?.Length != 2 || p[0] is < 192 or > 768 || p[1] is < 54 or > 426))
                throw new InvalidDataException();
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
        if (w is < 480 or > 4096 || h is < 270 or > 2304 || Math.Abs(9 * w - 16 * h) > 32)
            throw new InvalidDataException();
        var bitmap = new FormatConvertedBitmap(frame, PixelFormats.Bgra32, null, 0);
        var src = new byte[4 * w * h];
        bitmap.CopyPixels(src, 4 * w, 0);
        if (w == Width && h == Height) return src;
        var pixels = new byte[4 * Width * Height];
        for (int y = 0; y < Height; y++)
        {
            int sy = (2 * y + 1) * h / (2 * Height);
            for (int x = 0; x < Width; x++)
            {
                int sx = (2 * x + 1) * w / (2 * Width);
                Buffer.BlockCopy(src, 4 * (sy * w + sx), pixels, 4 * (y * Width + x), 4);
            }
        }
        return pixels;
    }

    internal static Scan Analyze(string root, byte[] pixels, bool wide)
    {
        if (pixels?.Length != Width * Height * 4 || string.IsNullOrEmpty(root) ||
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
        var worker = new VisionWorker(start);
        using var process = worker.Child;
        using var deadline = new Timer(_ => worker.Stop(true), null, 5000, Timeout.Infinite);
        try
        {
            using (var output = new BinaryWriter(process.StandardInput.BaseStream, Encoding.ASCII))
            {
                output.Write(wide ? 24 : 25);
                output.Write(1L);
                output.Write(1L);
                output.Write(0);
                output.Write(0);
                output.Write(pixels);
            }
            var buffer = new char[4097];
            int n = process.StandardOutput.ReadBlock(buffer, 0, buffer.Length);
            if (n == 0 || n >= buffer.Length || !process.WaitForExit(1000) || process.ExitCode != 0 || worker.TimedOut)
                throw new InvalidDataException();
            var codec = new JavaScriptSerializer { MaxJsonLength = 4096, RecursionLimit = 8 };
            var scan = codec.Deserialize<Scan>(new string(buffer, 0, n)) ?? throw new InvalidDataException();
            scan.Validate();
            return scan;
        }
        finally { worker.Stop(false); }
    }
}
