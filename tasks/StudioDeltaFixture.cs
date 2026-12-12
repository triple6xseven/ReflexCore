using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Threading;
using ReflexCore.Studio;
using Forms = System.Windows.Forms;

public static class StudioDeltaFixture
{
    static readonly UTF8Encoding Utf8 = new UTF8Encoding(false, true);
    const string Title = "Before fixture build";
    static string native, scope;
    static int scans, comparisons;
    static readonly CountdownEvent Active = new CountdownEvent(1);

    static void Require(bool ok, string error)
    {
        if (!ok) throw new InvalidOperationException(error);
    }

    [STAThread]
    public static int Main(string[] args)
    {
        try
        {
            string root = Environment.CurrentDirectory;
            string profile = Path.Combine(root, "profile");
            Require(args.Length == 3 && Guid.TryParseExact(args[2], "N", out _) &&
                Path.GetFileName(root) == "studio-delta-" + args[2] &&
                File.ReadAllText(Path.Combine(root, ".owner")) == args[2] &&
                new[] { "LOCALAPPDATA", "APPDATA", "TEMP", "TMP" }.All(k => Environment.GetEnvironmentVariable(k) == profile) &&
                Environment.GetEnvironmentVariable("REFLEXCORE_COMPANION_DIRECTORY") == Path.Combine(root, "companion") &&
                !Directory.EnumerateFileSystemEntries(profile).Any(), "An empty isolated profile is required.");
            var assembly = Assembly.LoadFrom(args[0]);
            AppDomain.CurrentDomain.AssemblyResolve += (_, e) => e.Name == assembly.FullName ? assembly : null;
            native = args[1];
            scope = Path.Combine(root, "source");
            Thread.CurrentThread.CurrentCulture = CultureInfo.InvariantCulture;
            Run();
            return 0;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine(error);
            return 1;
        }
    }

    static IEnumerable<DependencyObject> Tree(DependencyObject root)
    {
        yield return root;
        for (int i = 0; i < VisualTreeHelper.GetChildrenCount(root); i++)
            foreach (var child in Tree(VisualTreeHelper.GetChild(root, i))) yield return child;
    }

    static T Named<T>(DependencyObject root, string name) where T : UIElement =>
        Tree(root).OfType<T>().SingleOrDefault(item => item.IsVisible && AutomationProperties.GetName(item) == name);

    static void Press(Button button)
    {
        Require(button != null && button.IsEnabled && button.IsVisible, "Missing or disabled WPF control.");
        button.BringIntoView();
        button.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
    }

    static void Write(string path, string content, bool append = false)
    {
        using (var stream = new FileStream(path, append ? FileMode.Open : FileMode.CreateNew,
                                         FileAccess.Write, FileShare.None))
        {
            if (append) Require(stream.Seek(0, SeekOrigin.End) == 3, "The original fixture changed before append.");
            byte[] data = Encoding.ASCII.GetBytes(content);
            stream.Write(data, 0, data.Length);
            stream.Flush(true);
        }
    }

    static string Request(string operation, string request, CancellationToken token, IProgress<string> progress)
    {
        Active.AddCount();
        try
        {
            var input = new JavaScriptSerializer().Deserialize<Dictionary<string, object>>(request);
            if (operation == "scan")
            {
                Require((string)input["root"] == scope && Interlocked.Increment(ref scans) <= 2,
                        "Unexpected source or additional scan.");
            }
            else if (operation == "delta")
            {
                string action = (string)input["action"];
                Require(action == "status" || action == "save" || action == "compare", "Unexpected Delta operation.");
                if (action == "compare") Interlocked.Increment(ref comparisons);
            }
            else Require(operation == "scopes" || operation == "search-preview", "Unexpected file operation.");

            token.ThrowIfCancellationRequested();
            using (var worker = Process.Start(new ProcessStartInfo(native, "files " + operation)
            {
                UseShellExecute = false, CreateNoWindow = true, RedirectStandardInput = true,
                RedirectStandardOutput = true, RedirectStandardError = true,
                StandardOutputEncoding = Utf8, StandardErrorEncoding = Utf8
            }))
            {
                try
                {
                    var output = worker.StandardOutput.ReadToEndAsync();
                    var errors = worker.StandardError.ReadToEndAsync();
                    var bytes = Utf8.GetBytes(request + "\n");
                    worker.StandardInput.BaseStream.Write(bytes, 0, bytes.Length);
                    worker.StandardInput.BaseStream.Flush();
                    Require(worker.WaitForExit(15000), "The owned native request timed out.");
                    token.ThrowIfCancellationRequested();
                    string diagnostics = errors.GetAwaiter().GetResult();
                    if (worker.ExitCode != 0) throw new IOException("Native " + operation + " failed: " + diagnostics);
                    if (progress != null)
                        foreach (var line in diagnostics.Split(new[] { '\r', '\n' }, StringSplitOptions.RemoveEmptyEntries))
                            progress.Report(line);
                    return output.GetAwaiter().GetResult();
                }
                finally
                {
                    if (!worker.HasExited) { worker.Kill(); worker.WaitForExit(); }
                }
            }
        }
        finally { Active.Signal(); }
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    static void Run()
    {
        string log = Path.Combine(scope, "build", "notes.log");
        string added = Path.Combine(scope, "build", "new.log");
        string stable = Path.Combine(scope, "stable.txt");
        Write(log, "abc");
        Write(stable, "keep");
        var json = new JavaScriptSerializer();
        Request("scan", json.Serialize(new { root = scope }), CancellationToken.None, null);
        var app = new Application { ShutdownMode = ShutdownMode.OnExplicitShutdown };
        var wait = Stopwatch.StartNew();
        var refresh = new Stopwatch();
        Exception failure = null;
        int stage = 0, index = 0;
        using (var tabs = new Forms.TabControl())
        {
            for (int i = 0; i < 8; i++) tabs.TabPages.Add(new Forms.TabPage());
            var window = new StudioWindow(tabs, "", _ => { }, () => { }, () => "Idle",
                Environment.CurrentDirectory, new StudioActions { FileIndex = Request }, false)
            { ShowActivated = false, ShowInTaskbar = false };
            var timer = new DispatcherTimer(DispatcherPriority.Background) { Interval = TimeSpan.FromMilliseconds(50) };
            string Text(string name) => Named<TextBlock>(window, name)?.Text ?? "";
            bool Visible(string value) => Tree(window).OfType<TextBlock>().Any(x => x.IsVisible && x.Text == value);
            timer.Tick += (_, _) =>
            {
                try
                {
                    if (wait.Elapsed.TotalSeconds > 60)
                        throw new TimeoutException("Timed out at WPF stage " + stage + ". " + Text("Delta status"));
                    if (stage == 0)
                    {
                        var section = Named<Button>(window, "What changed?");
                        if (section == null) return;
                        Press(section);
                        stage++;
                        return;
                    }
                    if (stage == 1)
                    {
                        var name = Named<TextBox>(window, "Checkpoint name");
                        if (name?.IsEnabled != true) return;
                        Require(Text("Latest indexed observation").StartsWith(scope + "\n") &&
                            Text("Latest indexed observation").Contains("generation 1") &&
                            Text("Saved checkpoint") == "No checkpoint for this scope.", "Unexpected initial observation.");
                        name.Text = Title;
                        Press(Named<Button>(window, "Save checkpoint"));
                        stage++;
                        return;
                    }
                    if (stage == 2)
                    {
                        var auto = Tree(window).OfType<CheckBox>().SingleOrDefault(box =>
                            box.IsVisible && Equals(box.Content, "Compare on refresh"));
                        if (auto?.IsEnabled != true) return;
                        Require(auto.IsChecked == true && Text("Saved checkpoint").StartsWith(Title) &&
                            Text("Saved checkpoint").Contains("generation 1"), "The saved checkpoint was not armed.");
                        Require(File.ReadAllText(log) == "abc" && !File.Exists(added), "The source changed during save.");
                        Write(log, "defgh", true);
                        Write(added, "1234567");
                        refresh.Start();
                        Press(Named<Button>(window, "Refresh scope"));
                        stage++;
                        return;
                    }
                    var grid = Named<DataGrid>(window, "Observed file changes");
                    if (stage == 3)
                    {
                        if (grid?.Items.Count != 2) return;
                        grid.BringIntoView();
                        string summary = Text("Delta status");
                        Require(new[] { "1 added", "0 missing", "0 replaced", "1 metadata changed",
                            "0 uncertain", "1 unchanged" }.All(summary.Contains) &&
                            Text("Latest indexed observation").StartsWith(scope + "\n") &&
                            Text("Latest indexed observation").Contains("generation 2") &&
                            Text("Saved checkpoint").Contains("generation 1") && Visible("Logical change   +12 B"),
                            "Rendered counts, growth or generations disagree.");
                        var expected = new[] {
                            new[] { "Added", @"build\new.log", "\u2014", "7 B", "+7 B" },
                            new[] { "Metadata", @"build\notes.log", "3 B", "8 B", "+5 B" }
                        };
                        while (index < 10)
                        {
                            int i = index / 5, j = index % 5;
                            object row = grid.Items[i];
                            if (!(grid.Columns[j].GetCellContent(row) is TextBlock cell) || !cell.IsVisible)
                            {
                                grid.ScrollIntoView(row, grid.Columns[j]);
                                return;
                            }
                            Require(cell.Text == expected[i][j], "Incorrect rendered Delta row " + i + " column " + j);
                            index++;
                        }
                        refresh.Stop();
                        var growth = Tree(window).OfType<Expander>().Single(e => e.IsVisible &&
                            e.Header is string title && title.StartsWith("Folder growth"));
                        growth.IsExpanded = true;
                        Named<ComboBox>(window, "Change type").SelectedItem = "Added";
                        stage++;
                        return;
                    }
                    if (stage == 4)
                    {
                        if (grid?.Items.Count != 1 || !Visible("+12 B   build")) return;
                        if (!Visible(@"build\new.log")) return;
                        Named<ComboBox>(window, "Change type").SelectedIndex = 0;
                        Named<TextBox>(window, "Filter changed paths").Text = "notes";
                        stage++;
                        return;
                    }
                    if (stage == 5)
                    {
                        if (grid?.Items.Count != 1 || !Visible(@"build\notes.log")) return;
                        Press(Named<Button>(window, "Logs"));
                        stage++;
                        return;
                    }
                    var entries = Named<ListBox>(window, "Log entries");
                    if (entries == null) return;
                    if (stage == 6)
                    {
                        Named<ComboBox>(window, "Component").SelectedItem = "Delta";
                        stage++;
                        return;
                    }
                    if (entries.Items.Count != 2) return;
                    var lines = Tree(entries).OfType<TextBlock>().Where(b => b.IsVisible).Select(b => b.Text).ToArray();
                    if (!lines.Any(s => s.Contains("DeltaSaved")) || !lines.Any(s => s.Contains("DeltaCompared"))) return;
                    Require(!lines.Any(s => s.Contains(scope) || s.Contains(Title) || s.Contains("notes.log") ||
                        s.Contains("new.log")), "Logs exposed generated private values.");
                    stage++;
                    window.Close();
                }
                catch (Exception error) { failure = error; timer.Stop(); window.Close(); }
            };
            window.Closed += (_, _) => { timer.Stop(); app.Shutdown(); };
            window.Show();
            Press(Named<Button>(window, "File Intelligence"));
            timer.Start();
            app.Run();
            Active.Signal();
            Require(Active.Wait(TimeSpan.FromSeconds(18)), "An owned native request did not retire.");
        }
        if (failure != null) throw failure;
        Require(stage == 8 && scans == 2 && comparisons == 1, "The automatic comparison was absent or repeated.");
        Require(File.ReadAllText(log) == "abcdefgh" && File.ReadAllText(added) == "1234567" &&
            File.ReadAllText(stable) == "keep" && Directory.GetFiles(scope).Length == 1 && Directory.GetFiles(Path.Combine(scope, "build")).Length == 2,
            "The fixture bytes or membership changed.");
        Console.WriteLine(json.Serialize(new {
            auto_compared = true, scans, comparisons, net_logical_bytes = 12, rendered_rows = 2,
            filters_verified = true, logs_verified = true, sources_preserved = true,
            refresh_to_rendered_rows_ms = refresh.Elapsed.TotalMilliseconds
        }));
    }
}
