using ReflexCore.Vision;
using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Threading;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed partial class GameXView
    {
        void OpenReview()
        {
            if (owner.Armed || activeRun != null || scanning || studio.active != GameXPage) return;
            try
            {
                var clips = PracticeReview.Read(PracticeReview.Location);
                display?.Close();
                var recorded = new LiveWindow(this, clips);
                display = recorded;
                recorded.Closed += (_, _) => { if (display == recorded) display = null; };
                recorded.Show();
                if (windows.SelectedItem is VisionWindowSource source) recorded.CheckPosition(source.Window);
            }
            catch (Exception ex) when (ex is IOException or InvalidDataException or UnauthorizedAccessException or System.Security.SecurityException)
            {
                state.Text = "Could not read the recorded scans. Practice and live viewing are still available.";
            }
        }

        sealed partial class LiveWindow
        {
            // Playback has its own clock and drawing. It never dispatches a
            // GameXUpdate or writes to the live owner, practice ledger or queue.
            void ShowClips(GameXView view, PracticeReview[][] clips, StackPanel body)
            {
                body.Children.Add(Label("RECORDING    /    RUST ANALYSIS", 12, "Accent2"));
                var bar = new WrapPanel();
                var choose = new ComboBox { MinWidth = 146, Margin = new Thickness(0, 0, 8, 4),
                    ItemsSource = clips.Select((c, i) => $"Scan {i + 1}  ·  {c.Length} frames").ToArray(), SelectedIndex = 0 };
                var rates = new[] { 0.5, 1, 2, 4 };
                var speed = new ComboBox { Width = 78, Margin = new Thickness(0, 0, 8, 4),
                    ItemsSource = new[] { "0.5×", "1×", "2×", "4×" }, SelectedIndex = 1 };
                AutomationProperties.SetName(choose, "Recorded scan");
                AutomationProperties.SetName(speed, "Playback speed");
                bar.Children.Add(choose);
                bar.Children.Add(speed);
                var clock = new Stopwatch();
                var timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(50) };
                int index = 0, previous = -1;
                double position = 0, rate = 1;
                var clip = clips[0];
                Space(body, bar, 7);
                var progress = Label("", 12, "Sub");
                Space(body, progress, 3);
                var fill = new Border { CornerRadius = new CornerRadius(2) };
                fill.SetResourceReference(Border.BackgroundProperty, "Accent2");
                var track = new Border { Height = 4, Child = fill, CornerRadius = new CornerRadius(2) };
                track.SetResourceReference(Border.BackgroundProperty, "LivingLine");
                Space(body, track, 6);

                var headline = Heading("", 19);
                headline.TextWrapping = TextWrapping.Wrap;
                AutomationProperties.SetName(headline, "Recorded proposal");
                Space(body, headline, 12);
                var drawing = new Viewbox { Child = Map, MaxHeight = 228, Stretch = Stretch.Uniform };
                Space(body, drawing, 8);
                var controls = new WrapPanel();
                controls.Children.Add(Switch("Edge", true, on => { Map.Edge = on; Map.InvalidateVisual(); }));
                controls.Children.Add(Switch("Features", true, on => { Map.Targets = on; Map.InvalidateVisual(); }));
                controls.Children.Add(Switch("Approaches", true, on => { Map.Entries = on; Map.InvalidateVisual(); }));
                Space(body, controls, 4);
                var detail = Detail("", 13);
                var decision = Label("", 14, "Accent2");
                decision.TextWrapping = TextWrapping.Wrap;
                var alternatives = Detail("", 13);
                Space(body, detail, 7);
                Space(body, decision, 12);
                Space(body, alternatives, 4);
                Space(body, Detail("Recorded geometry only. Circles mark proposals. No game input, verified lineup or battle result.", 12), 12);

                Button play = null;
                play = view.studio.LivingButton("Pause", Toggle);
                play.MinWidth = 78;
                play.Margin = new Thickness(0, 0, 6, 4);
                bar.Children.Add(play);
                var restart = view.studio.LivingButton("Restart", Start);
                restart.Margin = new Thickness(0, 0, 0, 4);
                bar.Children.Add(restart);

                void Render()
                {
                    if (index == previous) return;
                    previous = index;
                    var f = clip[index];
                    var v = f.Values;
                    Map.Show(f.Map);
                    headline.Text = f.Proposed ? $"{f.Distribution}  ·  {v[9]}% reserve" : "Reading the field";
                    string pitch = v[1] > 0 ? $"Card spacing ≈ {v[1] / 10.0:0.#} px at 960 px" : "Card spacing uncertain";
                    detail.Text = $"{v[2]} edge samples   ·   {v[3]} features   ·   {v[4]} approaches\n{pitch}";
                    decision.Text = f.Decision;
                    string costs = f.Proposed ? $"\nCost   ·   Single {v[13]}   ·   Best {v[14]}   ·   Chosen {v[15]}" : "";
                    alternatives.Text = $"{v[5]:N0} options{(v[12] == 1 ? " (limit reached)" : "")}   ·   {v[16]} sectors   ·   {v[10] / 1000.0:0.00} ms in Rust{costs}";
                }

                void Update()
                {
                    position = Math.Min(clip.Last().Time, position + rate * clock.Elapsed.TotalMilliseconds);
                    if (clock.IsRunning) clock.Restart();
                    while (index < clip.Length - 1 && clip[index + 1].Time <= position) index++;
                    Render();
                    fill.RenderTransform = new ScaleTransform(position / clip.Last().Time, 1);
                    progress.Text = $"Frame {index + 1} / {clip.Length}     ·     {position / 1000:0.0} / {clip.Last().Time / 1000.0:0.0} s";
                    if (index == clip.Length - 1)
                    {
                        timer.Stop();
                        clock.Reset();
                        play.Content = "Replay";
                    }
                }

                void Start()
                {
                    clip = clips[choose.SelectedIndex];
                    position = index = 0;
                    previous = -1;
                    play.Content = "Pause";
                    clock.Restart();
                    Update();
                    timer.Start();
                }

                void Toggle()
                {
                    if (index == clip.Length - 1) { Start(); return; }
                    if (clock.IsRunning)
                    {
                        Update();
                        clock.Reset();
                        timer.Stop();
                        if (index < clip.Length - 1) play.Content = "Resume";
                    }
                    else { clock.Restart(); timer.Start(); play.Content = "Pause"; }
                }

                choose.SelectionChanged += (_, _) => { if (choose.SelectedIndex >= 0) Start(); };
                speed.SelectionChanged += (_, _) => { if (speed.SelectedIndex >= 0) { Update(); rate = rates[speed.SelectedIndex]; } };
                timer.Tick += (_, _) => Update();
                Closed += (_, _) => { timer.Stop(); clock.Reset(); };
                Loaded += (_, _) => Start();
            }
        }
    }
}
