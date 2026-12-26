using System;
using System.Linq;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Data;
using System.Windows.Media;
using System.Windows.Shell;
using ReflexCore.Vision;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed partial class GameXView
    {
        readonly Button live;
        readonly Button review;
        readonly Sw fast = new(false)
        {
            Content = "Rust only", Margin = new Thickness(3, 0, 0, 5), Padding = new Thickness(4),
            ToolTip = "On always uses Rust. Off prefers the local model unless Rust did better in three matched pairs of practice results."
        };
        LiveWindow display;
        int[] costs;
        int selected;
        PracticePresentation presentation = new();

        void ResetChoices()
        {
            selected = 0;
            costs = null;
            display?.ShowCosts(null, 0);
        }

        internal void Leave()
        {
            CloseStudy();
            Stop();
            display?.Close();
        }

        void ShowLive()
        {
            if (display?.Reviewing == true) display.Close();
            if (display != null)
            {
                display.WindowState = WindowState.Normal;
                display.Activate();
                return;
            }
            display = new LiveWindow(this);
            display.Closed += (_, _) => display = null;
            display.ShowField(map.Rows, lastMetrics, measuredOpening, showFieldNotes);
            display.Map.Zones = map.Zones;
            display.ShowCosts(costs, selected);
            display.Present(presentation);
            display.Show();
            if (windows.SelectedItem is VisionWindowSource source) display.CheckPosition(source.Window);
        }

        // Mirrors the current request. The viewer does not capture another
        // stream, retain frames or own a second control session.
        sealed partial class LiveWindow : Window
        {
            internal bool Reviewing { get; }
            internal readonly PracticeMap Map = new() { Width = 330, Height = 176 };
            readonly FieldMetrics metrics = new();
            readonly TextBlock reading;
            internal void ShowField(int[][] rows, int[] numbers, bool opening, bool notes)
            {
                Map.Show(rows);
                bool usable = rows != null && numbers?.Length >= 4;
                if (usable) metrics.Show(rows, numbers[2], numbers[3], numbers[1], opening);
                else metrics.Visibility = Visibility.Collapsed;
                reading.Visibility = usable && !notes ? Visibility.Collapsed : Visibility.Visible;
            }

            readonly TextBlock[] route = new TextBlock[3];
            readonly Border[] fill = new Border[3];
            readonly StackPanel options = new();
            readonly StackPanel logic = new();
            readonly TextBlock sourceLabel = Label("", 12, "Sub");
            readonly TextBlock comparison = Label("", 13, "Accent2");
            readonly TextBlock[] stages = new TextBlock[4];
            readonly Border observed = new() { Height = 5, CornerRadius = new CornerRadius(2) };
            readonly Border remaining = new() { Height = 5, CornerRadius = new CornerRadius(2) };
            readonly Sw pin;
            bool placed;

            static TextBlock Mirror(TextBlock source, int size, string key = "Text")
            {
                var block = Label("", size, key);
                block.TextWrapping = TextWrapping.Wrap;
                block.SetBinding(TextBlock.TextProperty, new Binding("Text") { Source = source });
                return block;
            }

            internal LiveWindow(GameXView view, PracticeReview[][] clips = null, bool adjust = false)
            {
                Owner = view.studio;
                Reviewing = clips != null;
                Title = Reviewing ? "ReflexCore · Recorded scans" : "ReflexCore · Live strategy";
                WindowStyle = WindowStyle.None;
                WindowStartupLocation = WindowStartupLocation.CenterOwner;
                ShowActivated = ShowInTaskbar = false;
                UseLayoutRounding = true;
                Width = 444; Height = 683; MinWidth = 328; MinHeight = 318;
                FontFamily = view.studio.FontFamily;
                Resources.MergedDictionaries.Add(view.studio.Resources);
                SetResourceReference(BackgroundProperty, "SurfaceInset");
                SetResourceReference(ForegroundProperty, "Text");
                var frame = new DockPanel();
                var caption = new DockPanel { Height = 42, LastChildFill = true };
                caption.SetResourceReference(System.Windows.Controls.Panel.BackgroundProperty, "HeaderSurface");
                DockPanel.SetDock(caption, Dock.Top);
                frame.Children.Add(caption);

                var bar = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(0, 4, 6, 4) };
                DockPanel.SetDock(bar, Dock.Right);
                WindowChrome.SetIsHitTestVisibleInChrome(bar, true);
                caption.Children.Add(bar);
                pin = Switch("Pin", false, value => Topmost = value);
                pin.ToolTip = "Keep the panel above other windows";
                bar.Children.Add(pin);
                var close = view.studio.LivingButton("×", Close);
                close.Width = 36;
                AutomationProperties.SetName(close, Reviewing ? "Close recordings" : "Close live view");
                bar.Children.Add(close);
                var brand = Heading(Reviewing ? "Recorded scans" : "Live strategy", 16);
                brand.Margin = new Thickness(14, 0, 0, 0);
                brand.TextTrimming = TextTrimming.CharacterEllipsis;
                caption.Children.Add(brand);

                var body = new StackPanel { Margin = new Thickness(15, 11, 15, 15) };
                var scroll = new ScrollViewer { Content = body, VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
                    HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled };
                scroll.Resources[typeof(System.Windows.Controls.Primitives.ScrollBar)] = view.studio.Resources["LivingScroll"];
                var outline = new Border { BorderThickness = new Thickness(1), Child = frame };
                outline.SetResourceReference(Border.BorderBrushProperty, "LivingLine");
                Content = outline;
                WindowChrome.SetWindowChrome(this, CreateCaptionChrome(42));
                StateChanged += (_, _) => frame.Margin = CaptionInset(WindowState == WindowState.Maximized);
                if (Reviewing)
                {
                    frame.Children.Add(scroll);
                    ShowClips(view, clips, body, adjust);
                    return;
                }
                var footer = new DockPanel { Margin = new Thickness(14, 5, 14, 10) };
                DockPanel.SetDock(footer, Dock.Bottom);
                var stop = view.studio.LivingButton("Stop", view.Stop);
                stop.SetBinding(ContentControl.ContentProperty, new Binding("Content") { Source = view.stop });
                stop.SetBinding(IsEnabledProperty, new Binding("IsEnabled") { Source = view.stop });
                DockPanel.SetDock(stop, Dock.Right);
                footer.Children.Add(stop);
                footer.Children.Add(Detail("Move the mouse or press Esc to take over.", 12));
                frame.Children.Add(footer);
                frame.Children.Add(scroll);
                body.Children.Add(sourceLabel);
                var sequence = new System.Windows.Controls.Primitives.UniformGrid { Rows = 1 };
                string[] titles = { "Scan", "Plan", "Deploy", "Check" };
                for (int i = 0; i < stages.Length; i++)
                {
                    var step = stages[i] = Label(titles[i], 13, "Sub");
                    step.TextAlignment = TextAlignment.Center;
                    sequence.Children.Add(step);
                }
                Space(body, sequence, 4);
                Space(body, Mirror(view.screen, 16, "Accent2"), 8);
                var score = Mirror(view.outcome, 23);
                score.FontWeight = FontWeights.SemiBold;
                Space(body, score, 4);
                Space(body, Mirror(view.state, 14, "Accent2"), 4);
                Space(body, Mirror(view.signal, 12, "Sub"), 1);
                Space(body, Mirror(view.summary, 13), 3);
                remaining.SetResourceReference(Border.BackgroundProperty, "LivingLine");
                observed.SetResourceReference(Border.BackgroundProperty, "Accent2");
                remaining.Child = observed;
                Space(body, remaining, 4);
                Space(body, metrics, 6);
                var diagram = new Viewbox { Child = Map, MaxHeight = 208, Stretch = Stretch.Uniform,
                    ToolTip = "Red · boundary     ◇ possible target     • entry     ◉ first choice" };
                diagram.SetBinding(VisibilityProperty, new Binding("Visibility") { Source = view.diagram });
                Space(body, diagram, 8);
                var effects = Mirror(view.effects, 13, "Accent2");
                effects.SetBinding(VisibilityProperty, new Binding("Visibility") { Source = view.effects });
                Space(body, effects, 3);
                var filters = new WrapPanel();
                filters.Children.Add(Switch("Edge", true, on => { Map.Edge = on; Map.InvalidateVisual(); }));
                filters.Children.Add(Switch("Targets", true, on => { Map.Targets = on; Map.InvalidateVisual(); }));
                filters.Children.Add(Switch("Entries", true, on => { Map.Entries = on; Map.InvalidateVisual(); }));
                filters.Children.Add(Switch("Logic", true, on => options.Visibility = on ? Visibility.Visible : Visibility.Collapsed));
                Space(body, filters, 4);
                reading = Mirror(view.steps, 13, "Sub");
                Space(body, reading, 3);
                logic.Visibility = Visibility.Collapsed;
                comparison.TextWrapping = TextWrapping.Wrap;
                comparison.Margin = new Thickness(0, 0, 0, 4);
                AutomationProperties.SetName(comparison, "Route comparison");
                logic.Children.Add(comparison);
                logic.Children.Add(Label("Route costs · lower ranks first", 13, "Accent2"));
                for (int i = 0; i < 3; i++)
                {
                    var row = new DockPanel { Margin = new Thickness(0, 4, 0, 0) };
                    route[i] = Label("", 13);
                    route[i].MinWidth = 140;
                    DockPanel.SetDock(route[i], Dock.Left);
                    row.Children.Add(route[i]);
                    var track = new Border { CornerRadius = new CornerRadius(3), Height = 6, ClipToBounds = true };
                    track.SetResourceReference(Border.BackgroundProperty, "LivingLine");
                    fill[i] = new Border { CornerRadius = new CornerRadius(3) };
                    track.Child = fill[i];
                    row.Children.Add(track);
                    logic.Children.Add(row);
                }
                options.Children.Add(logic);
                Space(options, Mirror(view.plan, 14), 9);
                Space(options, Mirror(view.earlier, 12, "Sub"), 4);
                Space(options, Mirror(view.timing, 12, "Sub"), 5);
                Space(body, options, 9);
            }

            internal void Present(PracticePresentation state)
            {
                if (Reviewing) return;
                sourceLabel.Text = state.Status;
                comparison.Text = state.Comparison;
                comparison.Visibility = state.Comparison.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
                for (int i = 0; i < stages.Length; i++)
                {
                    bool current = i == state.Stage;
                    stages[i].FontWeight = current ? FontWeights.Bold : FontWeights.Normal;
                    stages[i].SetResourceReference(TextBlock.ForegroundProperty, current ? "Accent2" : "Sub");
                }
                remaining.Visibility = state.Total == 0 ? Visibility.Collapsed : Visibility.Visible;
                if (state.Total > 0)
                    observed.RenderTransform = new ScaleTransform((double)state.Observed / state.Total, 1);
            }

            static Sw Switch(string label, bool initial, Action<bool> handler)
            {
                var toggle = new Sw(initial) { Content = label, Padding = new Thickness(3), Margin = new Thickness(0, 0, 5, 0) };
                AutomationProperties.SetName(toggle, label);
                toggle.Changed += handler;
                return toggle;
            }

            internal void ShowCosts(int[] values, int chosen)
            {
                if (Reviewing) return;
                logic.Visibility = values == null ? Visibility.Collapsed : Visibility.Visible;
                if (values == null) return;
                int largest = Math.Max(1, values.Max());
                for (int i = 0; i < 3; i++)
                {
                    bool picked = chosen == i + 1;
                    route[i].Text = $"{(picked ? "●" : "○")}  {i + 1} {(i == 0 ? "group" : "groups")}   ·   {values[i]}";
                    route[i].SetResourceReference(TextBlock.ForegroundProperty, picked ? "Accent2" : "Text");
                    fill[i].RenderTransform = new ScaleTransform((double)values[i] / largest, 1);
                    fill[i].SetResourceReference(Border.BackgroundProperty, picked ? "Accent2" : "Sub");
                }
            }

            [StructLayout(LayoutKind.Sequential)] struct Bounds { public int Left, Top, Right, Bottom; }
            [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr window, out Bounds bounds);

            internal void CheckPosition(IntPtr target)
            {
                var hwnd = new System.Windows.Interop.WindowInteropHelper(this).Handle;
                if (WindowState != WindowState.Normal || !GetWindowRect(target, out var game) || !GetWindowRect(hwnd, out var now))
                {
                    pin.Put(false);
                    Topmost = false;
                    return;
                }
                if (placed && (now.Left >= game.Right || now.Right <= game.Left || now.Top >= game.Bottom || now.Bottom <= game.Top)) return;
                var area = System.Windows.Forms.Screen.FromHandle(target).WorkingArea;
                var dpi = VisualTreeHelper.GetDpi(this);
                int room = Math.Max(area.Right - game.Right, game.Left - area.Left) - 24;
                double available = room / dpi.DpiScaleX;
                bool fits = available >= MinWidth && area.Height / dpi.DpiScaleY >= MinHeight;
                if (fits) Width = Math.Min(Width, available);
                Height = Math.Min(Height, area.Height / dpi.DpiScaleY - 16);
                int width = (int)Math.Ceiling(Width * dpi.DpiScaleX);
                int x = !fits || area.Right - game.Right >= width + 24 ? area.Right - width - 12 : area.Left + 12;
                Left += (x - now.Left) / dpi.DpiScaleX;
                Top += (area.Top + 8 - now.Top) / dpi.DpiScaleY;
                if (!placed || !fits) pin.Put(fits);
                placed = true;
                Topmost = pin.On;
            }
        }
    }
}
