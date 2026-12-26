using ReflexCore.Vision;
using System;
using System.IO;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;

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
        var results = new FieldDisplay();
        Window monitor = null;
        FieldDisplay compact = null;
        StrategySnapshot.Scan latest = null;
        string caption = "";
        bool lastWide = true;
        var pop = LivingButton("Pop out", () =>
        {
            if (monitor != null) { monitor.Activate(); return; }
            compact = new FieldDisplay();
            compact.Show(latest, caption, lastWide);
            monitor = FieldMonitor(compact, status, () => stopFieldWatch?.Invoke());
            monitor.Closed += (_, _) => { compact = null; monitor = null; };
            monitor.Show();
        });
        pop.Margin = new Thickness(9, 0, 0, 0);
        pop.ToolTip = "Pin a compact field map and current measurements above other windows.";
        pop.IsEnabled = false;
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
                status.Text = "Choose a game window, then select Watch window again. Centered black bars are detected automatically.";
                return;
            }
            if (control != null || active != GameXPage || !box.IsVisible || !actions.IsEnabled) return;
            try
            {
                monitor?.Close();
                Clear();
                bool wide = mode.SelectedIndex == 0;
                fieldWatch = new FieldWatch(this, window, wide,
                    scan => Render(scan, fieldWatch?.SizeLabel ?? "Window", wide, true), End);
                stopFieldWatch = () => End("Stopped watching. No frames saved.");
                sample.IsEnabled = image.IsEnabled = sources.IsEnabled = mode.IsEnabled = false;
                watch.Content = "Stop watching";
                pop.IsEnabled = true;
                status.Text = "Watching locally · Waiting for a fresh frame…";
                availability?.Invoke();
            }
            catch (Exception ex) when (FieldWatch.Expected(ex))
            {
                End("Window unavailable. Check the selection and installed capture tools.");
            }
        });
        watch.ToolTip = "Show the whole field and the card strip. A centered 16∶9 field with black bars is supported. The observer never sends input.";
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
        actions.Children.Add(pop);
        box.IsVisibleChanged += (_, _) =>
        {
            if (box.IsVisible) return;
            stopFieldWatch?.Invoke();
            monitor?.Close();
        };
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

        Space(box, results, 14);
        Space(results, Detail("Red marks show the boundary. The ring and linked squares show the opening. A separate square marks a fallback. Gold dots link entries to nearby textured areas. Diamonds mark possible targets. Building types are unknown. The strip shows detected cards.", 12), 8);
        Space(box, Detail("Live controls require a separately enrolled private simulator and matching signed controller.", 12), 15);

        void Clear()
        {
            latest = null;
            results.Show(null);
            compact?.Show(null);
            pop.IsEnabled = fieldWatch != null;
        }

        void End(string reason)
        {
            stopFieldWatch = null;
            var previous = fieldWatch;
            fieldWatch = null;
            previous?.Dispose();
            monitor?.Close();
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
                status.Text = fieldWatch?.Waiting ?? "Watching locally · Waiting for a fresh frame…";
                return;
            }
            latest = scan;
            caption = name + (scan.Menu == null ? (wide ? "   ·   Wide line" : "   ·   Focused push") : "") +
                (live ? $"   ·   Scan {scan.seq:N0}   ·   {DateTime.Now:HH:mm:ss}" : "");
            lastWide = wide;
            results.Show(scan, caption, wide);
            compact?.Show(scan, caption, wide);
            pop.IsEnabled = true;
            string message = scan.home ? "Home controls visible. Open a field to see its boundary and army." :
                scan.Menu != null ? "Open the battlefield to see the deployment boundary and army." :
                scan.row.Length == 0 && scan.visible.Length != 0 ? "Cards visible. Show the deployment boundary to calculate an opening." :
                scan.row.Length == 0 ? "No route found. Include the field boundary." :
                scan.visible.Length == 0 ? "The outline is visible. The reader could not separate the cards." :
                "Proposed opening · Bottom bar measured.";
            string next = (live ? "Watching locally · No input · " : "") + message;
            if (next != status.Text) status.Text = next;
        }

        void Pick()
        {
            var dialog = new Microsoft.Win32.OpenFileDialog
            {
                Title = "Choose a field screenshot", Filter = "PNG or JPEG|*.png;*.jpg;*.jpeg",
                CheckFileExists = true, Multiselect = false
            };
            if (dialog.ShowDialog(this) == true) Analyze(dialog.FileName);
        }

        async void Analyze(string file)
        {
            if (!actions.IsEnabled) return;
            bool wide = mode.SelectedIndex == 0;
            actions.IsEnabled = false;
            Clear();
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
                    : "Use a 16∶9 field, with or without centered black bars. Local PNG or JPEG, 480–4096 px wide, at most 16 MB.";
            }
            finally { actions.IsEnabled = true; }
        }
        return LivingCard(box);
    }
}
