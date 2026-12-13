using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Reflection;
using System.Threading.Tasks;
using System.Text.RegularExpressions;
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

    // Paired-only commands and unapproved saves stay collapsed until the user can act.
    static Button Command(Window window, string name) =>
        Tree(window).OfType<Button>().SingleOrDefault(item => AutomationProperties.GetName(item) == name);

    static void Press(Button button)
    {
        if (!button.IsVisible || !button.IsEnabled) throw new InvalidOperationException("Command unavailable: " + button.Content);
        button.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
    }

    // The existing machine registration must never be replaced. Start the
    // production pairing receiver directly after the read-only host check.
    // Chrome still has to approve, authenticate, deliver and persist a new
    // summary in the disposable profile before any UI review can succeed.
    static async Task PairInstalled(StudioWindow window, int tabs)
    {
        var type = typeof(StudioWindow);
        const BindingFlags flags = BindingFlags.NonPublic | BindingFlags.Static;
        var key = (string)type.GetMethod("NewBrowserNonce", flags).Invoke(null, null);
        string channel;
        using (var sha = System.Security.Cryptography.SHA256.Create())
            channel = BitConverter.ToString(sha.ComputeHash(System.Text.Encoding.UTF8.GetBytes("reflexcore.browser.v1|" + key)))
                .Replace("-", "").ToLowerInvariant().Substring(0, 32);
        using (var pipe = (System.IO.Pipes.NamedPipeServerStream)type.GetMethod("OpenCurrentUserPipe", flags)
            .Invoke(null, new object[] { "ReflexCore.Chrome.Browser." + channel }))
        using (var timeout = new System.Threading.CancellationTokenSource(TimeSpan.FromSeconds(30)))
        {
            var receive = type.GetMethod("ReceiveBrowserSummary", BindingFlags.NonPublic | BindingFlags.Instance);
            var pending = (Task<string>)receive.Invoke(window, new object[] { pipe, channel, key,
                "fkkilknmgniacnnomimlpdjakoekaklg", true, timeout.Token, null });
            Console.WriteLine("Browser pairing code: " + key);
            Console.Out.Flush();
            string text = await pending;
            if (!Regex.IsMatch(text, "^Tabs: " + tabs + @"(?!\d)") || !Regex.IsMatch(text, @"Images: 1(?!\d)") ||
                !text.Contains("64 \u00d7 32")) throw new InvalidOperationException("Unexpected installed pairing summary.");
        }
    }

    static bool CheckWindowSummary(Window window, int tabs, bool refresh, ref int stage)
    {
        var pair = Tree(window).OfType<Button>().SingleOrDefault(button =>
            button.IsVisible && AutomationProperties.GetAutomationId(button) == "AgentChrome");
        var update = Command(window, "Refresh summary");
        var cancel = Command(window, "Cancel check");
        var forget = Command(window, "Forget pairing");
        if (pair == null || update == null || cancel == null || forget == null) return false;
        if (stage == 1)
        {
            if (!pair.IsEnabled || !Equals(pair.Content, refresh ? "Media Hunter" : "Connect Chrome") ||
                update.IsEnabled != refresh || forget.IsEnabled != refresh ||
                update.IsVisible != refresh || forget.IsVisible != refresh || cancel.IsVisible)
                throw new InvalidOperationException("Unexpected Studio pairing state on startup.");
            Press(refresh ? update : pair);
            stage = 2;
        }
        var setup = Environment.GetEnvironmentVariable("REFLEXCORE_CHROME_WITNESS_SETUP");
        if (setup == "conflict")
        {
            if (Find<TextBox>(window, "Browser pairing code") != null || update.IsEnabled)
                throw new InvalidOperationException("The conflicting host exposed a pairing request.");
            return pair.IsEnabled && !cancel.IsEnabled &&
                Find<TextBlock>(window, "Browser connection")?.Text ==
                "Another Chrome host or manifest uses this name. Keep the existing setup or remove it with its original installer.";
        }
        if (setup == "register")
        {
            if (stage == 2 && cancel.IsEnabled && Find<TextBox>(window, "Browser pairing code")?.Text.Length == 32)
            {
                if (update.IsEnabled || forget.IsEnabled)
                    throw new InvalidOperationException("Registration was mistaken for a verified pairing.");
                var code = Find<TextBox>(window, "Browser pairing code").Text;
                var studio = (StudioWindow)window;
                studio.SelectPage(8);
                studio.UpdateLayout();
                var back = Find<Button>(window, "Show pairing code");
                if (back == null) throw new InvalidOperationException("Overview lost the pending connection.");
                Press(back);
                studio.UpdateLayout();
                if (Find<TextBox>(window, "Browser pairing code")?.Text != code)
                    throw new InvalidOperationException("Returning to the check changed the active code.");
                var draft = Find<TextBox>(window, "Ask Reflex");
                var original = draft.Text;
                var data = new DataObject();
                data.SetText(code);
                var paste = new DataObjectPastingEventArgs(data, false, DataFormats.UnicodeText);
                draft.RaiseEvent(paste);
                if (!paste.CommandCancelled || draft.Text != original || Find<TextBlock>(window, "Task input guidance") == null)
                    throw new InvalidOperationException("A private code was accepted as an Agent task.");
                Press(cancel);
                stage = 3;
            }
            return stage == 3 && !cancel.IsEnabled && pair.IsEnabled && !update.IsEnabled && !forget.IsEnabled &&
                Find<TextBox>(window, "Browser pairing code") == null &&
                Find<TextBlock>(window, "Browser connection")?.Text == "Check cancelled.";
        }
        if (refresh && stage == 2 && cancel.IsEnabled)
        {
            Press(cancel);
            stage = 3;
            return false;
        }
        if (stage == 3 && !cancel.IsEnabled && update.IsEnabled)
        {
            if (Find<TextBlock>(window, "Browser connection")?.Text != "Check cancelled." ||
                !String.IsNullOrEmpty(Find<TextBlock>(window, "Browser window result")?.Text))
                throw new InvalidOperationException("Cancellation did not retire the pending inspection.");
            Press(update);
            stage = 4;
            return false;
        }
        var key = Find<TextBox>(window, "Browser pairing code");
        if (stage == 2 && !refresh && key != null && Regex.IsMatch(key.Text, "^[a-f0-9]{32}$"))
        {
            Console.WriteLine("Browser pairing code: " + key.Text);
            Console.Out.Flush();
            stage = 5;
        }
        if (stage == 4 && cancel.IsEnabled)
        {
            if (key != null && key.Text.Length > 0) throw new InvalidOperationException("Refresh exposed the pairing key.");
            Console.WriteLine("Browser refresh ready.");
            Console.Out.Flush();
            stage = 5;
        }
        var result = Find<TextBlock>(window, "Browser window result");
        if (stage == 5 && result != null && result.Text.StartsWith("Tabs: ", StringComparison.Ordinal) &&
            !cancel.IsEnabled && update.IsEnabled && forget.IsEnabled)
        {
            if (!Regex.IsMatch(result.Text, "^Tabs: " + tabs + @"(?!\d)"))
                throw new InvalidOperationException("Studio tab count differs from the observed Chrome window.");
            bool images = Regex.IsMatch(result.Text, @"Images: 1(?!\d)");
            bool size = result.Text.Contains("64 \u00d7 32");
            if (refresh ? !result.Text.Contains("Media not requested") || images || size : !images || !size)
                throw new InvalidOperationException("Studio media summary differs from the approved fixture.");
            if (!refresh) return true;
            Press(forget);
            stage = 6;
            return false;
        }
        return stage == 6 && pair.IsEnabled && Equals(pair.Content, "Connect Chrome") && !update.IsEnabled && !forget.IsEnabled;
    }

    static bool CheckImageSelection(Window window, ref int stage)
    {
        var review = Command(window, "Review Chrome image");
        var cancel = Command(window, "Cancel check");
        var save = Command(window, "Save image\u2026");
        var queue = Command(window, "Queue image\u2026");
        var automatic = Command(window, "Set up auto collection\u2026");
        // Expansion updates IsVisible during layout. Use the existing dispatcher deadline for all controls.
        if (review == null || cancel == null || save == null || queue == null || automatic == null) return false;
        if (!Tree(window).OfType<Expander>().Any(e => e.IsVisible && Equals(e.Header, "Media Hunter queue")))
            throw new InvalidOperationException("The media queue is missing.");
        if (stage == 1)
        {
            if (!review.IsEnabled || save.IsEnabled || queue.IsEnabled || automatic.IsEnabled ||
                save.IsVisible || queue.IsVisible || automatic.IsVisible)
                throw new InvalidOperationException("The paired Studio did not require a fresh selection.");
            Press(review);
            stage = 2;
        }
        if (stage == 2 && cancel.IsEnabled)
        {
            Console.WriteLine("Browser image review ready.");
            Console.Out.Flush();
            stage = 3;
        }
        if (stage != 3 || cancel.IsEnabled || save?.IsEnabled != true || !queue.IsEnabled || !automatic.IsEnabled) return false;
        var result = Find<TextBlock>(window, "Chrome image selection");
        string url = Environment.GetEnvironmentVariable("REFLEXCORE_EXPECTED_MEDIA_URL");
        bool uhd = url.EndsWith("/review-uhd.png", StringComparison.Ordinal);
        string originalWidth = uhd ? "3840" : "64";
        string expected = Regex.IsMatch(url, @"\.jpe?g$", RegexOptions.IgnoreCase) ? "JPEG"
            : url.EndsWith(".webp", StringComparison.OrdinalIgnoreCase) ? "WebP" : "PNG";
        if (result == null || !result.Text.StartsWith("Expected " + expected + " ", StringComparison.Ordinal) ||
            !result.Text.Contains(uhd ? "3840 \u00d7 2160" : "64 \u00d7 32") || !result.Text.Contains("Quality unknown") ||
            !result.Text.EndsWith("\n" + url, StringComparison.Ordinal))
            throw new InvalidOperationException("Studio did not show the selected image and its quality limits.");
        // The draft must work without touching a folder or activating collection.
        Press(automatic);
        window.UpdateLayout();
        var width = Find<TextBox>(window, "Min width (px)");
        var height = Find<TextBox>(window, "Min height (px)");
        var shape = Find<ComboBox>(window, "Image shape");
        var formats = Find<ComboBox>(window, "Image formats");
        var pixels = Find<ComboBox>(window, "Max pixels");
        var limit = Find<TextBox>(window, "Max images");
        var minimum = Find<TextBox>(window, "Min size (kB)");
        var maximum = Find<TextBox>(window, "Max size (kB)");
        var skip = Find<CheckBox>(window, "Skip identical copies");
        if (skip?.IsChecked != false) throw new InvalidOperationException("Identical files require explicit opt-in.");
        if (minimum?.Text != "" || maximum?.Text != "") throw new InvalidOperationException("Unexpected file size restriction.");
        var choose = Find<Button>(window, "Choose folder and review\u2026");
        var summary = Find<TextBlock>(window, "Collection filter summary");
        if (width?.Text != originalWidth || height?.Text != "1" || shape?.SelectedIndex != 0 || pixels?.SelectedIndex != 0 ||
            formats?.SelectedIndex != 0 || limit?.Text != "16" || choose?.IsEnabled != true || summary == null)
            throw new InvalidOperationException("The initial collection rule did not match the reviewed image.");
        limit.Text = "17";
        if (choose.IsEnabled) throw new InvalidOperationException("A rule exceeded its image budget.");
        limit.Text = "5";
        minimum.Text = "500";
        maximum.Text = "499";
        if (choose.IsEnabled) throw new InvalidOperationException("An inverted byte range was accepted.");
        maximum.Text = "8389";
        if (choose.IsEnabled) throw new InvalidOperationException("The upper bound exceeded the transfer limit.");
        maximum.Text = "500";
        if (!choose.IsEnabled || !summary.Text.Contains("≥ 500 kB") || !summary.Text.Contains("≤ 500 kB"))
            throw new InvalidOperationException("The file size draft did not match the two fields.");
        skip.IsChecked = true;
        if (!summary.Text.Contains("skip identical copies")) throw new InvalidOperationException("The choice did not reach review.");
        maximum.Clear();
        if (!choose.IsEnabled || summary.Text.Contains("≤ 500 kB")) throw new InvalidOperationException("Stale byte limit.");
        width.Text = "2560";
        height.Text = "1440";
        shape.SelectedIndex = 1;
        formats.SelectedIndex = 1;
        if (!choose.IsEnabled || !summary.Text.Contains("landscape") ||
            !summary.Text.Contains("PNG only") || !summary.Text.Contains("5 images"))
            throw new InvalidOperationException("Missing the approved rule limits.");
        var wide = Find<Button>(window, "QHD wallpaper");
        var phone = Find<Button>(window, "Phone wallpaper");
        var reset = Find<Button>(window, "Reset minimums");
        maximum.Text = "400";
        Press(wide);
        if (choose.IsEnabled || maximum.Text != "400") throw new InvalidOperationException("Conflicting maximum was lost.");
        maximum.Text = "700";
        Press(phone);
        if (!choose.IsEnabled || width.Text != "1080" || height.Text != "1920" ||
            shape.SelectedIndex != 2 || minimum.Text != "" || !summary.Text.Contains("portrait"))
            throw new InvalidOperationException("Portrait minimums did not reach review.");
        Press(reset);
        if (!choose.IsEnabled || width.Text != originalWidth || height.Text != "1" || shape.SelectedIndex != 0 ||
            minimum.Text != "" || maximum.Text != "700" || skip.IsChecked != true ||
            formats.SelectedIndex != 1 || limit.Text != "5")
            throw new InvalidOperationException("Reset changed an unrelated approval field.");
        Press(wide);
        if (!choose.IsEnabled || width.Text != "2560" || height.Text != "1440" ||
            shape.SelectedIndex != 1 || minimum.Text != "500" || maximum.Text != "700" ||
            !summary.Text.Contains("≥ 500 kB") || !summary.Text.Contains("≤ 700 kB") ||
            !summary.Text.Contains("PNG only") || !summary.Text.Contains("5 images") || skip.IsChecked != true)
            throw new InvalidOperationException("The wallpaper draft changed unrelated limits.");
        height.Text = "4000";
        if (choose.IsEnabled) throw new InvalidOperationException("An impossible size reached folder selection.");
        pixels.SelectedIndex = 1;
        Press(Find<Button>(window, "4K UHD wallpaper"));
        if (!choose.IsEnabled || width.Text != "3840" || height.Text != "2160" || pixels.SelectedIndex != 0 ||
            shape.SelectedIndex != 1 || minimum.Text != "" || maximum.Text != "700" || skip.IsChecked != true ||
            formats.SelectedIndex != 1 || limit.Text != "5" || !summary.Text.Contains("4K UHD"))
            throw new InvalidOperationException("The 4K preset lost an unrelated choice or the resolution.");
        width.Text = "3841";
        if (choose.IsEnabled) throw new InvalidOperationException("Oversized draft.");
        width.Text = "2160";
        height.Text = "3840";
        shape.SelectedIndex = 2;
        if (!choose.IsEnabled) throw new InvalidOperationException("UHD portrait refused.");
        pixels.SelectedIndex = 1;
        if (choose.IsEnabled) throw new InvalidOperationException("UHD passed a lower pixel limit.");
        Press(Find<Button>(window, "Close filters"));
        window.UpdateLayout();
        if (width.IsVisible || !save.IsEnabled || !automatic.IsEnabled)
            throw new InvalidOperationException("Closing filters affected the image review.");
        // A verified selection is not authorization to open a save dialog or write a file.
        return true;
    }

    public static void Run(string heading, string expectedStatus, string runtime, int expectedTabs, bool refresh, bool reviewImage, bool installed)
    {
        var application = new Application { ShutdownMode = ShutdownMode.OnExplicitShutdown };
        using (var tabs = new Forms.TabControl())
        {
            for (int i = 0; i < 8; i++) tabs.TabPages.Add(new Forms.TabPage());
            var window = new StudioWindow(tabs, "", _ => { }, () => { }, () => "Idle",
                String.IsNullOrEmpty(runtime) ? Environment.CurrentDirectory : runtime, new StudioActions(), false)
            { ShowActivated = false, ShowInTaskbar = false };
            using (var done = new System.Threading.ManualResetEventSlim())
            {
                var elapsed = Stopwatch.StartNew();
                var watch = new DispatcherTimer(DispatcherPriority.Background) { Interval = TimeSpan.FromMilliseconds(20) };
                int stage = 0;
                Task pairing = null;
                Exception failure = null;
                watch.Tick += (sender, args) =>
                {
                    try
                    {
                        if (elapsed.Elapsed.TotalSeconds > 35)
                            throw new TimeoutException("Timed out at Studio Chrome fixture stage " + stage + ".");
                        if (stage == 0)
                        {
                            string header = expectedTabs > 0 || reviewImage ? "Chrome window summary" : "Find a heading in Chrome";
                            var section = Tree(window).OfType<Expander>().SingleOrDefault(element =>
                                element.IsVisible && Equals(element.Header, header));
                            if (section == null) return;
                            if (expectedTabs > 0 && !refresh && !reviewImage &&
                                (section.IsExpanded || Find<Button>(window, "Connect Chrome") == null))
                                throw new InvalidOperationException("Connect Chrome must be visible before expanding setup.");
                            section.IsExpanded = true;
                            stage = 1;
                        }
                        if (reviewImage)
                        {
                            if (!CheckImageSelection(window, ref stage)) return;
                            Console.WriteLine("Studio verified the image selection without saving.");
                            Console.Out.Flush();
                            done.Set();
                            window.Close();
                            return;
                        }
                        if (expectedTabs > 0)
                        {
                            if (installed && !refresh)
                            {
                                if (pairing == null) pairing = PairInstalled(window, expectedTabs);
                                if (!pairing.IsCompleted) return;
                                pairing.GetAwaiter().GetResult();
                            }
                            else if (!CheckWindowSummary(window, expectedTabs, refresh, ref stage)) return;
                            Console.WriteLine(!String.IsNullOrEmpty(Environment.GetEnvironmentVariable("REFLEXCORE_CHROME_WITNESS_SETUP"))
                                ? "Studio completed the host setup check without pairing."
                                : refresh ? "Studio verified refresh and forgot the pairing." :
                                "Studio verified the paired window and opted-in image.");
                            Console.Out.Flush();
                            done.Set();
                            window.Close();
                            return;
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
