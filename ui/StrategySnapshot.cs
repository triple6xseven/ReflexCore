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
        // Local display hint only. Neither supplied by IPC nor used to issue commands.
        internal string Menu { get; set; }
        public int[][] map { get; set; }
        public int[][] visible { get; set; }
        public int[][] row { get; set; }
        // Optional for older readers. Entries refer to existing map cells,
        // never to an independent place to click.
        public int[][] approaches { get; set; } = Array.Empty<int[]>();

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
            if (approaches == null || approaches.Length > row.Length)
                throw new InvalidDataException("Invalid field approaches.");
            int last = -1;
            foreach (var link in approaches)
            {
                if (link?.Length != 3 || link[0] <= last || link[0] >= row.Length ||
                    link[1] is < 0 or >= 30 || link[2] is < 0 or >= 16 || (map[link[2]][2] & 1 << link[1]) == 0)
                    throw new InvalidDataException("Approach must link an entry to an observed target cell.");
                last = link[0];
            }
        }
    }

    // Test small independent regions on this normalized frame. The actual
    // controller requires text and target checks that this preview cannot supply.
    static string MenuHint(byte[] pixels)
    {
        (int White, int Gold, int Grey, int Green, int Red, int Dark) Region(int x, int y, int w, int h)
        {
            int white = 0, gold = 0, grey = 0, green = 0, red = 0, dark = 0;
            for (int j = y; j < y + h; j++)
            for (int i = x; i < x + w; i++)
            {
                int p = 4 * (Width * j + i);
                int b = pixels[p], g = pixels[p + 1], r = pixels[p + 2];
                if (r > 215 && g > 214 && b > 206) white++;
                if (r > 172 && g > b + 32 && r > g + 19) gold++;
                if (g is >= 90 and <= 195 && Math.Abs(g - r) <= 12 && Math.Abs(g - b) <= 12) grey++;
                if (g > 152 && g > r + 14 && g > b + 62) green++;
                if (r > 142 && r > g + 60 && r > b + 60) red++;
                if (r < 96 && g < 96 && b < 96) dark++;
            }
            return (white, gold, grey, green, red, dark);
        }

        var close = Region(865, 59, 31, 31);
        if (close.Red >= 410 && close.White >= 62 && close.Dark >= 95)
        {
            var action = Region(724, 428, 174, 55);
            if (action.White < 250 || Region(163, 52, 122, 40).White is < 90 or > 1600) return null;
            if (action.Green >= 2300) return "Possible army review";
            return action.Green <= 100 && action.Dark >= 1400 ? "Possible army editor" : null;
        }
        // The disabled right button can look like the field. Check the
        // separate green army control before examining the two actions.
        var footer = Region(16, 498, 94, 37);
        if (footer.Green < 1000 || footer.White < 100) return null;
        var left = Region(35, 351, 170, 54);
        if (left.Gold < 4200 || left.White < 300) return null;
        var right = Region(266, 351, 170, 54);
        return right.White >= 180 && (right.Gold >= 4200 || right.Grey >= 4600)
            ? "Possible match selection" : null;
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

    // Only the native shape can be accepted without inspecting the pixels.
    internal static bool Fits(int w, int h) => StrategyViewport.NativeShape(w, h);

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
        if (!StrategyViewport.CanContain(w, h))
            throw new InvalidDataException();
        var bitmap = new FormatConvertedBitmap(frame, PixelFormats.Bgra32, null, 0);
        var src = new byte[4 * w * h];
        bitmap.CopyPixels(src, 4 * w, 0);
        if (w == Width && h == Height) return src;
        return Normalize(src, w, h, new byte[4 * Width * Height]);
    }

    internal static byte[] Normalize(byte[] src, int w, int h, byte[] pixels)
    {
        var viewport = StrategyViewport.Resolve(src, w, h, null);
        if (viewport == null || src.Length != 4 * w * h) throw new InvalidDataException();
        viewport.Normalize(src, pixels);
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
            scan.Menu = scan.home ? "Home village" : MenuHint(pixels);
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
