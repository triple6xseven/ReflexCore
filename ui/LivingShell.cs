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
        Resources["StudioMotionEnabled"]=DecorativeActive;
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
            Resources["LivingLine"] = Resources["CaptionOutline"] = Resources["GlassRim"] = SystemColors.WindowTextBrush;
            Resources["GlassSheen"] = Resources["GlassHighlight"] = Resources["GlassBloom"] = Brushes.Transparent;
            Resources["GlassFeatured"] = SystemColors.WindowBrush;
            Resources["CaptionGlass"] = Resources["SwitchOff"] = SystemColors.WindowBrush;
            Resources["SwitchThumb"] = SystemColors.WindowTextBrush;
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
        Resources["LivingControl"] = Gradient(Blend(card,Col(theme.Track),.54),Blend(bg,card,.89));
        Resources["GlassRim"]=Gradient(Blend(accent,Col("#FFFFFF"),.47),Blend(cyan,accent,.47));
        Resources["GlassSheen"]=Gradient(Alpha(Blend(cyan,Col("#FFFFFF"),.50),theme.Dark?36:23),Alpha(accent,0));
        Resources["GlassHighlight"]=RoomGlow(Blend(accent,cyan,.37),new Point(.51,.58),theme.Dark?106:64);
        Resources["GlassBloom"]=RoomGlow(Blend(accent,cyan,.43),new Point(.52,1),theme.Dark?113:52);
        var featured=new LinearGradientBrush(Blend(card,accent,.31),Blend(bg,accent,.24),new Point(0,0),new Point(.68,1));
        featured.GradientStops.Add(new GradientStop(Blend(card,accent,.15),.52));
        featured.Freeze();
        Resources["GlassFeatured"]=featured;
        Resources["LivingWell"] = Fill(Blend(bg, card, .35));
        var rim=Blend(Col(theme.Track),cyan,theme.Dark?.31:.19);
        Resources["LivingLine"] = Gradient(rim,Blend(Col(theme.Track),card,.32));
        Resources["CaptionOutline"] = Gradient(Blend(rim,cyan,.24),Blend(rim,accent,.66));
        Resources["CaptionGlass"] = Gradient(Alpha(bg,248),Alpha(Blend(card,accent,.18),233));
        Resources["SwitchOff"] = Gradient(Blend(Col(theme.Track),card,.40),bg);
        Resources["SwitchThumb"] = Fill(Blend(Col(theme.Text),cyan,.16));
        Resources["LivingRoomEmerald"] = RoomGlow(Blend(accent,cyan,.18),new Point(.24,.28),theme.Dark?82:34);
        Resources["LivingRoomCyan"] = RoomGlow(cyan,new Point(.79,.72),theme.Dark?72:31);
        Resources["LivingRoomViolet"] = RoomGlow(purple,new Point(.85,.13),theme.Dark?46:24);
        Resources["LivingPanel"] = Gradient(Alpha(Blend(card,cyan,.12*materialIntensity),theme.Dark?223:245),
            Alpha(Blend(bg,card,.47),theme.Dark?190:239));
        Resources["LivingRail"] = Gradient(Alpha(Blend(bg,card,.68),238),Alpha(Blend(card,cyan,.09*materialIntensity),218));
        var selectedWash=new LinearGradientBrush(Blend(bg,accent,.11),Blend(card,accent,.33),new Point(.5,0),new Point(.5,1));
        selectedWash.GradientStops.Add(new GradientStop(Blend(card,cyan,.12),.45));
        selectedWash.Freeze();
        Resources["LivingNavActive"]=selectedWash;
        background.Background=Gradient(Blend(bg,cyan,.032),Blend(bg,purple,.037));
        Resources["LivingAction"] = Gradient(Blend(accent,Col("#FFFFFF"),.22), Blend(accent, cyan, .55));
        Resources["LivingHalo"] = Halo(accent);
        Resources["LivingAmbient"] = Halo(Blend(accent,cyan,.34));
        Resources["LivingAmbientSecondary"] = Halo(Blend(cyan,purple,.48));
        Resources["LivingStateText"] = Fill(accent);
        living.Palette(accent, cyan, purple);
        lastTone = null;
    }

    static Color Alpha(Color color,int alpha)=>Color.FromArgb((byte)alpha,color.R,color.G,color.B);

    static RadialGradientBrush RoomGlow(Color hue,Point origin,int strength)
    {
        var brush=new RadialGradientBrush {
            Center=origin,GradientOrigin=origin,RadiusX=.67,RadiusY=.64
        };
        brush.GradientStops.Add(new GradientStop(Alpha(hue,strength),0));
        brush.GradientStops.Add(new GradientStop(Alpha(hue,strength/3),.53));
        brush.GradientStops.Add(new GradientStop(Alpha(hue,0),1));
        brush.Freeze();
        return brush;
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
        var reflected=new Border { Height=76,VerticalAlignment=VerticalAlignment.Bottom,Opacity=strength,
            IsHitTestVisible=false };
        reflected.SetResourceReference(Border.BackgroundProperty,"GlassBloom");
        layers.Children.Add(reflected);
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
