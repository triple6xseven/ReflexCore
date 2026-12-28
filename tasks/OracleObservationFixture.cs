using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using ReflexCore.Studio;
using ReflexCore.Vision;
using Forms = System.Windows.Forms;

// The second process owns its own pixels. No keyboard, pointer or other windows
// are used to stimulate the test. Its only control pipe is inherited stdin.
static partial class OracleObservationFixture
{
    [System.Runtime.InteropServices.DllImport("user32.dll")]
    static extern int GetWindowLong(IntPtr window, int index);

    [System.Runtime.InteropServices.StructLayout(System.Runtime.InteropServices.LayoutKind.Sequential)]
    struct Bounds { public int Left, Top, Right, Bottom; }
    [System.Runtime.InteropServices.DllImport("user32.dll")]
    static extern bool GetWindowRect(IntPtr window, out Bounds edges);
    [System.Runtime.InteropServices.DllImport("user32.dll")]
    static extern IntPtr WindowFromPoint(System.Drawing.Point pixel);
    [System.Runtime.InteropServices.DllImport("user32.dll")]
    static extern IntPtr GetAncestor(IntPtr window, int flags);
    [System.Runtime.InteropServices.DllImport("user32.dll")]
    static extern IntPtr GetWindow(IntPtr window, int relation);
    static int exposedEdges;
    static Dictionary<IntPtr, Bounds> RimPositions()
    {
        var result = new Dictionary<IntPtr, Bounds>();
        foreach (var light in PresentationSource.CurrentSources.OfType<System.Windows.Interop.HwndSource>()
            .Where(s => s.RootVisual is DrawingVisual))
        {
            Require(GetWindowRect(light.Handle, out var r), "Missing surface");
            // The four 19 px half-widths move with the test window. The
            // pointer and the optional display lighting move independently.
            if (Math.Min(r.Right - r.Left, r.Bottom - r.Top) == 38) result.Add(light.Handle, r);
        }
        return result;
    }

    static int LightCount(IntPtr source = default)
    {
        const int flags = 0x08000000 | 0x80000 | 0x80 | 0x20; // non-activating, layered, tool, transparent
        var lights = PresentationSource.CurrentSources.OfType<System.Windows.Interop.HwndSource>()
            .Where(s => s.RootVisual is DrawingVisual).ToArray();
        foreach (var light in lights)
        {
            Require((GetWindowLong(light.Handle, -20) & flags) == flags, "Capture light intercepts input");
            if (source == IntPtr.Zero) continue;
            Require(GetWindowRect(light.Handle, out var edges), "Lost light");
            // Check the center of each strip without moving the pointer.
            var pixel = new System.Drawing.Point((edges.Left + edges.Right) / 2, (edges.Top + edges.Bottom) / 2);
            var hit = GetAncestor(WindowFromPoint(pixel), 2);
            Require(lights.All(s => s.Handle != hit), "Capture light was a hit target");
            if (hit == source) ++exposedEdges;
        }
        return lights.Length;
    }

    // Exercise the real pointer artwork without touching the live cursor or
    // capturing the desktop. Read back only our own transparent drawing.
    static void CheckPointerArt()
    {
        var glow = typeof(StudioWindow).Assembly.GetType("ReflexCore.Studio.OracleGlow", true);
        const BindingFlags flags = BindingFlags.Static | BindingFlags.NonPublic;
        int spot = (int)glow.GetField("Spot", flags).GetRawConstantValue();
        int side = 2 * spot;
        byte[] Draw(string name, params object[] args)
        {
            var visual = new DrawingVisual();
            using (var dc = visual.RenderOpen())
                glow.GetMethod(name, flags).Invoke(null, new object[] { dc }.Concat(args).ToArray());
            var image = new RenderTargetBitmap(side, side, 96, 96, PixelFormats.Pbgra32);
            image.Render(visual);
            var pixels = new byte[4 * side * side];
            image.CopyPixels(pixels, 4 * side, 0);
            return pixels;
        }
        int Alpha(byte[] p, int dx, int dy) => p[4 * (side * (spot + dy) + spot + dx) + 3];
        var rest = Draw("PaintCursor", 0d, false);
        var down = Draw("PaintCursor", 0d, true);
        var fade = Draw("PaintCursor", .55, false);
        var edges = Draw("PaintEdges", new Rect(0, 0, side, side), 18d);
        var sun = Draw("Paint", new Rect(20, 20, side - 40, side - 40), 1d);
        Require(Alpha(sun, 0, 0) == 0 && Alpha(sun, 0, -40) is > 100 and < 230 &&
            Alpha(sun, 0, -40) > Alpha(sun, 0, -47), "Sun acquired an opaque stroke or lost its falloff");
        Require(Alpha(sun, 0, -40) > Alpha(sun, -17, -40) + 60 &&
            Alpha(sun, 0, -40) > Alpha(sun, 18, -40) + 60 &&
            Alpha(sun, 0, -34) > 20 && Alpha(sun, 0, -59) == 0,
            "Sun became a continuous rectangular line instead of separate pools of light");
        foreach (var art in new[] { sun, edges, rest, down, fade })
            for (int i = 0; i < art.Length; i += 4)
            {
                int b = art[i], g = art[i + 1], r = art[i + 2], alpha = art[i + 3];
                if (alpha >= 48 && (r - g) * 255 > alpha * 70 && (r - b) * 255 > alpha * 50)
                    throw new Exception("Red pixels in Sun, advanced lighting or cursor");
            }
        Require(Alpha(rest, 0, 0) <= 8 && Alpha(rest, 13, 0) is > 36 and < 90 &&
            Alpha(rest, 3, 0) > 40 && Alpha(rest, 13, 0) >= Alpha(rest, 21, 0) &&
            Alpha(rest, 21, 0) > Alpha(rest, 33, 0) && Alpha(rest, 39, 0) == 0,
            "Pointer obscures the target or has a hollow or abrupt halo");
        Require(Alpha(down, 8, 0) > Alpha(rest, 8, 0) + 18 &&
            Alpha(fade, 23, 0) > Alpha(rest, 23, 0) + 15, "Missing pointer press or fading light");
        Require(Alpha(edges, 0, 0) == 0 && Alpha(edges, -spot, -26) > 85 &&
            Alpha(edges, 0, spot - 1) > 75 && Alpha(edges, 16, -spot) > 65 &&
            Alpha(edges, spot - 1, 41) > 85, "Screen light did not stay on all four edges");
    }

    static bool StartPinned => !FieldTrial && !SystemParameters.HighContrast;

    static bool Band(IntPtr source, bool pinned)
    {
        var surfaces = PresentationSource.CurrentSources.OfType<System.Windows.Interop.HwndSource>()
            .Where(s => s.RootVisual is DrawingVisual).ToArray();
        bool Pinned(IntPtr hwnd) => (GetWindowLong(hwnd, -20) & 8) != 0;
        return Pinned(source) == pinned && RimPositions().Count == 4 && surfaces.All(s => Pinned(s.Handle));
    }

    static async Task CheckPinnedPeer()
    {
        var lights = PresentationSource.CurrentSources.OfType<System.Windows.Interop.HwndSource>()
            .Where(s => s.RootVisual is DrawingVisual).ToArray();
        var strips = lights.Where(s => GetWindowRect(s.Handle, out var r) &&
            Math.Min(r.Right - r.Left, r.Bottom - r.Top) != 120).ToArray();
        Require(strips.Length == 8, "Sun lost its display or window strips");
        var panel = new Window { Width = 160, Height = 110, Topmost = true,
            ShowInTaskbar = false, ShowActivated = false, WindowStyle = WindowStyle.None,
            Background = Brushes.MidnightBlue, Left = 0, Top = 0 };
        try
        {
            panel.Show();
            var handle = new System.Windows.Interop.WindowInteropHelper(panel).Handle;
            bool AbovePanel()
            {
                var missing = new HashSet<IntPtr>(strips.Select(s => s.Handle));
                var p = handle;
                for (int i = 0; i < 128 && p != IntPtr.Zero && missing.Count > 0; i++)
                {
                    p = GetWindow(p, 3); // GW_HWNDPREV
                    missing.Remove(p);
                }
                return missing.Count == 0;
            }
            await Until(AbovePanel, "Pinned status window covered Sun");
            Require(panel.Topmost && strips.All(s => !s.IsDisposed), "The light changed its peer or recreated its strips");
        }
        finally { panel.Close(); }
    }

    // Sample only the preview's own transparent visual, never the desktop.
    static async Task CheckDrift()
    {
        var strip = PresentationSource.CurrentSources.OfType<System.Windows.Interop.HwndSource>()
            .Where(s => s.RootVisual is DrawingVisual && GetWindowRect(s.Handle, out var r) &&
                r.Right - r.Left > r.Bottom - r.Top && r.Bottom - r.Top != 38).First();
        var light = strip.RootVisual;
        Require(GetWindowRect(strip.Handle, out var r), "No preview bounds");
        byte[] Sample()
        {
            var frame = new RenderTargetBitmap(r.Right - r.Left, r.Bottom - r.Top, 96, 96, PixelFormats.Pbgra32);
            frame.Render(light);
            var px = new byte[frame.PixelWidth * frame.PixelHeight * 4];
            frame.CopyPixels(px, frame.PixelWidth * 4, 0);
            return px;
        }
        var before = Sample();
        await Task.Delay(750);
        var after = Sample();
        int changed = 0;
        for (int k = 3; k < after.Length; k += 4)
            if (before[k] != after[k]) ++changed;
        Require(changed > 20 && strip.RootVisual == light, "Advanced Sun is static or replacing its visual");
    }

    sealed class Surface : Forms.Form
    {
        // Publish each test frame atomically. Capturing a background erase
        // between the caption and its number is a real observation gap.
        internal Surface() { DoubleBuffered = true; }
        // An inactive app cannot reliably raise a window after showing it.
        // Create the test target pinned, then lower it during capture.
        protected override Forms.CreateParams CreateParams
        {
            get
            {
                var style = base.CreateParams;
                if (TopMost) style.ExStyle |= 0x8; // WS_EX_TOPMOST
                return style;
            }
        }
        protected override bool ShowWithoutActivation => true;
        bool alternate;
        internal int Stage;
        protected override void OnPaint(Forms.PaintEventArgs e)
        {
            base.OnPaint(e);
            if (Stage is >= 10 and <= 23)
            {
                // Independent anonymous geometry. No real window, game asset
                // or imported observation is used to manufacture a proposal.
                e.Graphics.Clear(System.Drawing.Color.FromArgb(112,139,60));
                using var rim = new System.Drawing.SolidBrush(System.Drawing.Color.FromArgb(160,95,46));
                bool preview = Stage is 12 or 16 or 17;
                for (int y = 68; (Stage < 13 || preview) && y < 403; y++)
                {
                    int radius = 670 - Math.Abs(235-y)*4;
                    int left = Math.Max(0, (radius-4+2)/3), right = (radius+4)/3;
                    e.Graphics.FillRectangle(rim,480-right,y,right-left+1,1);
                    e.Graphics.FillRectangle(rim,480+left,y,right-left+1,1);
                }
                foreach (int x in new[] { 360, 430, 510, 580 })
                    foreach (int y in new[] { 180, 260 })
                        for (int i = 0; i < 30; i += 4)
                            e.Graphics.FillRectangle(System.Drawing.Brushes.White,x+i,y,2,30);
                for (int i = 100; i < 580; i += 60)
                    e.Graphics.FillRectangle(System.Drawing.Brushes.White,i,468,2,60);
                if (Stage != 10)
                {
                    // Remove the opening rim during play. The slot guide
                    // and a second counter must still be visible.
                    using var title = new System.Drawing.Font("Segoe UI", 26, System.Drawing.FontStyle.Bold, System.Drawing.GraphicsUnit.Pixel);
                    using var slot = new System.Drawing.Font("Segoe UI", 19, System.Drawing.FontStyle.Bold, System.Drawing.GraphicsUnit.Pixel);
                    e.Graphics.TextRenderingHint = System.Drawing.Text.TextRenderingHint.AntiAliasGridFit;
                    e.Graphics.FillRectangle(System.Drawing.Brushes.Black, 240, 14, 480, 48);
                    e.Graphics.DrawString(Stage == 11 ? "My Army   Saved" : preview ? "Battle starts in" : "Battle ends in",
                        title, System.Drawing.Brushes.White, 365, 18);
                    e.Graphics.FillRectangle(System.Drawing.Brushes.Black, 102, 470, 58, 52);
                    string count = Stage switch {
                        16 or 17 or 18 => "x2", 20 or 21 => "x10", 22 or 23 => "x8",
                        >= 14 => "x12", _ => "x27"
                    };
                    e.Graphics.DrawString(count, slot, System.Drawing.Brushes.White, 109, 480);
                    e.Graphics.FillRectangle(System.Drawing.Brushes.Black, 282, 470, 58, 52);
                    e.Graphics.DrawString(Stage == 16 ? "x2" : "x27", slot, System.Drawing.Brushes.White, 289, 480);
                    if (Stage is >= 13 and <= 15 or >= 18)
                    {
                        e.Graphics.FillRectangle(System.Drawing.Brushes.Black, 712, 350, 248, 92);
                        e.Graphics.DrawString("Overall Damage", title, System.Drawing.Brushes.White, 723, 352);
                        string percent = Stage switch {
                            13 => "20%", 14 => "30%", 15 => "32%", 19 or 20 => "34%",
                            21 or 22 => "36%", _ => "38%"
                        };
                        e.Graphics.DrawString(percent,
                            Stage == 13 ? title : slot, System.Drawing.Brushes.White, 809, 395);
                    }
                }
            }
            e.Graphics.FillRectangle(alternate ? System.Drawing.Brushes.Coral : System.Drawing.Brushes.White, 4, 4, 24, 24);
            alternate = !alternate;
            if (Stage is 0 or >= 10) return;
            if (Stage is >= 7 and <= 9) { PaintFields(e.Graphics, Stage); return; }
            if (Stage is 4 or 5 or 6)
            {
                e.Graphics.FillRectangle(System.Drawing.Brushes.MidnightBlue, 24, 128, 386, 98);
                using var quantity = new System.Drawing.Font("Segoe UI", 18, System.Drawing.FontStyle.Bold, System.Drawing.GraphicsUnit.Pixel);
                using var small = new System.Drawing.Font("Segoe UI", 19, System.Drawing.FontStyle.Bold, System.Drawing.GraphicsUnit.Pixel);
                e.Graphics.TextRenderingHint = System.Drawing.Text.TextRenderingHint.AntiAliasGridFit;
                e.Graphics.DrawString(Stage == 4 ? "x27" : Stage == 5 ? "x12" : "42", quantity, System.Drawing.Brushes.White, 46, 148);
                e.Graphics.DrawString(Stage == 4 ? "82%" : Stage == 5 ? "46%" : "0", small, System.Drawing.Brushes.White, 206, 148);
                return;
            }
            int textLeft = Stage == 1 ? 32 : 98;
            int textTop = Stage == 1 ? 34 : 174;
            e.Graphics.FillRectangle(System.Drawing.Brushes.MidnightBlue, textLeft, textTop, 275, 60);
            using var font = new System.Drawing.Font("Segoe UI", 26, System.Drawing.FontStyle.Bold, System.Drawing.GraphicsUnit.Pixel);
            e.Graphics.DrawString(Stage == 1 ? "READY 125" : Stage == 2 ? "PAUSED 938" : "RECONNECT", font, System.Drawing.Brushes.White, textLeft + 12, textTop + 9);
        }
    }

    static void Paint()
    {
        using var field = new Surface { Text = "Owned observation test", ShowInTaskbar = false,
            TopMost = StartPinned, ClientSize = new System.Drawing.Size(336, 240),
            BackColor = StartPinned ? System.Drawing.Color.FromArgb(86, 135, 205) : System.Drawing.Color.FromArgb(33, 166, 119) };
        var command = Task.Run(() => Console.ReadLine());
        using var timer = new Forms.Timer { Interval = 60 };
        bool idle = false;
        timer.Tick += (_, _) =>
        {
            if (!idle) field.Invalidate();
            if (!command.IsCompleted) return;
            switch (command.GetAwaiter().GetResult())
            {
                case "shift":
                    var screen = Forms.Screen.FromControl(field).WorkingArea;
                    int dx = field.Left + field.Width / 2 < screen.Left + screen.Width / 2 ? 63 : -63;
                    field.Location = new System.Drawing.Point(field.Left + dx, field.Top);
                    break;
                case "idle": idle = true; break;
                case "active": idle = false; break;
                case "unpin":
                    field.TopMost = false;
                    field.BackColor = System.Drawing.Color.FromArgb(33, 166, 119);
                    break;
                case "labels": field.Stage = 1; break;
                case "blank": field.Stage = 0; break;
                case "routes": field.Stage = 10; field.ClientSize = new System.Drawing.Size(960, 540); break;
                case "army": field.Stage = 11; break;
                case "quantities": field.Stage = 17; field.ClientSize = new System.Drawing.Size(960, 540); break;
                case "preview": field.Stage = 12; break;
                case "small": field.Stage = 16; break;
                case "running": field.Stage = 13; break;
                case "advance": field.Stage = 14; break;
                case "slow": field.Stage = 15; break;
                case "remaining": field.Stage = 18; break;
                case "gain": field.Stage = 19; break;
                case "spend": field.Stage = 20; break;
                case "late-rise": field.Stage = 21; break;
                case "smaller": field.Stage = 22; break;
                case "early-rise": field.Stage = 23; break;
                case "next": field.Stage = 2; field.ClientSize = new System.Drawing.Size(488, 268); break;
                case "prompt": field.Stage = 3; break;
                case "first-count": field.Stage = 4; break;
                case "changed-count": field.Stage = 5; break;
                case "bare": field.Stage = 6; break;
                case "fields": field.Stage = 7; break;
                case "permuted": field.Stage = 8; break;
                case "absent": field.Stage = 9; break;
                case "resize":
                    field.ClientSize = new System.Drawing.Size(488, 268);
                    field.BackColor = System.Drawing.Color.FromArgb(218, 91, 56);
                    break;
                case "minimize": field.WindowState = Forms.FormWindowState.Minimized; break;
                case "restore": field.WindowState = Forms.FormWindowState.Normal; break;
                default: field.Close(); return;
            }
            command = Task.Run(() => Console.ReadLine());
        };
        timer.Start();
        Forms.Application.Run(field);
    }

    [STAThread]
    static int Main(string[] args)
    {
        try
        {
            string root = Environment.CurrentDirectory;
            string profile = Path.Combine(root, "profile");
            Require(args.Length >= 3 && Guid.TryParseExact(args[2], "N", out _) &&
                Path.GetFileName(root) == "oracle-window-" + args[2] &&
                File.ReadAllText(Path.Combine(root, ".owner")) == args[2] &&
                new[] { "APPDATA", "TEMP", "TMP" }.All(k => Environment.GetEnvironmentVariable(k) == profile) &&
                Environment.GetEnvironmentVariable("LOCALAPPDATA") == (ModelTrial
                    ? Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData) : profile) &&
                Environment.GetEnvironmentVariable("REFLEXCORE_FILE_INTELLIGENCE_DISABLED") == "1" &&
                Environment.GetEnvironmentVariable("REFLEXCORE_COMPANION_DIRECTORY") == Path.Combine(profile, "companion"),
                "Requires a fresh test profile.");
            if (args.Length == 4 && args[3] == "paint") { Paint(); return 0; }
            Console.OutputEncoding = new System.Text.UTF8Encoding(false);
            var assembly = Assembly.LoadFrom(args[0]);
            AppDomain.CurrentDomain.AssemblyResolve += (_, e) => e.Name == assembly.FullName ? assembly : null;
            Thread.CurrentThread.CurrentCulture = CultureInfo.InvariantCulture;
            Run(args);
            return 0;
        }
        catch (Exception ex) { Console.Error.WriteLine(ex); return 1; }
    }

    static void Require(bool ok, string error)
    {
        if (!ok) throw new InvalidOperationException(error);
    }

    static IEnumerable<DependencyObject> Tree(DependencyObject root)
    {
        yield return root;
        for (int i = 0; i < VisualTreeHelper.GetChildrenCount(root); i++)
            foreach (var child in Tree(VisualTreeHelper.GetChild(root, i))) yield return child;
    }

    static async Task Until(Func<bool> ready, string condition)
    {
        var clock = Stopwatch.StartNew();
        while (!ready())
        {
            if (clock.ElapsedMilliseconds > 7000) throw new TimeoutException(condition);
            await Task.Delay(35);
        }
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    static void Run(string[] args)
    {
        var app = new Application { ShutdownMode = ShutdownMode.OnExplicitShutdown };
        using var tabs = new Forms.TabControl();
        for (int i = 0; i < 8; i++) tabs.TabPages.Add(new Forms.TabPage());
        using var field = Process.Start(new ProcessStartInfo {
            FileName = Assembly.GetExecutingAssembly().Location,
            Arguments = $"\"{args[0]}\" \"{args[1]}\" {args[2]} paint",
            UseShellExecute = false, CreateNoWindow = true, RedirectStandardInput = true
        });
        Exception failure = null;
        try
        {
            field.StandardInput.AutoFlush = true;
            bool headerStop = false;
            var window = new StudioWindow(tabs, "", _ => { }, () => headerStop = true, () => "Idle", args[1])
            { ShowActivated = false, ShowInTaskbar = false, Width = FieldTrial ? 1100 : 830, Height = FieldTrial ? 760 : 605 };
            window.ContentRendered += async (_, _) =>
            {
                try { await Exercise(window, field, () => headerStop); }
                catch (Exception ex) { failure = ex; }
                finally { window.Close(); app.Shutdown(); }
            };
            app.Run(window);
            if (failure != null) System.Runtime.ExceptionServices.ExceptionDispatchInfo.Capture(failure).Throw();
        }
        finally
        {
            field.StandardInput.Close();
            if (!field.WaitForExit(3000)) { field.Kill(); field.WaitForExit(); }
        }
    }

    static async Task Exercise(StudioWindow window, Process child, Func<bool> headerStopped)
    {
        IEnumerable<T> Visible<T>(string name) where T : UIElement => Tree(window).OfType<T>()
            .Where(e => e.IsVisible && (AutomationProperties.GetName(e) == name || AutomationProperties.GetAutomationId(e) == name));
        T Named<T>(string name) where T : UIElement => Visible<T>(name).SingleOrDefault()
            ?? throw new InvalidOperationException($"Missing visible {typeof(T).Name}: {name}");
        void Click(string name)
        {
            var button = Named<Button>(name);
            Require(button.IsEnabled, "Disabled " + name);
            button.BringIntoView();
            button.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
            window.UpdateLayout();
        }
        await Task.Delay(150);
        Click("Project Oracle");
        var list = Named<ComboBox>("Window to observe");
        var image = Named<Image>("Selected window preview");
        var sharing = Named<Button>("Share buttons…");
        var start = Named<Button>("Start observation");
        var stop = Named<Button>("Stop observation");
        Require(!start.IsEnabled && !stop.IsEnabled && image.Source == null, "Implicit capture");
        Click("Refresh windows");
        VisionWindowSource Owned() => list.Items.OfType<VisionWindowSource>()
            .SingleOrDefault(x => x.Pid == child.Id && x.CreationFileTime == child.StartTime.ToUniversalTime().ToFileTimeUtc());
        if (Owned() == null)
        {
            await Task.Delay(700);
            Click("Refresh windows");
        }
        list.SelectedItem = Owned() ?? throw new Exception("Test surface was not offered.");
        bool Match(byte r, byte g, byte b)
        {
            if (image.Source is not WriteableBitmap map) return false;
            var pixel = new byte[4];
            map.CopyPixels(new Int32Rect(map.PixelWidth / 2, map.PixelHeight / 2, 1, 1), pixel, 4, 0);
            return Math.Abs(pixel[0] - b) <= 3 && Math.Abs(pixel[1] - g) <= 3 && Math.Abs(pixel[2] - r) <= 3;
        }
        bool Red() => Match(218, 91, 56);
        void Stopped() => Require(!stop.IsEnabled && list.IsEnabled && image.Source == null && LightCount() == 0,
            "Stale image, light or controls");
        var read = Named<CheckBox>("Read text");
        bool recognize = Environment.GetEnvironmentVariable("RC_ORACLE_FIXTURE_OCR") == "1";
        Require(read.IsChecked != true, "Text reading was not opt-in");
        var clock = Stopwatch.StartNew();
        Click("Start observation");
        await Until(() => StartPinned ? Match(86, 135, 205) : Match(33, 166, 119), "No initial WPF pixel");
        var firstMs = clock.ElapsedMilliseconds;
        Require(Named<Button>("Share frame info…") == sharing &&
            AutomationProperties.GetName(sharing) == sharing.Content as string, "Inconsistent frame action");
        bool lights = !SystemParameters.HighContrast;
        void CheckLight()
        {
            int count = LightCount(Owned().Window);
            Require(lights ? RimPositions().Count == 4 && count is 4 or 5 or 8 or 9 : count == 0,
                $"Expected a full window glow with optional display and cursor lighting. Found {count} surfaces.");
        }
        CheckLight();
        if (FieldTrial)
        {
            await CheckFields(window, child, read, Click, firstMs);
            Stopped();
            return;
        }
        CheckPointerArt();
        if (lights)
        {
            var surface = Owned().Window;
            await Until(() => Band(surface, true), "Source and light were not pinned together");
            CheckLight();
            child.StandardInput.WriteLine("unpin");
            await Until(() => Band(surface, false) && Match(33, 166, 119),
                "Unpinning the source lowered the light or lost its frame");
            await CheckPinnedPeer();
            CheckLight();
        }
        await Until(() => Named<TextBlock>("Observation resources").Text.Contains("MiB"), "Missing resource measurement");
        var history = Named<TextBlock>("Observation timeline");
        Require(Named<TextBlock>("Observation frame").Text.Contains("Age ") &&
            Named<TextBlock>("Observation geometry").Text.Contains(" DPI"), "Missing capture metadata");
        // The first WGC bitmap may arrive before the first arranged layout.
        await Until(() => image.IsVisible && image.IsMeasureValid && image.IsArrangeValid &&
            image.ActualWidth > 100 && image.ActualHeight > 70, "Small preview never settled");
        Require(!list.IsEnabled && !start.IsEnabled && stop.IsEnabled,
            "Small window could not present the observation");
        long firstOcrMs = -1, trackedMs = -1, trialMs = -1, stackMs = -1, timingMs = -1;
        TextBlock locations = null;
        bool heldPrompt = false, verifiedCounters = false, fieldReview = false, compared = false, phaseAware = false;
        bool forecastChecked = false, changeChecked = false, capacityChecked = false, trialChecked = false, trialLayoutPending = false;
        bool followChecked = false, adaptiveChecked = false, reserveChecked = false;
        bool automaticChecked = false, whatIfChecked = false, openingChecked = false, continuedChecked = false;
        bool responseChecked = false;
        int priorWait = 0, laterWait = 0, earlyWait = 0;
        bool timingChecked = false;
        int reopenedLimit = -1;
        long adaptiveMs = -1, automaticMs = -1;
        int? frozenPercent = null;
        int coverage = 0;
        Canvas outlines = null;
        TextBlock words = null;
        // Count high-contrast ink in the known paint region independently of
        // WinRT's reported rectangles. Coordinates alone missed a rotated box.
        int Covered(int x, int y)
        {
            if (image.Source is not WriteableBitmap map) return 0;
            var region = new Int32Rect(x, y, 275, 60);
            int stride = region.Width * 4;
            var px = new byte[region.Height * stride];
            map.CopyPixels(region, px, stride, 0);
            var boxes = outlines.Children.OfType<Border>().Select(b => new Rect(Canvas.GetLeft(b),
                Canvas.GetTop(b), b.Width, b.Height)).ToArray();
            int total = 0, matched = 0;
            for (int j = 0; j < px.Length; j += 4)
            {
                if (Math.Min(px[j], Math.Min(px[j + 1], px[j + 2])) < 225) continue;
                total++;
                if (boxes.Any(b => b.Contains(x + 0.5 + (j % stride) / 4, y + 0.5 + j / stride))) matched++;
            }
            return total < 200 ? 0 : 100 * matched / total;
        }
        bool Reading(string expected, string counter, double x, double y)
        {
            if (outlines == null || words == null || !words.Text.Contains(expected) || !words.Text.Contains(counter)) return false;
            var bounds = outlines.Children.OfType<Border>().ToArray();
            return bounds.Length >= 2 && bounds.All(b => Canvas.GetLeft(b) >= 0 && Canvas.GetTop(b) >= 0 &&
                Canvas.GetLeft(b) + b.Width <= outlines.Width && Canvas.GetTop(b) + b.Height <= outlines.Height) &&
                bounds.Any(b => Canvas.GetLeft(b) >= x && Canvas.GetLeft(b) < x + 48 && b.Width > 48 &&
                    Canvas.GetTop(b) >= y && Canvas.GetTop(b) + b.Height <= y + 60);
        }
        if (recognize)
        {
            child.StandardInput.WriteLine("labels");
            await Task.Delay(180);
            long clicked = clock.ElapsedMilliseconds;
            read.IsChecked = true;
            var light = Named<CheckBox>("Light on dark");
            light.IsChecked = true;
            outlines = Tree(window).OfType<Canvas>().Single(c => AutomationProperties.GetAutomationId(c) == "OCR boxes");
            words = Tree(window).OfType<TextBlock>().Single(c => AutomationProperties.GetAutomationId(c) == "OCR text");
            try { await Until(() => Reading("READY", "125", 32, 34), "Missing independent first label or bounds"); }
            catch (TimeoutException ex) { throw new Exception(Named<TextBlock>("OCR status").Text + " [" + words.Text + "]", ex); }
            firstOcrMs = clock.ElapsedMilliseconds - clicked;
            coverage = Covered(32, 34);
            Require(coverage >= 90, "Projected coverage below 90%");
            var inspect = Named<CheckBox>("World State");
            Require(inspect.IsChecked != true, "Inspector was already open");
            inspect.IsChecked = true;
            window.UpdateLayout();
            locations = Named<TextBlock>("Layout words");
            var changes = Named<TextBlock>("Layout status");
            await Until(() => locations.Text.Contains("Top left · READY") && locations.Text.Contains("125 · number?") &&
                changes.Text.Contains("2 repeated"), "No consecutive layout match");
            trackedMs = clock.ElapsedMilliseconds - clicked;
            Require(stop.IsVisible && image.ActualWidth >= 90 && image.ActualHeight >= 55 &&
                locations.ActualWidth >= 100, "Inspector displaced preview or Stop");
            var focus = Named<Expander>("Find a field");
            Require(!focus.IsExpanded, "Implicit model review");
            focus.IsExpanded = true;
            window.UpdateLayout();
            var goal = Named<ComboBox>("Field goal");
            var offer = Named<TextBlock>("Reviewed fields");
            var response = Named<TextBlock>("Local field proposal");
            bool Offered() => Tree(window).OfType<Button>().Any(b => b.IsVisible &&
                b.IsEnabled && AutomationProperties.GetName(b) == "Ask local model");
            Require(!Offered(), "No review yet");
            Click("Review fields");
            Require(Offered() && offer.Text.Contains("1. READY · number") && !offer.Text.Contains("125") &&
                response.Text == "" && stop.IsVisible, "Expected a reviewed label without the observed value");
            goal.SelectedIndex = 1;
            Require(!Offered() && offer.Text == "", "Changed objective retained consent");
            Click("Review fields");
            Require(Offered() && image.ActualWidth >= 90 && stop.IsVisible, "Review displaced preview");
            child.StandardInput.WriteLine("blank");
            // A stable empty reading has an explicit message. A transient reset
            // can have empty strings even while the old pixels are still shown.
            bool FieldCleared()
            {
                if (image.Source is not WriteableBitmap frame || frame.PixelWidth < 307 || frame.PixelHeight < 94) return false;
                var sample = new byte[4];
                frame.CopyPixels(new Int32Rect(36, 38, 1, 1), sample, 4, 0);
                return Math.Abs(sample[0] - 119) <= 3 && Math.Abs(sample[1] - 166) <= 3 && Math.Abs(sample[2] - 33) <= 3;
            }
            await Until(() => FieldCleared() && outlines.Children.Count == 0 && words.Text == "" &&
                locations.Text == "No matching words in view.", "No confirmed blank reading after the field changed");
            Require(!Offered() && offer.Text == "", "Changed source retained consent");
            focus.IsExpanded = false;
            fieldReview = true;
        }
        var before = (BitmapSource)image.Source;
        child.StandardInput.WriteLine("resize");
        await Until(() => Red() && ((BitmapSource)image.Source).PixelWidth != before.PixelWidth, "No resized pixels");
        if (recognize)
        {
            child.StandardInput.WriteLine("next");
            try { await Until(() => Reading("PAUSED", "938", 98, 174), "Missing resized reading"); }
            catch (TimeoutException ex) { throw new Exception(Named<TextBlock>("OCR status").Text + " [" + words.Text + "]", ex); }
            Require(!words.Text.Contains("125") && !words.Text.Contains("READY") && !locations.Text.Contains("READY") &&
                locations.Text.Contains("938") && Covered(98, 174) >= 90, "Prior geometry leaked or ink was missed");
            var changes = Named<TextBlock>("Layout status");
            child.StandardInput.WriteLine("prompt");
            await Until(() => words.Text.Contains("RECONNECT") && changes.Text.Contains("Possible reconnect prompt.") &&
                !locations.Text.Contains("938") && locations.Text.Contains("1 read"), "Prompt carried prior links");
            heldPrompt = Covered(98, 174) >= 90;
            Require(heldPrompt && stop.IsEnabled && !start.IsEnabled, "Prompt was not observed independently");
            var small = Named<CheckBox>("Small counters");
            Require(small.IsVisible && small.IsChecked != true, "Counters must be optional");
            child.StandardInput.WriteLine("first-count");
            small.IsChecked = true;
            Require(!Named<CheckBox>("Light on dark").IsEnabled && words.Text.Length == 0 &&
                locations.Text.Length == 0 && outlines.Children.Count == 0, "Previous reader leaked");
            bool Positioned(int x) => outlines.Children.OfType<Border>().Any(b =>
                Canvas.GetLeft(b) >= x && Canvas.GetLeft(b) + b.Width <= x + 54 &&
                Canvas.GetTop(b) >= 148 && Canvas.GetTop(b) + b.Height <= 177 && b.Width > 20);
            await Until(() => words.Text.Contains("x27") && words.Text.Contains("82%") && Positioned(46) && Positioned(206) &&
                !words.Text.Contains("RECONNECT"), "Missing first small quantity");
            child.StandardInput.WriteLine("changed-count");
            await Until(() => words.Text.Contains("x12") && words.Text.Contains("46%") &&
                !locations.Text.Contains("x27") && !words.Text.Contains("82%") &&
                Positioned(46) && Positioned(206), "Counter change or source coordinates failed");
            child.StandardInput.WriteLine("bare");
            await Until(() => words.Text.Length == 0 && outlines.Children.Count == 0 &&
                locations.Text.Contains("No small bright counters"), "Bare digits became counters");
            verifiedCounters = stop.IsVisible && stop.IsEnabled && image.ActualWidth >= 90;
            small.IsChecked = false;
            Require(verifiedCounters && Named<CheckBox>("Light on dark").IsEnabled, "Could not return to full text");
            var compare = Named<CheckBox>("Compare routes");
            Require(compare.IsChecked != true && compare.IsEnabled, "Route estimates must be opt-in");
            var forecast = Tree(window).OfType<TextBlock>().Single(c => AutomationProperties.GetAutomationId(c) == "Field outlook");
            compare.IsChecked = true;
            var map = Tree(window).OfType<FrameworkElement>().Single(c => AutomationProperties.GetAutomationId(c) == "Route map");
            child.StandardInput.WriteLine("routes");
            try { await Until(() => forecast.IsVisible && forecast.Text.Contains("Estimated work") &&
                forecast.Text.Contains("Reserve") && forecast.Text.Contains("Delayed") &&
                forecast.Text.Contains("One group stalled") && forecast.ToolTip is string details &&
                details.Contains("If group 1 stalls") && details.Contains("Halfway") &&
                map.IsVisible && map.ActualWidth >= 90, "No reserve comparison or field map"); }
            catch (TimeoutException ex) { throw new Exception(forecast.Text + " " + Named<TextBlock>("OCR status").Text, ex); }
            Require(!small.IsEnabled && stop.IsEnabled, "Conflicting observation modes or Stop unavailable");
            Require(image.ActualWidth >= 90, $"Comparison displaced the preview ({image.ActualWidth} x {image.ActualHeight})");
            var meterChanges = new List<string>();
            string lastSample = "";
            bool Reached(string part)
            {
                var sample = string.Join(",", words.Text.Split(' ').Where(s => s.Contains("%"))) +
                    (forecast.Text.Contains("Overall Damage") ? " seen" : " waiting") +
                    (forecast.Text.Contains("Last interval") ? " forecast" : "");
                if (meterChanges.Count < 24 && sample != lastSample)
                    meterChanges.Add($"{clock.ElapsedMilliseconds} {lastSample = sample}");
                return forecast.Text.Contains(part);
            }
            try
            {
                child.StandardInput.WriteLine("army");
                await Until(() => forecast.Text.Contains("Army screen") && forecast.ToolTip == null &&
                    !map.IsVisible && new[] { "My", "Army", "Saved" }.All(w => System.Text.RegularExpressions.Regex.IsMatch(
                        locations.Text, $@"· {w}\r?\n(?:[2-9]|[1-9][0-9]+) reads", System.Text.RegularExpressions.RegexOptions.IgnoreCase)), "Army menu retained the field");
                child.StandardInput.WriteLine("preview");
                await Until(() => forecast.Text.Contains("planning estimate") && forecast.Text.Contains("Estimated work") &&
                    forecast.Text.Contains("Repeated counts x27  x27") && forecast.Text.Contains("If x27 alone") &&
                    map.IsVisible, "No timed preview with two equal counters and one stack selected");
                child.StandardInput.WriteLine("small");
                await Until(() => forecast.Text.Contains("Repeated counts x2  x2") && forecast.Text.Contains("If x2 alone") &&
                    System.Text.RegularExpressions.Regex.IsMatch(forecast.Text, @"If x2 alone  [NESW]{1,2} 1   ·   Reserve 1 ") &&
                    !forecast.Text.Contains("If x27") && map.IsVisible, "Small inventory failed to limit the number of groups");
                child.StandardInput.WriteLine("preview");
                await Until(() => forecast.Text.Contains("If x27 alone") && !forecast.Text.Contains("If x2 alone") &&
                    forecast.Text.Contains("Repeated counts x27  x27") && map.IsVisible, "Old inventory leaked into the next proposal");
                capacityChecked = true;
                Require(stop.IsVisible && image.ActualWidth >= 90, "Phase label displaced Stop or the field");
                child.StandardInput.WriteLine("running");
                await Until(() => forecast.Text.Contains("Battle in progress") && !map.IsVisible &&
                    forecast.Text.Contains("Overall Damage 20%") && !forecast.Text.Contains("Estimated work") &&
                    !forecast.Text.Contains("alone") &&
                    forecast.Text.Contains("local budget") && forecast.Text.Contains("Repeated counts x27  x27"),
                    "Opening remained or the repeated HUD reading did not appear");
                child.StandardInput.WriteLine("advance");
                await Until(() => forecast.Text.Contains("Bar change  x27 → x12") &&
                    forecast.Text.Contains("Repeated counts x12  x27") && !map.IsVisible,
                    "No confirmed count change after the perimeter disappeared");
                changeChecked = true;
                await Until(() => forecast.Text.Contains("Next view 30% → 30%") && forecast.Text.Contains("Wait · Keep 12") &&
                    forecast.ToolTip is string note && note.Contains("HUD before change 20%") && !map.IsVisible,
                    "No independent view after the counter change");
                await Until(() => forecast.Text.Contains("Next view 30% → 30%") &&
                    forecast.Text.Contains("Test up to 6 · Keep 6") && !map.IsVisible, "A flat interval did not change the reserve proposal");
                Require(forecast.Text.Contains("5s goal") && forecast.ToolTip is string timing &&
                    timing.Contains("five-second goal"), "Missing target before the follow-up");
                followChecked = true;
                await Until(() => Reached("Overall Damage 30%") && forecast.Text.Contains("Recent pace") &&
                    forecast.Text.Contains("Even pace") && forecast.Text.Contains("Last interval +10 pts"), "No frozen forecast after the first complete window");
                string pick = System.Text.RegularExpressions.Regex.Match(forecast.Text,
                    @"Recent pace · (39|40)%").Groups[1].Value;
                Require(pick.Length > 0, "Wrong estimate for a ten-point change in five seconds");
                frozenPercent = int.Parse(pick, CultureInfo.InvariantCulture);
                // Change the meter only after the independent post-decision
                // reading. The frozen goal and offer must survive that change.
                await Until(() => forecast.Text.Contains("5s goal 32% · Read 30%") &&
                    forecast.Text.Contains("Test up to 6 · Keep 6") && forecast.ToolTip is string first &&
                    first.Contains("Next confirmed HUD 30%"), "No initial offer before the rising reading");
                child.StandardInput.WriteLine("slow");
                await Until(() => forecast.Text.Contains("Overall Damage 32%") &&
                    forecast.Text.Contains("Recent pace · " + pick + "%"), "New input rewrote the frozen prediction");
                await Until(() => forecast.Text.Contains("2s recheck · Rising 30% → 32% · Goal 33%") &&
                    forecast.Text.Contains("Keep 12 in reserve") &&
                    forecast.ToolTip is string evidence && evidence.Contains("next confirmed view 30%") &&
                    evidence.Contains("Limit 6 → 0") && evidence.Contains("Next confirmed HUD 30%") &&
                    evidence.Contains("Checked at") && !map.IsVisible && stop.IsVisible && image.ActualWidth >= 90,
                    "No change to the reserve after real progress caught the goal");
                // Compact mode exposes this through Frame details until comparison stops.
                string timeline = history.Text;
                Require(timeline.Contains("Count 27 → 12 · Next 30% → 30%") &&
                    timeline.IndexOf("Count 27", StringComparison.Ordinal) == timeline.LastIndexOf("Count 27", StringComparison.Ordinal) &&
                    timeline.Contains("5s check · Goal 32% · Read ") &&
                    timeline.IndexOf("5s check", StringComparison.Ordinal) == timeline.LastIndexOf("5s check", StringComparison.Ordinal),
                    "Expected one five-second receipt on this source");
                reserveChecked = true;
                await Until(() => Reached("No change · 32%") &&
                    forecast.Text.Contains("Expected " + pick + "% · Read 32% · Switched method") && forecast.ToolTip is string explanation &&
                    explanation.Contains("Method changed."), "Later reading did not change the next method");
                child.StandardInput.WriteLine("routes");
                await Until(() => forecast.Text.Contains("Opening closed") && !map.IsVisible &&
                    !forecast.Text.Contains("Last check") && !forecast.Text.Contains("Overall Damage") &&
                    !forecast.Text.Contains("Next view") && !forecast.Text.Contains("5s goal") && !forecast.Text.Contains("Test up to"),
                    "Removing the timer renewed the opening");
                forecastChecked = true;
                phaseAware = true;
            }
            catch (TimeoutException ex) { throw new Exception(string.Join(", ", meterChanges) + " | " + forecast.Text + " | " + words.Text + " | " + locations.Text, ex); }
            compare.IsChecked = false;
            Require(small.IsEnabled, "Could not return to counters");
            Require(history.IsVisible && history.Text.Contains("5s check · Goal 32%"), "No visible check after comparison");
            Require(forecast.Text.Length == 0 && forecast.Visibility == Visibility.Collapsed &&
                forecast.ToolTip == null && !map.IsVisible, "Stale comparison");
            compared = true;
            child.StandardInput.WriteLine("next");
            await Until(() => Reading("PAUSED", "938", 98, 174) && !locations.Text.Contains("RECONNECT") &&
                !changes.Text.Contains("Possible reconnect"), "Scene after prompt did not recover");
        }
        // Span both the 650 ms freshness deadline and the 3 s health
        // deadline. Heartbeats may keep a light alive, never old pixels.
        // Some compositors continue to deliver valid identical frames.
        child.StandardInput.WriteLine("idle");
        await Task.Delay(1300);
        CheckLight();
        await Task.Delay(2300);
        CheckLight();
        bool staticCleared = image.Source == null;
        if (lights)
        {
            var handle = Owned().Window;
            var strips = RimPositions();
            Require(strips.Count == 4, "Missing rim before move");
            Require(GetWindowRect(handle, out var original), "Missing source before move");
            child.StandardInput.WriteLine("shift");
            await Until(() =>
            {
                if (!GetWindowRect(handle, out var target)) return false;
                int dx = target.Left - original.Left;
                if (dx == 0) return false;
                var now = RimPositions();
                return now.Count == 4 && strips.All(p => now.TryGetValue(p.Key, out var r) &&
                    r.Left == p.Value.Left + dx && r.Right == p.Value.Right + dx &&
                    r.Top == p.Value.Top && r.Bottom == p.Value.Bottom);
            }, "A stationary frame left a stale capture rim after moving");
            CheckLight();
        }
        Require(stop.IsEnabled, "An idle capture ended");
        child.StandardInput.WriteLine("active");
        await Until(Red, "Idle source did not resume");
        CheckLight();
        child.StandardInput.WriteLine("minimize");
        await Until(() => image.Source == null && stop.IsEnabled, "Minimized surface retained");
        if (recognize) Require(outlines.Children.Count == 0 && words.Text == "" && locations.Text == "", "Hidden label retained");
        Require(LightCount() == 0, "Minimized surface retained glow");
        child.StandardInput.WriteLine("restore");
        await Until(Red, "No restore after minimize");
        CheckLight();
        if (recognize) await Until(() => Reading("PAUSED", "938", 98, 174), "No text after restore");
        Click("Stop observation");
        Stopped();
        if (recognize)
        {
            child.StandardInput.WriteLine("quantities");
            Require(read.IsChecked != true, "Field test must also work from a closed reader");
            long trialStart = clock.ElapsedMilliseconds;
            Click("Test this field");
            var routes = Named<CheckBox>("Compare routes");
            Require(read.IsChecked == true && routes.IsChecked == true && !routes.IsEnabled &&
                Named<CheckBox>("Light on dark").IsChecked == true, "Field test did not activate route comparison");
            var status = Named<TextBlock>("Observation status");
            Require(!history.Text.Contains("5s check") && !history.Text.Contains("Count 27"), "New test reused an earlier assessment");
            try { await Until(() => !stop.IsEnabled, "Field test did not finish six views"); }
            catch (TimeoutException ex)
            {
                string ReadLabel(string id) => Tree(window).OfType<TextBlock>()
                    .FirstOrDefault(c => AutomationProperties.GetAutomationId(c) == id)?.Text;
                throw new Exception(string.Join(" | ", status.Text, ReadLabel("Observation geometry"),
                    ReadLabel("OCR status"), ReadLabel("Field outlook"), ReadLabel("OCR text")), ex);
            }
            Stopped();
            // A stopped capture can precede realization of the new scroll content.
            // Wait for the result to be visible without forcing a layout pass.
            Require(status.Text == "Field test complete · Capture off", "Unexpected field stop: " + status.Text);
            var pendingLayout = !Visible<TextBlock>("Next view comparison").Any() || !Visible<ComboBox>("Test view").Any();
            await Until(() => Visible<TextBlock>("Next view comparison").Any() && Visible<ComboBox>("Test view").Any(),
                "The completed field test did not present its result and view selector");
            trialLayoutPending = pendingLayout;
            trialMs = clock.ElapsedMilliseconds - trialStart;
            var totals = Named<TextBlock>("Next view comparison");
            var views = Named<ComboBox>("Test view");
            var mode = Named<ComboBox>("Opening scenario");
            var evidence = Named<TextBlock>("Opening evidence");
            await Until(() => totals.Text.StartsWith("x27 · 0 adjustments") || mode.SelectedIndex == 0,
                "The stable field did not open a decision");
            automaticMs = clock.ElapsedMilliseconds - trialStart;
            Require(mode.SelectedIndex == 4 && views.SelectedIndex == 4 && evidence.Text.Contains("Kept") &&
                evidence.Text.Contains("Next view · Work") && !stop.IsEnabled,
                "No automatic later check on the largest stable count: " + evidence.Text);
            automaticChecked = true;
            mode.SelectedIndex = 0;
            views.SelectedIndex = 5;
            Require(views.Items.Count == 6 && views.SelectedIndex == 5 && totals.Text.Contains("Next views vs fixed") &&
                totals.Text.Contains("4 tied") && totals.Text.Contains("0 unavailable"), "Static field was not an equal comparison: " + totals.Text);
            views.SelectedIndex = 0;
            Require(Tree(window).OfType<TextBlock>().Any(x => x.Text.Contains("First view in this sample")),
                "Could not inspect the initial proposal");

            string[] choices = mode.Items.Cast<string>().ToArray();
            Require(choices.SequenceEqual(new[]{"As observed","Replan now","Wait one view","Only x2","Only x27",
                "What if x2","What if x12","What if x27","What if x60"}),
                "Check repeated quantities and their order: " + string.Join(", ", choices));
            long studyStart = clock.ElapsedMilliseconds;
            mode.SelectedIndex = 3;
            await Until(() => totals.Text.StartsWith("x2 only") || mode.SelectedIndex == 0, "Whole groups did not finish");
            bool TwoAccountedFor() => evidence.Text.Contains("feasible plan") && Tree(window).OfType<TextBlock>()
                .Any(x => System.Text.RegularExpressions.Regex.IsMatch(x.Text, @"^[NESW]{1,2} 1   ·   Reserve 1$"));
            Require(mode.SelectedIndex == 3 && TwoAccountedFor(), "Two units require one held and one assigned: " + totals.Text);
            stackMs = clock.ElapsedMilliseconds - studyStart;
            views.SelectedIndex = 3;
            Require(TwoAccountedFor() && totals.Text.StartsWith("x2 only"), "Changed quantity across test views");
            studyStart = clock.ElapsedMilliseconds;
            mode.SelectedIndex = 2;
            await Until(() => totals.Text.Contains("Next work if waiting") || mode.SelectedIndex == 0, "Timing study did not finish");
            Require(mode.SelectedIndex == 2 && totals.Text.Contains("4 tied") && totals.Text.Contains("0 unavailable"),
                "Static geometry changed between policies: " + totals.Text);
            timingMs = clock.ElapsedMilliseconds - studyStart;
            mode.SelectedIndex = 1;
            Require(views.SelectedIndex == 3 && totals.Text.Contains("4 tied"), "Switching policies changed the view");
            mode.SelectedIndex = 4;
            mode.SelectedIndex = 0;
            await Task.Delay(150);
            Require(mode.SelectedIndex == 0 && totals.Text.Contains("Next views vs fixed"), "A superseded comparison replaced the original");
            mode.SelectedIndex = 4;
            await Until(() => totals.Text.StartsWith("x27 only") || mode.SelectedIndex == 0, "Second stack did not finish");
            Require(mode.SelectedIndex == 4 && evidence.Text.Contains("feasible plan"), "Second stack was not bound");
            Click("Auto-adjust");
            Require(totals.Text.Contains("x27 · 0 adjustments") && evidence.Text.Contains("Kept") &&
                evidence.Text.Contains("patches") && evidence.Text.Contains("Next view · Work") &&
                views.SelectedIndex == 3, "Stable groups or their later score were lost: " + evidence.Text);
            string observed = evidence.Text;
            mode.SelectedIndex = 7;
            await Until(() => totals.Text.StartsWith("What if · x27") || mode.SelectedIndex == 0,
                "Simulated study unavailable");
            Require(mode.SelectedIndex == 7 && views.SelectedIndex == 3 && observed == evidence.Text &&
                Tree(window).OfType<TextBlock>().Any(x => x.Text.Contains("Simulated quantity. No counter used.")),
                "Measured and simulated quantities were conflated or changed plans");
            mode.SelectedIndex = 8;
            Click("Auto-adjust");
            await Task.Delay(150);
            Require(mode.SelectedIndex == 4 && totals.Text.StartsWith("x27 ·") && evidence.Text == observed &&
                !stop.IsEnabled, "An old simulation replaced the observed counter");
            whatIfChecked = true;
            views.SelectedIndex = 5;
            Require(evidence.Text.Contains("No later observation") && !evidence.Text.Contains("Next view · Work"),
                "Last proposal was credited without a later view");
            views.SelectedIndex = 3;
            Require(evidence.Text == observed, "Returning to the earlier view did not restore its own comparison");
            views.SelectedIndex = 5;
            studyStart = clock.ElapsedMilliseconds;
            mode.SelectedIndex = 3;
            await Until(() => totals.Text.StartsWith("x2 · 0 adjustments") || mode.SelectedIndex == 0, "Adaptive switch failed");
            adaptiveMs = clock.ElapsedMilliseconds - studyStart;
            Require(totals.Text.Contains("5 tied") && totals.Text.Contains("0 unavailable"),
                "Single available unit and solo route did not agree");
            Click("Auto-adjust");
            Require(TwoAccountedFor(), "Leaving adaptive mode lost the original comparison");
            Click("Auto-adjust");
            mode.SelectedIndex = 0;
            Require(totals.Text.Contains("Next views vs fixed"), "Could not restore the original observations");
            Click("Auto-adjust");
            Require(mode.SelectedIndex == 4 && totals.Text.StartsWith("x27 ·"), "Default count was not the largest repeated one");
            adaptiveChecked = true;
            Stopped();
            Click("Test this field");
            Require(stop.IsEnabled && !totals.IsVisible && routes.IsChecked == true, "A new test retained the previous result or lost comparison");
            Click("Stop observation");
            Stopped();
            // Switch directly from a preview to the lower counter. There was
            // never a battle percentage on screen before the opening change.
            child.StandardInput.WriteLine("army");
            Click("Start observation");
            read.IsChecked = true;
            Named<CheckBox>("Light on dark").IsChecked = true;
            Named<CheckBox>("World State").IsChecked = true;
            routes.IsChecked = true;
            var live = Tree(window).OfType<TextBlock>().Single(c => AutomationProperties.GetAutomationId(c) == "Field outlook");
            var timing = Tree(window).OfType<TextBlock>().Single(c => AutomationProperties.GetAutomationId(c) == "Meter timing");
            int WaitMs(string prefix)
            {
                var match = System.Text.RegularExpressions.Regex.Match(timing.Text, prefix + @" (\d+) ms");
                Require(match.Success, "No measured wait in " + timing.Text);
                return int.Parse(match.Groups[1].Value, CultureInfo.InvariantCulture);
            }
            int CheckRise(int prior, int pairs)
            {
                int observed = WaitMs("Last rise");
                int fixedError = Math.Abs(observed - 2000), priorError = Math.Abs(observed - prior);
                string pick = fixedError == priorError ? "Tie" : fixedError < priorError ? "2s closer" : "Prior closer";
                Require(timing.IsVisible && timing.Text.Contains($"{pairs} compared · 0 unavailable") &&
                    timing.Text.Contains(pick) && WaitMs("2s error") == fixedError && WaitMs("Prior error") == priorError &&
                    history.Text.Contains($"Rise after {observed} ms · {pick}"), "Incorrect timing comparison " + timing.Text);
                return observed;
            }
            try
            {
                await Until(() => live.Text.Contains("Army screen") && locations.Text.Contains("My") &&
                    System.Text.RegularExpressions.Regex.IsMatch(locations.Text, @"· Saved\r?\n(?:[2-9]|[1-9][0-9]+) reads"),
                    "No new departure observation");
                child.StandardInput.WriteLine("preview");
                await Until(() => live.Text.Contains("If x27 alone") && live.Text.Contains("Repeated counts x27  x27"),
                    "No measured opening for the first change");
                int held = int.Parse(System.Text.RegularExpressions.Regex.Match(live.Text,
                    @"Reserve (\d+)").Groups[1].Value, CultureInfo.InvariantCulture);
                child.StandardInput.WriteLine("advance");
                await Until(() => live.Text.Contains("Bar change  x27 → x12") &&
                    live.Text.Contains("Opening · Next view 30% → 30%") && live.ToolTip is string summary &&
                    summary.Contains("No earlier HUD value") && !summary.Contains("HUD before change"),
                    "No follow-up for a count that fell during the opening");
                Require(history.Text.Contains("Opening 27 → 12"), "Opening was missing from the timeline");
                openingChecked = true;
                // The generated HUD reaches its first goal early. Holding
                // 32% into the next window leaves one of three points missing.
                child.StandardInput.WriteLine("slow");
                await Until(() => live.Text.Contains("5s goal 32% · Read 32%") &&
                    live.Text.Contains("Keep 12 in reserve") && live.ToolTip is string first &&
                    first.Contains("Next confirmed HUD 32%"), "No independent reading of the held reserve");
                reopenedLimit = (Math.Min(6, 12 - held) + 2) / 3;
                Require(reopenedLimit > 0, "Opening left no testable remainder");
                await Until(() => live.Text.Contains("2s recheck · Flat 32% → 32% · Goal 33%") &&
                    live.Text.Contains($"Test up to {reopenedLimit} · Keep {12 - reopenedLimit}") &&
                    history.Text.Contains($"2s recheck · 32% → 32% · Limit 0 → {reopenedLimit}") &&
                    stop.IsVisible && image.ActualWidth >= 90, "A new deficit did not revise the proposal");
                child.StandardInput.WriteLine("gain");
                await Until(() => live.Text.Contains("Progress resumed") && live.Text.Contains("Keep 12 in reserve") &&
                    live.Text.Contains("Overall Damage 34%") && live.ToolTip is string updated &&
                    updated.Contains($"Limit 0 → {reopenedLimit}") && updated.Contains("cancelled that suggestion"),
                    "A later gain left an outdated limit active");
                Require(history.Text.Contains($"Progress resumed · Limit {reopenedLimit} → 0") &&
                    history.Text.IndexOf("2s recheck", StringComparison.Ordinal) == history.Text.LastIndexOf("2s recheck", StringComparison.Ordinal),
                    "Missing withdrawal or repeated decision");
                responseChecked = true;
                // A new drop after a withdrawal must not immediately open
                // another two units when the meter pauses at the same value.
                Require(held < 10, "The opening floor would mask the prior limit");
                child.StandardInput.WriteLine("spend");
                await Until(() => live.Text.Contains("Bar change  x12 → x10") &&
                    live.Text.Contains("Same counter · Next view 34% → 34%") &&
                    live.Text.Contains("Keep 10 · No allowance left") && !live.Text.Contains("Test up to") &&
                    live.ToolTip is string limit && limit.Contains("Last limit 0 · Count down 2"),
                    "A second drop silently renewed an already closed offer");
                Require(timing.IsVisible && timing.Text.Contains("Fixed 2000 ms") &&
                    timing.Text.Contains("0 compared · 0 unavailable"), "Missing frozen predictions " + timing.Text);
                priorWait = WaitMs("prior");
                child.StandardInput.WriteLine("late-rise");
                await Until(() => timing.Text.Contains("1 compared") && live.Text.Contains("Overall Damage 36%"),
                    "No confirmed late gain");
                laterWait = CheckRise(priorWait, 1);
                Require(laterWait > 2000, "The late check ran too early");
                child.StandardInput.WriteLine("smaller");
                await Until(() => live.Text.Contains("Same counter · Next view 36% → 36%") &&
                    timing.Text.Contains($"prior {laterWait} ms"), "The last wait did not reach the next forecast");
                child.StandardInput.WriteLine("early-rise");
                await Until(() => timing.Text.Contains("2 compared") && live.Text.Contains("Overall Damage 38%"),
                    "No confirmed early gain");
                earlyWait = CheckRise(laterWait, 2);
                Require(earlyWait < 2000, "The early reading exceeded two seconds");
                child.StandardInput.WriteLine("remaining");
                await Until(() => live.Text.Contains("Bar change  x8 → x2") &&
                    live.Text.Contains("Same counter · Next view 38% → 38%") &&
                    !live.Text.Contains("Progress resumed") && !live.Text.Contains("2s recheck") &&
                    live.ToolTip is string follow && follow.Contains("from the opening reserve") &&
                    !follow.Contains("No earlier HUD value") && timing.Text.Contains($"prior {earlyWait} ms"),
                    "A later drop lost the opening reserve or reused an earlier response");
                Require(history.Text.Contains("Same counter 8 → 2"), "The next drop was missing from the timeline");
                continuedChecked = true;
            }
            catch (TimeoutException ex) { throw new Exception(live.Text + " | " + live.ToolTip + " | " + timing.Text, ex); }
            string beforeStop = history.Text;
            Click("Stop observation");
            Stopped();
            Require(Named<Button>("Share buttons…") == sharing &&
                AutomationProperties.GetName(sharing) == sharing.Content as string, "Stale frame action");
            Require(history.IsVisible && history.Text == beforeStop && history.Text.Contains("Rise after") &&
                history.Text.Contains("Same counter 10 → 8") && history.Text.Contains("Same counter 8 → 2") &&
                !live.IsVisible, "Stopping displaced a decision or left an active proposal");
            Require(timing.IsVisible && timing.Text.Contains("2 compared · 1 unavailable") &&
                !timing.Text.Contains("Next meter rise"), "Stop incorrectly settled an unfinished prediction");
            timingChecked = true;
            // Return the generated surface to the small red client used by
            // the independent restart, navigation and global Stop checks.
            child.StandardInput.WriteLine("next");
            trialChecked = true;
        }
        if (recognize) Require(read.IsChecked != true && outlines.Children.Count == 0 && words.Text.Length == 0 && locations.Text.Length == 0 && !locations.IsVisible, "Text reader remained active");
        Click("Start observation");
        await Until(Red, "No restart");
        Require(!history.Text.Contains("2s recheck") && !history.Text.Contains("Same counter") &&
            !history.Text.Contains("Progress resumed") && !Visible<TextBlock>("Meter timing").Any(),
            "A restarted session retained the previous decisions");
        Click("Overview");
        Stopped();
        Click("Appearance");
        var captureStyle = Named<System.Windows.Controls.Primitives.ToggleButton>("Sun for window capture");
        var ambient = Named<System.Windows.Controls.Primitives.ToggleButton>("Advanced glow");
        var pointer = Named<System.Windows.Controls.Primitives.ToggleButton>("Cursor glow");
        string preferences = Path.Combine(Environment.GetEnvironmentVariable("REFLEXCORE_COMPANION_DIRECTORY"),
            "studio-appearance.json");
        bool Pref(string key) => new JavaScriptSerializer().Deserialize<Dictionary<string, bool>>(
            File.ReadAllText(preferences))[key];
        Require(captureStyle.IsChecked == true && pointer.IsChecked == true && ambient.IsChecked == true,
            "Incorrect default lighting");
        bool sawScreen = false;
        if (lights)
        {
            ambient.IsChecked = false;
            Require(!Pref("oracle_glow_advanced"), "Could not disable the default display light");
            ambient.IsChecked = true;
            pointer.IsChecked = false;
            await Until(() => LightCount() == 8, "Missing preview or unwanted pointer light");
            sawScreen = LightCount() == 8;
            if (SystemParameters.ClientAreaAnimation) await CheckDrift();
            Require(Pref("oracle_glow_advanced") && !Pref("oracle_glow_pointer"), "Light preferences were not independent");
            await Until(() => LightCount() == 0, "Preview did not retire on its own");
            Click("Preview capture style");
            Require(LightCount() == 8, "No manual preview");
            Click("Preview capture style");
            Require(LightCount() == 0, "Manual preview did not stop");
            ambient.IsChecked = false;
            Require(LightCount() == 4, "Basic Sun retained the advanced display light");
            pointer.IsChecked = true;
        }
        captureStyle.IsChecked = false;
        Require(LightCount() == 0, "Switching to Classic left a second border");
        Require(!ambient.IsEnabled && !pointer.IsEnabled, "Classic style left dependent controls active");
        Require(!Pref("oracle_glow"), "Classic style was not saved");
        if (lights) Require(!Pref("oracle_glow_advanced") && Pref("oracle_glow_pointer"),
            "Switching to Classic changed light preferences");
        Click("Project Oracle");
        Require(LightCount() == 0, "Navigation retained a preview");
        Click("Start observation");
        await Until(Red, "No restart after navigation");
        Require(LightCount() == 0, "Classic capture added a glow");
        Click("■  Stop task");
        Stopped();
        Require(headerStopped(), "Global Stop not forwarded");
        Click("Appearance");
        captureStyle.IsChecked = true;
        Click("Project Oracle");
        Click("Start observation");
        await Until(Red, "No restart after header Stop");
        CheckLight();
        child.StandardInput.WriteLine("exit");
        await Until(() => child.HasExited && !stop.IsEnabled, "Lost source not retired");
        Stopped();
        Require(list.SelectedIndex == -1 && !start.IsEnabled, "Lost source was still offered for Start");
        Console.WriteLine(new JavaScriptSerializer().Serialize(new {
            start = true, paint = true, resized = true, hidden = true, restored = true,
            sunsetGlow = lights, classic = true, pointerArt = true, topmost = lights, exposedEdges,
            idleLight = lights, movedRim = lights, staticCleared, demoExpired = lights, sawScreen,
            abovePinnedPanel = lights, driftChecked = lights && SystemParameters.ClientAreaAnimation,
            timingChecked, priorWait, laterWait, earlyWait,
            navigation = true, headerStop = true, sourceLost = true, firstMs, recognize, firstOcrMs, trackedMs, coverage, heldPrompt, verifiedCounters, fieldReview, compared, phaseAware, forecastChecked, changeChecked, followChecked, reserveChecked, capacityChecked, trialChecked, adaptiveChecked, automaticChecked, whatIfChecked, openingChecked, continuedChecked, responseChecked, reopenedLimit, automaticMs, trialLayoutPending, trialMs, stackMs, timingMs, adaptiveMs, frozenPercent, totalMs = clock.ElapsedMilliseconds
        }));
    }
}
