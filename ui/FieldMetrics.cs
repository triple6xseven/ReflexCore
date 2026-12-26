using System;
using System.Globalization;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    // One measurement per completed read. Never accumulate results from
    // repeated frames or infer a number of battles from the route count.
    sealed class FieldMetrics : UniformGrid
    {
        readonly TextBlock[] values = new TextBlock[4];
        readonly TextBlock candidates;

        internal FieldMetrics()
        {
            Rows = 1;
            Columns = 4;
            Visibility = Visibility.Collapsed;
            ToolTip = "The Rust time includes field detection and ranking. Targets are occupied map cells. Openings count scored landing options. Entries include fallback points. A dash means the controller supplied no count.";
            string[] labels = { "OPENINGS", "RUST · ms", "ENTRIES", "TARGETS" };
            for (int i = 0; i < labels.Length; i++)
            {
                var cell = new StackPanel();
                var caption = Label(labels[i], 10, "Sub");
                if (i == 0) candidates = caption;
                caption.HorizontalAlignment = HorizontalAlignment.Center;
                var number = values[i] = Label("—", 18, "Text");
                number.FontWeight = FontWeights.SemiBold;
                cell.Children.Add(new Viewbox { Child = number, Stretch = Stretch.Uniform,
                    StretchDirection = StretchDirection.DownOnly, Height = 24 });
                cell.Children.Add(caption);
                var tile = new Border { CornerRadius = new CornerRadius(7), Padding = new Thickness(3, 5, 3, 5),
                    Margin = new Thickness(2, 0, 2, 0), Child = cell };
                tile.SetResourceReference(Border.BackgroundProperty, "SurfaceInset");
                Children.Add(tile);
            }
        }

        internal void Show(int[][] map, int plans, int us, int entries, bool opening)
        {
            int targets = 0;
            foreach (var row in map)
                for (int mask = row[2]; mask != 0; mask &= mask - 1) targets++;
            candidates.Text = opening ? "OPENINGS" : "ROUTES";
            values[0].Text = plans > 0 || entries == 0 ? plans.ToString("N0", CultureInfo.CurrentCulture) : "—";
            values[1].Text = (us / 1000.0).ToString(us < 1000 ? "0.00" : "0.0", CultureInfo.CurrentCulture);
            values[2].Text = entries.ToString(CultureInfo.CurrentCulture);
            values[3].Text = targets.ToString(CultureInfo.CurrentCulture);
            AutomationProperties.SetName(this, $"{candidates.Text} {values[0].Text}, Rust {values[1].Text} milliseconds, {entries} entries, {targets} target cells");
            Visibility = Visibility.Visible;
        }
    }
}
