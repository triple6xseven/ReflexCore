using System;
using System.Collections.Generic;
using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;

namespace ReflexCore.Studio;

public sealed class StudioQueueRow
{
    public string Id { get; set; }
    public string Task { get; set; }
    public string Status { get; set; }
    public string State { get; set; }
    public string Verification { get; set; }
    public string Evidence { get; set; }
    public string Progress { get; set; }
    public string Updated { get; set; }
    public bool Approve { get; set; }
    public bool Cancel { get; set; }
    public bool Report { get; set; }
    public bool Continue { get; set; }
}

public sealed class StudioActions
{
    public Func<StudioQueueRow[]> Snapshot { get; set; }
    public Func<string, StudioQueueRow> Inspect { get; set; }
    public Action<string> Workflow { get; set; }
    public Action<string> Preview { get; set; }
    public Func<string, string, string> QueueCommand { get; set; }
    public Func<bool> Background { get; set; }
    public Action<bool> SetBackground { get; set; }
    public Func<StudioSkillCatalog> Skills { get; set; }
    public Func<string,string,string,string> Handoff { get; set; }
}

public sealed partial class StudioWindow
{
    const int OverviewPage = 8, QueuePage = 9, SkillsPage = 10;
    const string LivingPreferences = "studio-living.json";
    readonly LivingMotion living = new();
    readonly StudioActions actions;
    bool livingEffects, ambientEnabled, reduceMotion;
    int motionPreset;
    double materialIntensity;

    void LoadLiving()
    {
        Resources.MergedDictionaries.Add(new ResourceDictionary
        {
            Source = new Uri("/ReflexCore.Studio;component/LivingDesign.xaml", UriKind.Relative)
        });
        var values = WidgetSettings.Read(Path.Combine(WidgetSettings.Folder, LivingPreferences));
        livingEffects = WidgetSettings.Bool(values, "effects", true);
        ambientEnabled = WidgetSettings.Bool(values, "ambient", true);
        reduceMotion = WidgetSettings.Bool(values, "reduced_motion");
        smooth = WidgetSettings.Bool(values, "smooth_scrolling", true);
        motionPreset = Math.Max(0, Math.Min(2, (int)WidgetSettings.Number(values, "motion_preset", 1)));
        materialIntensity = Math.Max(.25, Math.Min(1, WidgetSettings.Number(values, "material_intensity", .72)));
        IsVisibleChanged += (_, _) => UpdateLivingClock();
        Activated += (_, _) => UpdateLivingClock();
        Deactivated += (_, _) => UpdateLivingClock();
        StateChanged += (_, _) => UpdateLivingClock();
        SystemParameters.StaticPropertyChanged += LivingAccessibilityChanged;
        Closed += (_, _) =>
        {
            SystemParameters.StaticPropertyChanged -= LivingAccessibilityChanged;
            living.Set(false, false, true, false);
        };
        PreviewKeyDown += (_, e) =>
        {
            if (e.Key != Key.K || Keyboard.Modifiers != ModifierKeys.Control) return;
            e.Handled = true;
            ShowCommandPalette();
        };
    }

    void LivingAccessibilityChanged(object sender, System.ComponentModel.PropertyChangedEventArgs e)
    {
        if (e.PropertyName != nameof(SystemParameters.HighContrast) &&
            e.PropertyName != nameof(SystemParameters.ClientAreaAnimation)) return;
        Dispatcher.BeginInvoke(new Action(() => { ApplyTheme(current, false); UpdateLivingClock(); }));
    }

    bool DecorativeMotion => livingEffects && !reduceMotion && motionPreset != 2 &&
        SystemParameters.ClientAreaAnimation && !SystemParameters.HighContrast;
    bool DecorativeActive => DecorativeMotion && IsVisible && IsActive && WindowState != WindowState.Minimized;

    void UpdateLivingClock()
    {
        living.Set(DecorativeActive && ambientEnabled, motionPreset == 0, !DecorativeActive,
            !livingEffects || !ambientEnabled || motionPreset==2 || reduceMotion ||
            !SystemParameters.ClientAreaAnimation || SystemParameters.HighContrast);
        Fx.MotionEnabled = DecorativeActive;
        if (!DecorativeActive) MoveNavMarker(false);
        Fx.Fun = animate && DecorativeActive;
        RefreshBackground();
    }

    void ApplyLivingPalette(Theme theme)
    {
        if (SystemParameters.HighContrast)
        {
            Resources["Text"] = Resources["Sub"] = SystemColors.WindowTextBrush;
            Resources["Accent"] = Resources["Accent2"] = SystemColors.HighlightBrush;
            Resources["OnAccent"] = SystemColors.HighlightTextBrush;
            Resources["LivingControl"] = Resources["LivingWell"] = Resources["LivingPanel"] = SystemColors.WindowBrush;
            Resources["LivingLine"] = SystemColors.WindowTextBrush;
            Resources["LivingRail"] = Resources["LivingNavActive"] = SystemColors.WindowBrush;
            Resources["LivingAction"] = SystemColors.HighlightBrush;
            Resources["LivingHalo"] = Brushes.Transparent;
            Resources["LivingStateText"] = SystemColors.WindowTextBrush;
            Resources["Track"] = SystemColors.WindowBrush;
            Background = background.Background = SystemColors.WindowBrush;
            return;
        }
        var bg = Col(theme.Bg);
        var card = Col(theme.Card);
        var accent = Col(theme.Accent);
        var cyan = Col(theme.Accent2);
        var purple = Col(theme.Dark ? "#A88CFF" : "#594AA2");
        Resources["LivingControl"] = Fill(Blend(card, Col(theme.Track), .55));
        Resources["LivingWell"] = Fill(Blend(bg, card, .35));
        Resources["LivingLine"] = Fill(Blend(Col(theme.Track), cyan, .15));
        Resources["LivingPanel"] = Gradient(Blend(card, cyan, .14 * materialIntensity), Blend(bg, card, .64));
        Resources["LivingRail"] = Gradient(Blend(bg, card, .68),Blend(card,cyan,.09*materialIntensity));
        Resources["LivingNavActive"] = Gradient(Blend(card,accent,.24),Blend(card,cyan,.12));
        background.Background=Gradient(Blend(bg,cyan,.032),Blend(bg,purple,.037));
        Resources["LivingAction"] = Gradient(accent, Blend(accent, cyan, .55));
        Resources["LivingHalo"] = Halo(accent);
        Resources["LivingAmbient"] = Halo(Blend(accent,cyan,.34));
        Resources["LivingAmbientSecondary"] = Halo(Blend(cyan,purple,.48));
        Resources["LivingStateText"] = Fill(accent);
        living.Palette(accent, cyan, purple);
        lastTone = null;
    }

    static SolidColorBrush Fill(Color color)
    {
        var brush = new SolidColorBrush(color);
        brush.Freeze();
        return brush;
    }

    static LinearGradientBrush Gradient(Color top, Color bottom)
    {
        var brush = new LinearGradientBrush(top, bottom, new Point(0,0), new Point(.8,1));
        brush.Freeze();
        return brush;
    }

    static RadialGradientBrush Halo(Color color)
    {
        var brush = new RadialGradientBrush(Color.FromArgb(116,color.R,color.G,color.B), Color.FromArgb(0,color.R,color.G,color.B));
        brush.Freeze();
        return brush;
    }

    static Color Blend(Color a, Color b, double amount) => Color.FromRgb((byte)(a.R*(1-amount)+b.R*amount),
        (byte)(a.G*(1-amount)+b.G*amount), (byte)(a.B*(1-amount)+b.B*amount));

    Button LivingButton(string title, Action callback, bool primary = false)
    {
        var button = Command(title, callback);
        button.SetResourceReference(FrameworkElement.StyleProperty, primary ? "LivingPrimary" : "LivingButton");
        return button;
    }

    static TextBlock Heading(string title, double size)
    {
        var result = Label(title, size);
        result.FontWeight = FontWeights.SemiBold;
        result.SetResourceReference(TextBlock.FontFamilyProperty,"TypeHeading");
        return result;
    }

    static TextBlock Detail(string text, double size = 13)
    {
        var label = Label(text, size, "Sub");
        label.TextWrapping = TextWrapping.Wrap;
        return label;
    }

    Border AtmosphereCard(UIElement content,double strength)
    {
        var layers=new Grid();
        layers.Children.Add(living.LightField(strength));
        layers.Children.Add(content);
        return LivingCard(layers);
    }

    Border LivingCard(UIElement child)
    {
        var border = new Border { Child = child, BorderThickness = new Thickness(1), ClipToBounds = true };
        border.SetResourceReference(Border.BackgroundProperty, "LivingPanel");
        border.SetResourceReference(Border.BorderBrushProperty, "LivingLine");
        border.SetResourceReference(Border.CornerRadiusProperty, "LivingRadius");
        return border;
    }

    static void Space(StackPanel parent, UIElement child, double top)
    {
        if (child is FrameworkElement element) element.Margin = new Thickness(0, top, 0, 0);
        parent.Children.Add(child);
    }

    void ConfigureScroll(ScrollViewer target, UIElement content)
    {
        target.Resources[typeof(System.Windows.Controls.Primitives.ScrollBar)] = Resources["LivingScroll"];
        target.VerticalScrollBarVisibility = ScrollBarVisibility.Auto;
        target.HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled;
        target.Content = content;
        new SmoothWheel(target, () => smooth && DecorativeActive, () => 142);
    }

    void RunWorkflow(string command) => Dispatch(() => actions?.Workflow?.Invoke(command));

    void Dispatch(Action action)
    {
        try { action(); }
        catch (IOException) { MessageBox.Show(this, "The local task or its destination is unavailable.", "ReflexCore"); }
        catch (UnauthorizedAccessException) { MessageBox.Show(this, "ReflexCore could not access the selected task or destination.", "ReflexCore"); }
        RefreshLiving();
    }

    void BuildLivingSettings(StackPanel panel, TextBlock feedback)
    {
        var presets = Choice(panel, "Visual preset", new[] { "Ultra", "Balanced", "Performance" });
        presets.SelectedIndex = motionPreset;
        void Save(string key, object value)
        {
            try { WidgetSettings.Save(new Dictionary<string,object> { [key] = value }, new[] { key }, LivingPreferences); feedback.Text = ""; }
            catch (IOException) { feedback.Text = "Could not save Studio appearance."; }
            catch (UnauthorizedAccessException) { feedback.Text = "Studio appearance folder is unavailable."; }
            UpdateLivingClock();
        }
        presets.SelectionChanged += (_, _) => { motionPreset = presets.SelectedIndex; Save("motion_preset", motionPreset); };
        AddSwitch(panel, "Visual Effects", new Sw(livingEffects), value => { livingEffects = value; Save("effects", value); });
        AddSwitch(panel, "Ambient animations", new Sw(ambientEnabled), value => { ambientEnabled = value; Save("ambient", value); });
        AddSwitch(panel, "Reduced motion", new Sw(reduceMotion), value => { reduceMotion = value; Save("reduced_motion", value); });
        AddSwitch(panel, "Smooth scrolling", new Sw(smooth), value => { smooth = value; Save("smooth_scrolling", value); });
        var intensity = new Slider { Minimum = .25, Maximum = 1, Value = materialIntensity };
        System.Windows.Automation.AutomationProperties.SetName(intensity, "Material intensity");
        Space(panel, Detail("Material intensity", 12), 8);
        panel.Children.Add(intensity);
        intensity.ValueChanged += (_, _) => { materialIntensity = intensity.Value; ApplyLivingPalette(current); };
        intensity.LostMouseCapture += (_, _) => Save("material_intensity", materialIntensity);
        intensity.LostKeyboardFocus += (_, _) => Save("material_intensity", materialIntensity);
    }
}
