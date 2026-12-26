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

    FrameworkElement FieldLabCard()
    {
        var box = new StackPanel { Margin = new Thickness(20, 16, 20, 18) };
        box.Children.Add(Label("FIELD LAB    /    OFFLINE", 12, "Accent2"));
        Space(box, Heading("Read a strategy field", 22), 6);
        Space(box, Detail("Run the Rust reader on a generated test pattern or your own 16∶9 PNG or JPEG. No window control, upload or saved image."), 4);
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
        AutomationProperties.SetName(chart, "Offline strategy map");
        var results = new StackPanel { Visibility = Visibility.Collapsed };
        var count = Heading("", 17);
        count.TextWrapping = TextWrapping.Wrap;
        var detail = Detail("");
        var sample = LivingButton("Try sample", () => Analyze(null), true);
        var image = LivingButton("Open screenshot…", Pick);
        sample.Margin = image.Margin = new Thickness(0, 0, 9, 0);
        actions.Children.Add(sample);
        actions.Children.Add(image);
        actions.Children.Add(mode);
        Space(box, actions, 16);
        Space(box, status, 12);

        results.Children.Add(count);
        Space(results, detail, 3);
        Space(results, chart, 14);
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
        Space(results, Detail("Red marks trace the boundary. Crosses mark possible targets. The ring marks the proposed entry. Entries are estimates. This check creates no battle history.", 12), 8);
        Space(box, results, 14);
        Space(box, Detail("Live controls require a separately enrolled private simulator and matching signed controller.", 12), 15);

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
                var edge = scan.edge switch { 0 => "Observed edge", 1 => "Projected edge", _ => "No supported edge" };
                count.Text = $"{scan.visible.Length} visible cards   ·   {scan.row.Length} proposed entries";
                detail.Text = $"{name}   ·   {(wide ? "Wide line" : "Focused push")}   ·   {edge}   ·   {scan.us / 1000.0:0.0} ms in Rust";
                map.Show(scan.map);
                results.Visibility = Visibility.Visible;
                status.Text = scan.row.Length == 0 ? "No route found. Try a wider view with the boundary visible." :
                    scan.visible.Length == 0 ? "The outline is visible. The reader could not separate the cards." :
                    "Scan complete. Switch the layers below to examine the proposed approach.";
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
