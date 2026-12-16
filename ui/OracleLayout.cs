using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed partial class OracleView
    {
        readonly CheckBox inspect = new() { Content = "World State", Visibility = Visibility.Collapsed };
        readonly TextBlock continuity = Detail("", 12);
        readonly TextBlock locations = Detail("", 12);
        readonly ColumnDefinition inspector = new() { Width = new GridLength(0), MaxWidth = 294 };
        static readonly string[] Cells = {
            "Top left", "Top", "Top right", "Left", "Center", "Right", "Bottom left", "Bottom", "Bottom right"
        };

        // This occupies part of the preview, never covers pixels or moves the Stop button.
        Grid WithInspector(Grid image)
        {
            var viewport = new Grid();
            viewport.ColumnDefinitions.Add(new ColumnDefinition());
            viewport.ColumnDefinitions.Add(inspector);
            viewport.Children.Add(image);
            var contents = new StackPanel { Margin = new Thickness(10, 4, 6, 4) };
            contents.Children.Add(Heading("World State", 14));
            continuity.SetResourceReference(TextBlock.ForegroundProperty, "Accent2");
            AutomationProperties.SetAutomationId(continuity, "Layout status");
            AutomationProperties.SetAutomationId(locations, "Layout words");
            Space(contents, continuity, 6);
            AddFocus(contents);
            Space(contents, locations, 9);
            Space(contents, Detail("OCR candidates only. Position and repetition do not verify meaning.", 11), 9);
            var scroll = new ScrollViewer { Content = contents, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled,
                VerticalScrollBarVisibility = ScrollBarVisibility.Auto, Visibility = Visibility.Collapsed };
            Grid.SetColumn(scroll, 1);
            viewport.Children.Add(scroll);
            inspect.ToolTip = "See possible labels by area and compare consecutive readings.";
            inspect.Checked += Toggle;
            inspect.Unchecked += Toggle;
            void Toggle(object sender, RoutedEventArgs args)
            {
                bool on = inspect.IsChecked == true;
                scroll.Visibility = on ? Visibility.Visible : Visibility.Collapsed;
                inspector.Width = on ? new GridLength(0.64, GridUnitType.Star) : new GridLength(0);
                if (on && drawn?.IsFresh(FreshMs) == true && session?.CanPresent(drawn) == true)
                    ShowLayout();
                else ClearLayout();
            }
            return viewport;
        }

        void ClearLayout(bool replacing = false)
        {
            if (!replacing)
            {
                Withdraw();
                focus.Visibility = counters.IsChecked == true ? Visibility.Collapsed : Visibility.Visible;
            }
            continuity.Text = "Waiting for a fresh reading.";
            locations.Text = "";
        }

        void ShowLayout()
        {
            if (inspect.IsChecked != true || reader?.Result == null) return;
            var reading = reader.Result;
            var layout = reading.spatial;
            focus.Visibility = counters.IsChecked == true ? Visibility.Collapsed : Visibility.Visible;
            ShowFocus();
            var current = new HashSet<WindowTextReader.Word>(shown);
            bool Visible(int index) => current.Contains(reading.labels[index]);
            bool cueVisible = layout.cue_word is int ordinal && Visible(ordinal - 1) &&
                (layout.cue == "reconnect" || layout.anchors[ordinal - 1].right_of is int before && Visible(before - 1));
            var cells = new List<string>();
            int repeated = 0;
            foreach (int i in Enumerable.Range(0, reading.labels.Length).Where(Visible)
                .OrderBy(i => layout.anchors[i].cell).ThenBy(i => reading.labels[i].top).ThenBy(i => reading.labels[i].left))
            {
                var a = layout.anchors[i];
                var w = reading.labels[i];
                if (a.seen > 1) repeated++;
                string field = a.number_like ? " · number?" : "";
                string nearby = a.right_of is int k && Visible(k - 1) ? $" · after {reading.labels[k - 1].text}" : "";
                cells.Add($"{Cells[a.cell]} · {w.text}{field}\n{a.seen} read{(a.seen == 1 ? "" : "s")}{nearby}");
            }
            string state = cueVisible ? $"Possible {layout.cue} prompt. Tracking reset." : layout.boundary switch
            {
                "compared" => $"{repeated} repeated · {cells.Count - repeated} first readings",
                "geometry" => "Source size changed. Tracking reset.",
                "gap" => "Reading gap. Tracking reset.",
                "changed" => "Large scene change. Tracking reset.",
                "prompt" => "Interrupted sequence. Tracking reset.",
                "partial" => "Partial reading. Tracking reset.",
                _ => "First reading."
            };
            if (layout.row_motion is WindowTextReader.RowMotion m && Visible(m.upper - 1) && Visible(m.lower - 1))
                state += $"\nText rows moved {(m.dy > 0 ? "down" : "up")} ≈ {Math.Abs(m.dy)} px.";
            continuity.Text = $"{state}\nFrame {drawn.Sequence} · Layout {reading.reconcile_us} µs";
            locations.Text = cells.Count > 0 ? string.Join("\n\n", cells) :
                counters.IsChecked == true ? "No small bright counters in view. Turn off Small counters for ordinary text." :
                "No matching words in view.";
        }
    }
}
