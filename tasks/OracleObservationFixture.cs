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
static class OracleObservationFixture
{
    sealed class Surface : Forms.Form
    {
        protected override bool ShowWithoutActivation => true;
        bool alternate;
        protected override void OnPaint(Forms.PaintEventArgs e)
        {
            base.OnPaint(e);
            e.Graphics.FillRectangle(alternate ? System.Drawing.Brushes.Coral : System.Drawing.Brushes.White, 4, 4, 24, 24);
            alternate = !alternate;
        }
    }

    static void Paint()
    {
        using var field = new Surface { Text = "Owned observation test", ShowInTaskbar = false,
            ClientSize = new System.Drawing.Size(336, 240), BackColor = System.Drawing.Color.FromArgb(33, 166, 119) };
        var command = Task.Run(() => Console.ReadLine());
        using var timer = new Forms.Timer { Interval = 60 };
        timer.Tick += (_, _) =>
        {
            field.Invalidate();
            if (!command.IsCompleted) return;
            switch (command.GetAwaiter().GetResult())
            {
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
                new[] { "LOCALAPPDATA", "APPDATA", "TEMP", "TMP" }.All(k => Environment.GetEnvironmentVariable(k) == profile) &&
                Environment.GetEnvironmentVariable("REFLEXCORE_COMPANION_DIRECTORY") == Path.Combine(profile, "companion"),
                "Requires a fresh test profile.");
            if (args.Length == 4 && args[3] == "paint") { Paint(); return 0; }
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
            { ShowActivated = false, ShowInTaskbar = false, Width = 830, Height = 605 };
            window.ContentRendered += async (_, _) =>
            {
                try { await Exercise(window, field, () => headerStop); }
                catch (Exception ex) { failure = ex; }
                finally { window.Close(); app.Shutdown(); }
            };
            app.Run(window);
            if (failure != null) throw failure;
        }
        finally
        {
            field.StandardInput.Close();
            if (!field.WaitForExit(3000)) { field.Kill(); field.WaitForExit(); }
        }
    }

    static async Task Exercise(StudioWindow window, Process child, Func<bool> headerStopped)
    {
        T Named<T>(string name) where T : UIElement => Tree(window).OfType<T>()
            .Single(e => e.IsVisible && (AutomationProperties.GetName(e) == name || AutomationProperties.GetAutomationId(e) == name));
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
        void Stopped() => Require(!stop.IsEnabled && list.IsEnabled && image.Source == null, "Stale image or controls");
        var clock = Stopwatch.StartNew();
        Click("Start observation");
        await Until(() => Match(33, 166, 119), "No initial WPF pixel");
        var firstMs = clock.ElapsedMilliseconds;
        await Until(() => Named<TextBlock>("Observation resources").Text.Contains("MiB"), "Missing resource measurement");
        Require(Named<TextBlock>("Observation frame").Text.Contains("Age ") &&
            Named<TextBlock>("Observation geometry").Text.Contains(" DPI"), "Missing capture metadata");
        Require(image.ActualWidth > 100 && image.ActualHeight > 70 && !list.IsEnabled && !start.IsEnabled && stop.IsEnabled,
            "Small window could not present the observation");
        var before = (BitmapSource)image.Source;
        child.StandardInput.WriteLine("resize");
        await Until(() => Red() && ((BitmapSource)image.Source).PixelWidth != before.PixelWidth, "No resized pixels");
        child.StandardInput.WriteLine("minimize");
        await Until(() => image.Source == null && stop.IsEnabled, "Minimized surface retained");
        child.StandardInput.WriteLine("restore");
        await Until(Red, "No restore after minimize");
        Click("Stop observation");
        Stopped();
        Click("Start observation");
        await Until(Red, "No restart");
        Click("Overview");
        Stopped();
        Click("Project Oracle");
        Click("Start observation");
        await Until(Red, "No restart after navigation");
        Click("■  Stop task");
        Stopped();
        Require(headerStopped(), "Global Stop not forwarded");
        Click("Start observation");
        await Until(Red, "No restart after header Stop");
        child.StandardInput.WriteLine("exit");
        await Until(() => child.HasExited && !stop.IsEnabled, "Lost source not retired");
        Stopped();
        Require(list.SelectedIndex == -1 && !start.IsEnabled, "Lost source was still offered for Start");
        Console.WriteLine(new JavaScriptSerializer().Serialize(new {
            start = true, paint = true, resized = true, hidden = true, restored = true,
            navigation = true, headerStop = true, sourceLost = true, firstMs, totalMs = clock.ElapsedMilliseconds
        }));
    }
}
