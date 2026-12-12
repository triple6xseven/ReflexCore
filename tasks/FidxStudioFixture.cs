using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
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

public static class FidxStudioFixture
{
    private static readonly UTF8Encoding Utf8 = new UTF8Encoding(false, true);

    public static string Run(string fidx, string snapshot, string scopes, string expectedPath)
    {
        const string missing = "reflex-studio-witness-absent-a26b9df0";
        string expectedName = Path.GetFileName(expectedPath);
        using (var tabs = new Forms.TabControl())
        using (var visiblePage = new ManualResetEventSlim(false))
        using (var activeCalls = new CountdownEvent(1))
        {
            var actions = new StudioActions
            {
                FileIndex = (command, request, token, progress) =>
                {
                    if (command == "scopes") return scopes;
                    if (command != "search-preview" || progress == null)
                        throw new InvalidOperationException("The read-only FIDX Studio fixture refuses this operation.");
                    bool expected = request.Contains("\"name\":\"" + expectedName + "\"");
                    activeCalls.AddCount();
                    try { return Search(fidx, snapshot, request, token, progress, expected ? visiblePage : null); }
                    finally { activeCalls.Signal(); }
                }
            };
            var app = new Application { ShutdownMode = ShutdownMode.OnExplicitShutdown };
            for (int i = 0; i < 8; i++) tabs.TabPages.Add(new Forms.TabPage());
            var window = new StudioWindow(tabs, "", _ => { }, () => { }, () => "Idle",
                                          Environment.CurrentDirectory, actions, false)
            {
                ShowActivated = false,
                ShowInTaskbar = false
            };
            var timer = new DispatcherTimer(DispatcherPriority.Background) { Interval = TimeSpan.FromMilliseconds(20) };
            var timeout = Stopwatch.StartNew();
            var queryClock = new Stopwatch();
            double? rowSeen = null;
            double? exactSeen = null;
            Exception failure = null;
            int stage = 0;
            timer.Tick += (sender, args) =>
            {
                try
                {
                    var elements = Descendants(window).ToArray();
                    var status = elements.OfType<TextBlock>().Where(text => text.IsVisible).Select(text => text.Text);
                    if (timeout.Elapsed.TotalSeconds > 20)
                        throw new TimeoutException("WPF fixture stage " + stage + ": " +
                            String.Join(" | ", status.Where(text => !String.IsNullOrEmpty(text)).Skip(40).Take(45)));
                    var name = Named<TextBox>(elements, "Search by name") ?? Named<TextBox>(elements, "File name");
                    var grid = Named<DataGrid>(elements, "Indexed file search results");
                    if (name == null || grid == null || !grid.IsVisible) return;
                    if (stage == 0 && name.IsEnabled)
                    {
                        elements.OfType<CheckBox>().Single(box => Equals(box.Content, "Exact name")).IsChecked = true;
                        queryClock.Start();
                        name.Text = expectedName;
                        stage++;
                    }
                    if (stage == 1 && grid.Items.Count == 1 && status.Any(text => text.Contains("Counting matches"))
                        && grid.ItemContainerGenerator.ContainerFromIndex(0) is DataGridRow)
                    {
                        object item = grid.Items[0];
                        var indexedPath = (string)item.GetType().GetProperty("path").GetValue(item, null);
                        if (!String.Equals(Path.GetFullPath(indexedPath), Path.GetFullPath(expectedPath), StringComparison.OrdinalIgnoreCase))
                            throw new InvalidDataException("Expected " + expectedPath + "; WPF rendered " + indexedPath);
                        rowSeen = queryClock.Elapsed.TotalMilliseconds;
                        visiblePage.Set();
                        stage++;
                    }
                    if (stage == 2 && status.Any(text => text.StartsWith("1 match ", StringComparison.Ordinal) ||
                        text.StartsWith("1–1 of 1 matches ", StringComparison.Ordinal)))
                    {
                        exactSeen = queryClock.Elapsed.TotalMilliseconds;
                        name.Text = missing;
                        stage++;
                    }
                    if (stage == 3 && grid.Items.Count == 0 &&
                        status.Any(text => text.StartsWith("No matches", StringComparison.Ordinal) ||
                            text.StartsWith("0 matches ", StringComparison.Ordinal)))
                    {
                        stage++;
                        window.Close();
                    }
                }
                catch (Exception error)
                {
                    failure = error;
                    visiblePage.Set();
                    window.Close();
                }
            };
            window.Closed += (sender, args) =>
            {
                timer.Stop();
                app.Shutdown();
            };
            window.Show();
            var navigation = Named<Button>(Descendants(window), "File Intelligence");
            if (navigation == null) throw new InvalidOperationException("The File Intelligence navigation is missing.");
            navigation.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
            timer.Start();
            app.Run();
            activeCalls.Signal();
            if (!activeCalls.Wait(TimeSpan.FromSeconds(15)))
                throw new TimeoutException("An owned FIDX request did not retire.");
            if (failure != null) throw failure;
            if (stage != 4) throw new InvalidOperationException("The isolated Studio closed before qualification.");
            return new JavaScriptSerializer().Serialize(new
            {
                expected_path_displayed = true,
                provisional_row_realized = true,
                exact_count_confirmed = true,
                no_match_confirmed = true,
                observer_row_ms = rowSeen,
                observer_exact_ms = exactSeen,
                timing = "UI polling with a deliberate terminal-release barrier; not a latency benchmark"
            });
        }
    }

    private static T Named<T>(IEnumerable<DependencyObject> elements, string name) where T : UIElement
    {
        return elements.OfType<T>().SingleOrDefault(element => AutomationProperties.GetName(element) == name);
    }

    private static IEnumerable<DependencyObject> Descendants(DependencyObject parent)
    {
        for (int i = 0; i < VisualTreeHelper.GetChildrenCount(parent); i++)
        {
            var child = VisualTreeHelper.GetChild(parent, i);
            yield return child;
            foreach (var next in Descendants(child)) yield return next;
        }
    }

    private static string Search(string fidx, string snapshot, string request, CancellationToken token,
                                 IProgress<string> progress, ManualResetEventSlim visiblePage)
    {
        var input = Utf8.GetBytes(request);
        if (input.Length == 0 || input.Length > 65536) throw new InvalidDataException("Invalid fixture request length.");
        using (var deadline = CancellationTokenSource.CreateLinkedTokenSource(token))
        using (var process = Process.Start(new ProcessStartInfo(fidx, "serve \"" + snapshot + "\"")
        {
            UseShellExecute = false, CreateNoWindow = true,
            RedirectStandardInput = true, RedirectStandardOutput = true
        }))
        {
            if (process == null) throw new InvalidOperationException("Could not start the owned FIDX reader.");
            deadline.CancelAfter(TimeSpan.FromSeconds(12));
            using (deadline.Token.Register(() => Stop(process)))
            {
                try
                {
                    var pipe = process.StandardInput.BaseStream;
                    byte[] length = BitConverter.GetBytes(input.Length);
                    pipe.Write(length, 0, length.Length);
                    pipe.Write(input, 0, input.Length);
                    pipe.Flush();
                    using (var frames = new BinaryReader(process.StandardOutput.BaseStream))
                    {
                        progress.Report(ReadFrame(frames, 'P'));
                        var result = ReadFrame(frames, 'F');
                        if (visiblePage != null) visiblePage.Wait(deadline.Token);
                        return result;
                    }
                }
                catch (IOException) when (token.IsCancellationRequested)
                {
                    throw new OperationCanceledException(token);
                }
                finally
                {
                    process.StandardInput.Close();
                    if (!process.WaitForExit(2000))
                    {
                        Stop(process);
                        if (!process.WaitForExit(2000))
                            throw new IOException("The owned FIDX reader did not stop.");
                    }
                }
            }
        }
    }

    private static void Stop(Process process)
    {
        try { if (!process.HasExited) process.Kill(); }
        catch (InvalidOperationException) { if (!process.HasExited) throw; }
        catch (System.ComponentModel.Win32Exception) { if (!process.HasExited) throw; }
    }

    private static string ReadFrame(BinaryReader reader, char expected)
    {
        int tag = reader.ReadByte();
        int length = reader.ReadInt32();
        if (length <= 0 || length > (tag == 'E' ? 1024 : 8 * 1024 * 1024))
            throw new InvalidDataException("The owned FIDX fixture returned an invalid frame length.");
        var payload = reader.ReadBytes(length);
        if (payload.Length != length) throw new EndOfStreamException("The FIDX fixture frame is truncated.");
        var text = Utf8.GetString(payload);
        if (tag == 'E') throw new InvalidDataException(text);
        if (tag != expected) throw new InvalidDataException("The FIDX fixture emitted a frame out of order.");
        return text;
    }
}
