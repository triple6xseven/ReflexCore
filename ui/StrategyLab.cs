using ReflexCore.Vision;
using System;
using System.IO;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    ScrollViewer fieldLab;
    Action stopFieldWatch;

    void ShowFieldLab(bool show)
    {
        if (show && fieldLab == null)
        {
            fieldLab = new ScrollViewer
            {
                Content = FieldLabCard(), Margin = new Thickness(14, 8, 14, 14),
                HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled,
                VerticalScrollBarVisibility = ScrollBarVisibility.Auto
            };
            fieldLab.Resources[typeof(System.Windows.Controls.Primitives.ScrollBar)] = Resources["LivingScroll"];
            body.Children.Add(fieldLab);
        }
        if (fieldLab != null) fieldLab.Visibility = show ? Visibility.Visible : Visibility.Collapsed;
    }

    FrameworkElement FieldLabCard(Action availability = null)
    {
        var box = new StackPanel { Margin = new Thickness(20, 16, 20, 18) };
        box.Children.Add(Label("FIELD LAB    /    READ ONLY", 12, "Accent2"));
        Space(box, Heading("Read a strategy field", 22), 6);
        Space(box, Detail("Compare openings on a sample, a local screenshot, or one window you choose. Pixels stay on this PC. No game input or saved frames."), 4);
        var actions = new WrapPanel();
        var mode = new ComboBox
        {
            ItemsSource = new[] { "Wide line", "Focused push" }, SelectedIndex = 0,
            MinWidth = 148, VerticalAlignment = VerticalAlignment.Center
        };
        AutomationProperties.SetName(mode, "Field lab opening");
        var status = Detail("Try the sample to check the installed reader. On a screenshot, include the field and the entire bottom row of cards.");
        AutomationProperties.SetLiveSetting(status, AutomationLiveSetting.Polite);
        AutomationProperties.SetName(status, "Field lab status");
        var map = new PracticeMap { Width = 330, Height = 176 };
        var chart = new Viewbox { Child = map, Stretch = Stretch.Uniform, MaxHeight = 325 };
        AutomationProperties.SetName(chart, "Strategy field map");
        var results = new StackPanel { Visibility = Visibility.Collapsed };
        var count = Heading("", 17);
        count.TextWrapping = TextWrapping.Wrap;
        var detail = Detail("");
        var metrics = new FieldMetrics { MaxWidth = 560, HorizontalAlignment = HorizontalAlignment.Stretch };
        mode.Margin = new Thickness(0, 0, 9, 0);
        var sample = LivingButton("Try sample", () => Analyze(null), true);
        var image = LivingButton("Open screenshot…", Pick);
        sample.Margin = image.Margin = new Thickness(0, 0, 9, 0);
        actions.Children.Add(sample);
        actions.Children.Add(image);
        actions.Children.Add(mode);
        var sources = new ComboBox { MinWidth = 246, MaxWidth = 410, Margin = new Thickness(0, 0, 9, 0),
            VerticalAlignment = VerticalAlignment.Center, Visibility = Visibility.Collapsed };
        AutomationProperties.SetName(sources, "Field window");
        Button watch = null;
        watch = LivingButton("Watch window…", () =>
        {
            if (fieldWatch != null) { End("Stopped watching. No frames saved."); return; }
            if (sources.SelectedItem is not VisionWindowSource window)
            {
                sources.ItemsSource = ObservationWindows.Choices();
                sources.Visibility = Visibility.Visible;
                sources.IsDropDownOpen = true;
                status.Text = "Choose one 16∶9 game window, then select Watch window again.";
                return;
            }
            if (control != null || active != GameXPage || !box.IsVisible || !actions.IsEnabled) return;
            try
            {
                Clear();
                bool wide = mode.SelectedIndex == 0;
                fieldWatch = new FieldWatch(this, window, wide,
                    scan => Render(scan, "Window", wide, true), End);
                stopFieldWatch = () => End("Stopped watching. No frames saved.");
                sample.IsEnabled = image.IsEnabled = sources.IsEnabled = mode.IsEnabled = false;
                watch.Content = "Stop watching";
                status.Text = "Watching locally · Waiting for a fresh frame…";
                availability?.Invoke();
            }
            catch (Exception ex) when (FieldWatch.Expected(ex))
            {
                End("Window unavailable. Check the selection and installed capture tools.");
            }
        });
        watch.ToolTip = "Choose a visible 16∶9 game window to inspect the field and the card strip. The observer never sends input.";
        sources.DropDownOpened += (_, _) =>
        {
            if (fieldWatch == null && sources.SelectedItem != null)
            {
                var old = (VisionWindowSource)sources.SelectedItem;
                var choices = ObservationWindows.Choices();
                sources.ItemsSource = choices;
                foreach (var choice in choices)
                    if (choice.SameWindow(old)) { sources.SelectedItem = choice; break; }
            }
        };
        actions.Children.Add(sources);
        actions.Children.Add(watch);
        box.IsVisibleChanged += (_, _) => { if (!box.IsVisible) stopFieldWatch?.Invoke(); };
        StateChanged += (_, _) => { if (WindowState == WindowState.Minimized) stopFieldWatch?.Invoke(); };
        Closed += (_, _) => stopFieldWatch?.Invoke();
        PreviewKeyDown += (_, e) =>
        {
            if (e.Key != System.Windows.Input.Key.Escape || fieldWatch == null) return;
            stopFieldWatch?.Invoke();
            e.Handled = true;
        };
        Space(box, actions, 16);
        Space(box, status, 12);

        results.Children.Add(count);
        Space(results, detail, 3);
        Space(results, metrics, 11);
        Space(results, chart, 10);
        var layers = new WrapPanel { HorizontalAlignment = HorizontalAlignment.Center };
        void Layer(string label, Action<bool> set)
        {
            var toggle = new Sw(true) { Content = label, Padding = new Thickness(4), Margin = new Thickness(6, 0, 6, 0) };
            AutomationProperties.SetName(toggle, label);
            toggle.Changed += value => { set(value); map.InvalidateVisual(); };
            layers.Children.Add(toggle);
        }
        Layer("Boundary", on => map.Edge = on);
        Layer("Targets", on => map.Targets = on);
        Layer("Entries", on => map.Entries = on);
        Space(results, layers, 9);
        Space(results, Detail("Red marks trace the boundary. Diamonds mark potential targets. Dots show entries and the ring marks the first choice. Counts reflect this scan only.", 12), 8);
        Space(box, results, 14);
        Space(box, Detail("Live controls require a separately enrolled private simulator and matching signed controller.", 12), 15);

        void Clear()
        {
            map.Show(null);
            results.Visibility = Visibility.Collapsed;
        }

        void End(string reason)
        {
            stopFieldWatch = null;
            var previous = fieldWatch;
            fieldWatch = null;
            previous?.Dispose();
            Clear();
            sample.IsEnabled = image.IsEnabled = sources.IsEnabled = mode.IsEnabled = true;
            watch.Content = "Watch window…";
            status.Text = reason;
            availability?.Invoke();
        }

        void Render(StrategySnapshot.Scan scan, string name, bool wide, bool live)
        {
            if (scan == null)
            {
                Clear();
                status.Text = "Watching locally · Waiting for a fresh frame…";
                return;
            }
            var edge = scan.edge switch { 0 => "Observed edge", 1 => "Projected edge", _ => "No supported edge" };
            count.Text = $"{scan.visible.Length} visible cards   ·   {edge}";
            detail.Text = $"{name}   ·   {(wide ? "Wide line" : "Focused push")}" +
                (live ? $"   ·   Scan {scan.seq:N0}   ·   {DateTime.Now:HH:mm:ss}" : "");
            metrics.Show(scan.map, scan.routes, scan.us, scan.row.Length, true);
            map.Show(scan.map);
            results.Visibility = Visibility.Visible;
            string message = scan.row.Length == 0 ? "No route found. Include the field boundary." :
                scan.visible.Length == 0 ? "The outline is visible. The reader could not separate the cards." :
                "Inspect the proposed opening with the layers below.";
            string next = (live ? "Watching locally · No input · " : "") + message;
            if (next != status.Text) status.Text = next;
        }

        void Pick()
        {
            var dialog = new Microsoft.Win32.OpenFileDialog
            {
                Title = "Choose one 16∶9 field screenshot", Filter = "PNG or JPEG|*.png;*.jpg;*.jpeg",
                CheckFileExists = true, Multiselect = false
            };
            if (dialog.ShowDialog(this) == true) Analyze(dialog.FileName);
        }

        async void Analyze(string file)
        {
            if (!actions.IsEnabled) return;
            bool wide = mode.SelectedIndex == 0;
            actions.IsEnabled = false;
            map.Show(null);
            results.Visibility = Visibility.Collapsed;
            status.Text = "Reading locally…";
            try
            {
                byte[] pixels = await Task.Run(() => file == null ? StrategySnapshot.Sample() : StrategySnapshot.Load(file));
                var scan = await Task.Run(() => StrategySnapshot.Analyze(projectRoot, pixels, wide));
                var name = file == null ? "Synthetic sample" : "Local screenshot";
                Render(scan, name, wide, false);
            }
            catch (Exception ex) when (ex is IOException || ex is InvalidDataException || ex is UnauthorizedAccessException ||
                ex is ArgumentException || ex is InvalidOperationException || ex is NotSupportedException ||
                ex is FormatException || ex is System.ComponentModel.Win32Exception ||
                ex is System.Runtime.InteropServices.COMException || ex is System.Security.SecurityException)
            {
                status.Text = ex is FileNotFoundException || ex is DirectoryNotFoundException || file == null
                    ? "The field reader is unavailable. Repair this installation or build the release binaries."
                    : "Use a local 16∶9 PNG or JPEG, 480–4096 px wide and at most 16 MB. Check the sample if this persists.";
            }
            finally { actions.IsEnabled = true; }
        }
        return LivingCard(box);
    }
}
