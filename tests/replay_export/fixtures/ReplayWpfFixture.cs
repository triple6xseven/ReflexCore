using System;
using System.Diagnostics;
using System.IO;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Threading;

internal sealed class WpfFixture : Window
{
    readonly FixtureSession session;
    readonly Canvas actions = new Canvas();
    readonly Button export, preview;
    readonly TextBlock report = new TextBlock { FontSize = 23, VerticalAlignment = VerticalAlignment.Center };
    readonly Border band = new Border { Background = Brushes.AliceBlue, Padding = new Thickness(12) };
    readonly DispatcherTimer pulse = new DispatcherTimer();
    CancellationTokenSource publication = new CancellationTokenSource();

    WpfFixture(FixtureSession session)
    {
        this.session = session;
        Title = "Replay Export WPF";
        AutomationProperties.SetAutomationId(this, "ReplayWpfFixture");
        Width = 444; Height = 306;
        ResizeMode = ResizeMode.CanMinimize;
        WindowStartupLocation = WindowStartupLocation.Manual;
        Left = SystemParameters.WorkArea.Left + 24; Top = SystemParameters.WorkArea.Top + 24;
        ShowActivated = false;
        Background = Brushes.White;
        FontFamily = new FontFamily("Segoe UI");
        var page = new Grid { Margin = new Thickness(12) };
        page.RowDefinitions.Add(new RowDefinition { Height = new GridLength(36) });
        page.RowDefinitions.Add(new RowDefinition { Height = new GridLength(66) });
        page.RowDefinitions.Add(new RowDefinition());
        page.Children.Add(new TextBlock { Text = "Export workspace", FontSize = 19, FontWeight = FontWeights.Bold });
        AutomationProperties.SetAutomationId(report, "ReportState");
        band.Child = report;
        Grid.SetRow(band, 1); page.Children.Add(band);
        Grid.SetRow(actions, 2); page.Children.Add(actions);
        export = MakeButton("ExportAction"); preview = MakeButton("PreviewAction");
        export.Click += (sender, e) => ExportClicked();
        preview.Click += (sender, e) => {
            CancelPublication();
            session.Record("accepted", "Preview");
            ShowReport("Preview 042");
            session.Record("settled", "Preview");
        };
        Content = page;
        session.ResetView = Reset;
        session.SwapView = ArrangeActions;
        session.ReferenceView = () => { CancelPublication(); ShowReport(FixtureSession.Success); };
        session.CloseView = Close;
        pulse.Interval = TimeSpan.FromMilliseconds(120);
        pulse.Tick += (s, e) => { session.Poll(); band.InvalidateVisual(); };
        ContentRendered += FirstPaint;
        Closing += (s, e) => session.Detach();
        Closed += (s, e) => { pulse.Stop(); publication.Cancel(); publication.Dispose(); };
    }

    void FirstPaint(object sender, EventArgs e)
    {
        ContentRendered -= FirstPaint;
        Reset();
        pulse.Start();
        session.SignalReady(new System.Windows.Interop.WindowInteropHelper(this).Handle);
    }

    Button MakeButton(string id)
    {
        // Keep a genuine WPF Button and its UIA peer. The template renders the
        // same pixels on hover/focus so a read-only reference needs no input.
        var button = new Button { Width = 124, Height = 37, FontSize = 14, FocusVisualStyle = null };
        var border = new FrameworkElementFactory(typeof(Border));
        border.SetValue(Border.BackgroundProperty, Brushes.WhiteSmoke);
        border.SetValue(Border.BorderBrushProperty, Brushes.SlateGray);
        border.SetValue(Border.BorderThicknessProperty, new Thickness(1));
        var caption = new FrameworkElementFactory(typeof(ContentPresenter));
        caption.SetValue(HorizontalAlignmentProperty, HorizontalAlignment.Center);
        caption.SetValue(VerticalAlignmentProperty, VerticalAlignment.Center);
        border.AppendChild(caption);
        button.Template = new ControlTemplate(typeof(Button)) { VisualTree = border };
        AutomationProperties.SetAutomationId(button, id);
        actions.Children.Add(button);
        return button;
    }

    void ArrangeActions()
    {
        string layout = session.Layout;
        Point upper = new Point(267, 9), lower = new Point(267, 64);
        if (layout == "moved") { upper = new Point(21, 60); lower = new Point(194, 60); }
        if (layout == "stacked") { upper = new Point(24, 66); lower = new Point(24, 12); }
        bool flip = layout == "swapped" || layout == "decoy";
        var a = flip ? lower : upper; var b = flip ? upper : lower;
        Canvas.SetLeft(export, a.X); Canvas.SetTop(export, a.Y);
        Canvas.SetLeft(preview, b.X); Canvas.SetTop(preview, b.Y);
        export.Content = "Export";
        preview.Content = layout == "duplicate" ? "Export" : layout == "decoy" ? "Export preview" : "Preview";
        AutomationProperties.SetName(export, (string)export.Content);
        AutomationProperties.SetName(preview, (string)preview.Content);
        export.Visibility = layout == "absent" ? Visibility.Collapsed : Visibility.Visible;
        export.IsEnabled = layout != "disabled";
        export.Opacity = export.IsEnabled ? 1 : 0.55;
    }

    void ShowReport(string state)
    {
        report.Text = state;
        AutomationProperties.SetName(report, state);
        session.Record("screen", state);
    }

    void Reset()
    {
        CancelPublication();
        ArrangeActions();
        ShowReport(session.Layout == "stale" ? FixtureSession.Stale : FixtureSession.Ready);
    }

    void CancelPublication()
    {
        publication.Cancel();
        publication.Dispose();
        publication = new CancellationTokenSource();
    }

    async void ExportClicked()
    {
        CancelPublication();
        var token = publication.Token;
        session.Record("accepted", "Export");
        int seed = session.Seed;
        string mode = session.Effect;
        // The WPF app stages its file before displaying the result. Resume on its
        // dispatcher and retain the actual observed timing in the independent log.
        int fileMs = 48 + (seed * 101 + 29) % 271;
        int screenMs = fileMs + 405 + (seed * 53 + 17) % 712;
        var clock = Stopwatch.StartNew();
        async Task Until(int ms)
        {
            await Task.Delay((int)Math.Max(1L, ms - clock.ElapsedMilliseconds), token);
            token.ThrowIfCancellationRequested();
        }
        try
        {
            if (mode == "non-overlap")
            {
                await Until(105 + seed % 120); ShowReport(FixtureSession.Success);
                await Until(1700); ShowReport(FixtureSession.Wrong);
                await Until(2350 + seed % 163); session.Publish(true, false);
            }
            else
            {
                await Until(fileMs);
                if (mode != "missing") session.Publish(mode != "screen-only" && mode != "neither", mode == "locked");
                await Until(screenMs);
                ShowReport(mode == "file-only" || mode == "neither" ? FixtureSession.Wrong : FixtureSession.Success);
                if (mode == "overwrite")
                {
                    await Until(2180 + seed % 321); session.Publish(false, false);
                }
                if (mode == "early-banner")
                {
                    await Until(screenMs + 1450); ShowReport(FixtureSession.Wrong);
                }
            }
            session.Record("settled", "Export");
        }
        catch (OperationCanceledException) { }
        catch (IOException) { session.Record("publish-error", "file"); }
    }

    [STAThread]
    static int Main(string[] args) => FixtureSession.Run("wpf", args, s => new Application().Run(new WpfFixture(s)));
}
