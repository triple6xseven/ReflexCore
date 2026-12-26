using System;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    // The operator sees which slot boundaries were recovered. No card art,
    // unit labels, assumed quantities or click coordinates are exposed.
    sealed class FieldStrip : FrameworkElement
    {
        int[][] cards = Array.Empty<int[]>();
        internal void Show(int[][] slots)
        {
            cards = slots ?? Array.Empty<int[]>();
            Visibility = cards.Length == 0 ? Visibility.Collapsed : Visibility.Visible;
            InvalidateVisual();
        }

        protected override void OnRender(DrawingContext dc)
        {
            if (ActualWidth <= 0 || ActualHeight <= 0) return;
            var fill = TryFindResource("Accent2") as Brush ?? Brushes.SkyBlue;
            var rail = TryFindResource("SurfaceInset") as Brush ?? Brushes.Black;
            dc.DrawRoundedRectangle(rail, null, new Rect(RenderSize), 4, 4);
            foreach (var slot in cards)
            {
                double left = Math.Max(0, slot[0] - slot[1] * .5) / 960;
                double right = Math.Min(960, slot[0] + slot[1] * .5) / 960;
                dc.DrawRoundedRectangle(fill, null, new Rect(ActualWidth * left + 1, 3,
                    Math.Max(1, ActualWidth * (right - left) - 2), Math.Max(1, ActualHeight - 6)), 2, 2);
            }
        }
    }

    // Both views consume the same numeric read. Opening the small window
    // never starts a second capture or sends pixels to the renderer.
    sealed class FieldDisplay : StackPanel
    {
        readonly FieldStrip strip = new() { Height = 14, ToolTip = "Visible card slots along the bottom bar" };
        readonly TextBlock count = Heading("", 17);
        readonly TextBlock detail = Detail("");
        readonly FieldMetrics metrics = new() { MaxWidth = 560 };
        readonly PracticeMap map = new() { Width = 330, Height = 176 };
        readonly Viewbox chart;
        readonly WrapPanel layers;

        internal FieldDisplay()
        {
            Visibility = Visibility.Collapsed;
            count.TextWrapping = TextWrapping.Wrap;
            Children.Add(count);
            Space(this, detail, 3);
            Space(this, metrics, 11);
            chart = new Viewbox { Child = map, Stretch = Stretch.Uniform, MaxHeight = 325 };
            AutomationProperties.SetName(chart, "Strategy field map");
            Space(this, chart, 10);
            AutomationProperties.SetName(strip, "Observed card positions");
            Space(this, strip, 5);
            layers = new WrapPanel { HorizontalAlignment = HorizontalAlignment.Center };
            void Layer(string label, Action<bool> set)
            {
                var toggle = new Sw(true) { Content = label, Padding = new Thickness(4), Margin = new Thickness(5, 0, 5, 0) };
                AutomationProperties.SetName(toggle, label);
                toggle.Changed += value => { set(value); map.InvalidateVisual(); };
                layers.Children.Add(toggle);
            }
            Layer("Boundary", on => map.Edge = on);
            Layer("Targets", on => map.Targets = on);
            Layer("Entries", on => map.Entries = on);
            Space(this, layers, 9);
        }

        internal void Show(StrategySnapshot.Scan scan, string line = "", bool wide = true)
        {
            var field = scan?.Menu == null ? scan : null;
            map.Shortlist = field?.row;
            map.Approaches = field?.approaches;
            map.Span = wide ? 175 : 94;
            map.Show(field?.map);
            strip.Show(field?.visible);
            if (scan == null) { Visibility = Visibility.Collapsed; return; }
            chart.Visibility = layers.Visibility = metrics.Visibility =
                field == null ? Visibility.Collapsed : Visibility.Visible;
            if (field == null)
            {
                count.Text = scan.Menu + " · Waiting for a field";
                detail.Text = line;
                Visibility = Visibility.Visible;
                return;
            }
            var edge = scan.edge switch
            {
                0 => "Observed edge",
                1 => "Projected edge",
                _ when scan.visible.Length > 0 => "Boundary hidden · Show the opening view",
                _ => "No supported edge"
            };
            var cards = scan.visible.Length == 1 ? "1 visible card" : $"{scan.visible.Length} visible cards";
            count.Text = $"{cards}   ·   {edge}";
            int areas = scan.approaches.Length;
            detail.Text = areas == 0 ? line : line + Environment.NewLine +
                (areas == 1 ? "1 possible target area" : $"{areas} possible target areas") + "  ·  Gold dotted lines";
            metrics.Show(scan.map, scan.routes, scan.us, scan.row.Length, true);
            Visibility = Visibility.Visible;
        }
    }

    Window FieldMonitor(FieldDisplay display, TextBlock status, Action stopWatching)
    {
        var monitor = new Window
        {
            Owner = this, Title = "ReflexCore · Field lab", ShowInTaskbar = false, ShowActivated = false,
            Width = 444, Height = Math.Min(564, SystemParameters.WorkArea.Height),
            MinWidth = 310, MinHeight = 240, Topmost = true, FontFamily = FontFamily,
            WindowStartupLocation = WindowStartupLocation.CenterOwner, UseLayoutRounding = true
        };
        monitor.Resources.MergedDictionaries.Add(Resources);
        monitor.SetResourceReference(BackgroundProperty, "HeaderSurface");
        monitor.SetResourceReference(ForegroundProperty, "Text");
        var dock = new DockPanel { Margin = new Thickness(14) };
        var bar = new DockPanel { Margin = new Thickness(0, 0, 0, 9) };
        var pin = new Sw(true) { Content = "Pin", Padding = new Thickness(4) };
        pin.Changed += value => monitor.Topmost = value;
        DockPanel.SetDock(pin, Dock.Right);
        bar.Children.Add(pin);
        var label = Label(fieldWatch != null ? "FIELD LAB    /    LIVE   ·   READ ONLY" : "FIELD LAB    /    PREVIEW", 12, "Accent2");
        label.FontWeight = FontWeights.SemiBold;
        label.TextTrimming = TextTrimming.CharacterEllipsis;
        label.VerticalAlignment = VerticalAlignment.Center;
        bar.Children.Add(label);
        DockPanel.SetDock(bar, Dock.Top);
        dock.Children.Add(bar);
        var footer = new DockPanel { Margin = new Thickness(0, 9, 0, 0) };
        var stopButton = LivingButton("Stop", stopWatching);
        stopButton.IsEnabled = fieldWatch != null;
        AutomationProperties.SetName(stopButton, "Stop watching");
        DockPanel.SetDock(stopButton, Dock.Right);
        footer.Children.Add(stopButton);
        var message = Detail("", 12);
        message.Margin = new Thickness(0, 0, 8, 0);
        message.SetBinding(TextBlock.TextProperty, new System.Windows.Data.Binding("Text") { Source = status });
        footer.Children.Add(message);
        DockPanel.SetDock(footer, Dock.Bottom);
        dock.Children.Add(footer);
        var scroll = new ScrollViewer { Content = display, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled,
            VerticalScrollBarVisibility = ScrollBarVisibility.Auto };
        scroll.Resources[typeof(System.Windows.Controls.Primitives.ScrollBar)] = Resources["LivingScroll"];
        dock.Children.Add(scroll);
        monitor.Content = dock;
        monitor.PreviewKeyDown += (_, e) =>
        {
            if (e.Key != System.Windows.Input.Key.Escape) return;
            e.Handled = true;
            if (fieldWatch != null) stopWatching();
            else monitor.Close();
        };
        return monitor;
    }
}
