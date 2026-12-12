using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Threading;
using ReflexCore.Studio;
using Forms = System.Windows.Forms;

public static class StudioChromeHeadingWitness
{
    static IEnumerable<DependencyObject> Tree(DependencyObject node)
    {
        yield return node;
        for (int i = 0; i < VisualTreeHelper.GetChildrenCount(node); i++)
            foreach (var child in Tree(VisualTreeHelper.GetChild(node, i))) yield return child;
    }

    static T Find<T>(Window window, string name) where T : UIElement =>
        Tree(window).OfType<T>().SingleOrDefault(item =>
            item.IsVisible && AutomationProperties.GetName(item) == name);

    static void Press(Button button) => button.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));

    public static void Run(string heading, string expectedStatus)
    {
        var application = new Application { ShutdownMode = ShutdownMode.OnExplicitShutdown };
        using (var tabs = new Forms.TabControl())
        {
            for (int i = 0; i < 8; i++) tabs.TabPages.Add(new Forms.TabPage());
            var window = new StudioWindow(tabs, "", _ => { }, () => { }, () => "Idle",
                Environment.CurrentDirectory, new StudioActions(), false)
            { ShowActivated = false, ShowInTaskbar = false };
            using (var done = new System.Threading.ManualResetEventSlim())
            {
                var elapsed = Stopwatch.StartNew();
                var watch = new DispatcherTimer(DispatcherPriority.Background) { Interval = TimeSpan.FromMilliseconds(20) };
                int stage = 0;
                Exception failure = null;
                watch.Tick += (sender, args) =>
                {
                    try
                    {
                        if (elapsed.Elapsed.TotalSeconds > 35)
                            throw new TimeoutException("Timed out at Studio Chrome fixture stage " + stage + ".");
                        if (stage == 0)
                        {
                            var section = Tree(window).OfType<Expander>().SingleOrDefault(element =>
                                element.IsVisible && Equals(element.Header, "Find a heading in Chrome"));
                            if (section == null) return;
                            section.IsExpanded = true;
                            stage = 1;
                        }
                        var input = Find<TextBox>(window, "Exact Chrome heading");
                        var start = Find<Button>(window, "Start Chrome task");
                        if (stage == 1 && input != null && start != null)
                        {
                            input.Text = heading;
                            if (!start.IsEnabled) throw new InvalidOperationException("The exact heading was not admitted.");
                            Press(start);
                            stage = 2;
                        }
                        var code = Find<TextBox>(window, "Chrome pairing code");
                        if (stage == 2 && code?.Text.Length == 32)
                        {
                            Console.WriteLine("Chrome pairing code: " + code.Text);
                            Console.Out.Flush();
                            stage = 3;
                        }
                        var status = Find<TextBlock>(window, "Chrome task status");
                        if (stage == 3 && status?.Text == expectedStatus)
                        {
                            Console.WriteLine(expectedStatus == "Chrome confirmed the heading highlight."
                                ? "Studio verified the Chrome heading." : "Studio observed the expected refusal.");
                            Console.Out.Flush();
                            done.Set();
                            window.Close();
                        }
                    }
                    catch (Exception error) { failure = error; window.Close(); }
                };
                window.Closed += (_, _) => { watch.Stop(); application.Shutdown(); };
                window.Show();
                Press(Find<Button>(window, "Agent"));
                watch.Start();
                application.Run();
                if (failure != null) throw failure;
                if (!done.IsSet) throw new InvalidOperationException("The Studio fixture closed before recording its result.");
            }
        }
    }
}
