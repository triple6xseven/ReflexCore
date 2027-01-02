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
    public Func<bool> SupervisorReady { get; set; }
    public Func<StudioQueueRow[]> Snapshot { get; set; }
    public Func<string, StudioQueueRow> Inspect { get; set; }
    public Action<string> GameTool { get; set; }
    public Action<string> Workflow { get; set; }
    public Action<string> Preview { get; set; }
    public Func<string, string, string> QueueCommand { get; set; }
    public Func<bool> Background { get; set; }
    public Action<bool> SetBackground { get; set; }
    public Func<StudioSkillCatalog> Skills { get; set; }
    public Func<string,string,string,string> Handoff { get; set; }
    public Func<string,string,System.Threading.CancellationToken,IProgress<FolderInspectionStage>,string> InspectFolder { get; set; }
    public Func<string,string,System.Threading.CancellationToken,IProgress<string>,string> FileIndex { get; set; }
}

public sealed partial class StudioWindow
{
    const int OverviewPage = 8, QueuePage = 9, SkillsPage = 10;
    const string LivingPreferences = "studio-living.json";
    readonly LivingMotion living = new();
    readonly StudioActions actions;
    bool livingEffects;
    int motionPreset;
    double materialIntensity;
    double panelOpacity;
    double backdropAmount;

    void LoadLiving()
    {
        Resources.MergedDictionaries.Add(new ResourceDictionary
        {
            Source = new Uri("/ReflexCore.Studio;component/LivingDesign.xaml", UriKind.Relative)
        });
        var values = WidgetSettings.Read(Path.Combine(WidgetSettings.Folder, LivingPreferences));
        for(int i=0;i<meterNames.Length;i++)showMeter[i]=WidgetSettings.Bool(values,"show_"+meterNames[i],true);
        var legacyEffects = WidgetSettings.Bool(values, "effects", true) &&
            WidgetSettings.Bool(values, "ambient", true) && !WidgetSettings.Bool(values, "reduced_motion");
        livingEffects = WidgetSettings.Bool(values, "visual_effects", legacyEffects);
        smooth = WidgetSettings.Bool(values, "smooth_scrolling", true);
        motionPreset = Math.Max(0, Math.Min(2, (int)WidgetSettings.Number(values, "motion_preset", 0)));
        materialIntensity = Math.Max(.25, Math.Min(1, WidgetSettings.Number(values, "material_intensity", .6602)));
        panelOpacity = Math.Max(.68, Math.Min(1, WidgetSettings.Number(values,"panel_opacity",.8555)));
        backdropAmount = Math.Max(0, Math.Min(.85, WidgetSettings.Number(values,"backdrop_amount",.3029)));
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
        AddHandler(ToolTipService.ToolTipOpeningEvent,new ToolTipEventHandler((sender,e)=>{
            if(e.Source is FrameworkElement owner && owner.ToolTip is string captionText)
            {
                var tip=new ToolTip{Content=captionText,Style=(Style)FindResource("HistoryTip"),Padding=new Thickness(10,6,10,6)};
                tip.Resources.MergedDictionaries.Add(Resources);
                owner.ToolTip=tip;
            }
        }),true);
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

    bool DecorativeMotion => livingEffects && motionPreset != 2 &&
        SystemParameters.ClientAreaAnimation && !SystemParameters.HighContrast;
    bool DecorativeActive => DecorativeMotion && IsVisible && IsActive && WindowState != WindowState.Minimized;

    void UpdateLivingClock()
    {
        living.Set(DecorativeActive, motionPreset == 0, !DecorativeActive, !DecorativeMotion);
        Fx.MotionEnabled = DecorativeActive;
        Resources["StudioMotionEnabled"]=DecorativeActive;
        if (!DecorativeActive) MoveNavMarker(false);
        Fx.Fun = animate && DecorativeActive;
        ApplyBackdrop();
        RefreshBackground();
    }

    // The standalone queue uses the same controls without constructing Studio or starting motion.
    static void SetControlSurfaces(ResourceDictionary target, Theme theme, Color bg, Color card, Color accent, Color cyan)
    {
        // Concentrate reflected light at grazing angles. Keep the centre clear for text.
        Color ice = Blend(cyan, Colors.White, .57);
        target["LivingControl"] = GlassProfile(
            Blend(card, cyan, .15), Blend(card, cyan, .045), Blend(bg, card, .68), Blend(card, cyan, .12));
        target["GlassRim"] = GlassProfile(Blend(accent, Colors.White, .64), accent,
            Blend(card, cyan, .42), Blend(accent, cyan, .34));
        target["GlassSheen"] = EdgeLight(ice, new Point(.18, 0), .64, .5, theme.Dark ? 68 : 32);
        target["GlassInnerDepth"] = GlassProfile(Alpha(bg, 0), Alpha(bg, 0),
            Alpha(bg, theme.Dark ? 26 : 15), Alpha(bg, 0));
        target["GlassInnerEdge"] = GlassProfile(Alpha(ice, 135), Alpha(cyan, 18),
            Alpha(cyan, 4), Alpha(accent, 64));
        target["GlassButtonGlow"] = EdgeLight(accent, new Point(.49, .85), .53, .55, theme.Dark ? 164 : 58);
        target["GlassFoot"] = EdgeLight(accent, new Point(.67, 1.04), .51, .47, theme.Dark ? 108 : 42);
        var haloEffect = new System.Windows.Media.Effects.DropShadowEffect {
            Color = accent, BlurRadius = 13, ShadowDepth = 0, Opacity = theme.Dark ? .62 : .28
        };
        haloEffect.Freeze();
        target["FeaturedGlow"] = haloEffect;
        target["GlassHighlight"]=RoomGlow(Blend(accent,cyan,.37),new Point(.51,.58),theme.Dark?106:64);
        target["GlassBloom"]=RoomGlow(Blend(accent,cyan,.43),new Point(.52,1),theme.Dark?113:52);
        target["GlassFeatured"] = GlassProfile(Blend(card, accent, .34), Blend(card, accent, .14),
            Blend(bg, accent, .09), Blend(card, accent, .37));
        target["LivingWell"] = Fill(Blend(bg, card, .35));
        var rim=Blend(Col(theme.Track),cyan,theme.Dark?.31:.19);
        target["LivingLine"] = GlassProfile(Blend(rim,cyan,.22), rim, Blend(card,rim,.38), Blend(rim,accent,.32));
        // Paint the complete title region in one pass, including DWM's caption reservation.
        target["HeaderSurface"] = Gradient(Blend(bg,accent,.025),Blend(bg,cyan,.075));
        target["CaptionOutline"] = Gradient(Alpha(Blend(rim,cyan,.23),174),Alpha(Blend(rim,accent,.42),190));
        target["CaptionGlass"] = GlassProfile(Alpha(Blend(card,cyan,.18),96), Alpha(card,36), Alpha(card,30), Alpha(Blend(card,accent,.28),114));
        var selectedWash=new LinearGradientBrush(Blend(bg,accent,.14),Blend(card,accent,.47),new Point(.5,0),new Point(.5,1));
        selectedWash.GradientStops.Add(new GradientStop(Blend(card,cyan,.12),.45));
        selectedWash.Freeze();
        target["LivingNavActive"]=selectedWash;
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
            Resources["GlassFoot"] = Resources["GlassSheen"] = Resources["GlassHighlight"] = Resources["GlassBloom"] = Brushes.Transparent;
            Resources["GlassInnerDepth"] = Resources["GlassInnerEdge"] = Resources["GlassButtonGlow"] = Brushes.Transparent;
            Resources["FeaturedGlow"] = null;
            Resources["GlassFeatured"] = SystemColors.WindowBrush;
            Resources["HeaderSurface"] = Resources["CaptionGlass"] = Resources["SwitchOff"] = SystemColors.WindowBrush;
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
        if (theme.Name == "Emerald Current") {
            accent = Col("#42FFAD");
            cyan = Col("#56DFFA");
        }
        var purple = Col(theme.Dark ? "#A88CFF" : "#594AA2");
        SetControlSurfaces(Resources, theme, bg, card, accent, cyan);
        Resources["SwitchOff"] = Gradient(Blend(Col(theme.Track),card,.40),bg);
        Resources["SwitchThumb"] = Fill(Blend(Col(theme.Text),cyan,.16));
        Resources["LivingRoomEmerald"] = RoomGlow(Blend(accent,cyan,.18),new Point(.5,.5),theme.Dark?92:32,.49,.49);
        Resources["LivingRoomCyan"] = RoomGlow(cyan,new Point(.5,.5),theme.Dark?89:31,.49,.49);
        Resources["LivingRoomViolet"] = RoomGlow(purple,new Point(.5,.5),theme.Dark?27:20,.49,.49);
        int panelAlpha = (int)((theme.Dark ? 231 : 248) * panelOpacity);
        Resources["LivingPanel"] = GlassProfile(Alpha(Blend(card, cyan, .065 * materialIntensity), panelAlpha),
            Alpha(Blend(bg, card, .73), panelAlpha), Alpha(Blend(bg, card, .46), panelAlpha),
            Alpha(Blend(card, cyan, .035 * materialIntensity), panelAlpha));
        Resources["LivingRail"] = Gradient(Alpha(Blend(bg,card,.68),238),Alpha(Blend(card,cyan,.09*materialIntensity),218));
        ApplyBackdrop();
        var action = new LinearGradientBrush(Blend(accent,Colors.White,.65),Blend(accent,Col(theme.OnAccent),.17),new Point(.50,0),new Point(.50,1));
        action.GradientStops.Add(new GradientStop(Blend(accent,Colors.White,.27),.21));
        action.GradientStops.Add(new GradientStop(accent,.72));
        action.Freeze();
        Resources["LivingAction"] = action;
        Resources["LivingHalo"] = Halo(accent);
        Resources["EmeraldGlint"]=Glint(accent);
        Resources["CyanGlint"]=Glint(cyan);
        Resources["LivingAmbient"] = Halo(Blend(accent,cyan,.34));
        Resources["LivingAmbientSecondary"] = Halo(Blend(cyan,purple,.48));
        Resources["LivingStateText"] = Fill(accent);
        living.Palette(accent, cyan, purple);
        if(theme.ControlKind==1 || theme.ControlKind==2)
        {
            bool xp=theme.ControlKind==1;
            Resources["LivingControl"]=GlassProfile(Col(xp?"#FFFFFF":"#F8FCFF"),Col(xp?"#F9F7F1":"#E8F3FC"),
                Col(xp?"#ECE9D8":"#CFDFEC"),Col(xp?"#DED9C5":"#EFF9FF"));
            Resources["LivingLine"]=Fill(Col(xp?"#45689A":"#7794AA"));
            Resources["HeaderSurface"]=GlassProfile(Col(xp?"#388EFF":"#E6F6FF"),Col(xp?"#1166EB":"#AED9F3"),
                Col(xp?"#0853D3":"#96C5E4"),Col(xp?"#1946AA":"#D1EFFF"));
            Resources["CaptionGlass"]=Resources["LivingControl"];
            Resources["GlassSheen"]=Resources["GlassFoot"]=Resources["GlassButtonGlow"]=Brushes.Transparent;
            Resources["FeaturedGlow"]=null;
        }
        lastTone = null;
    }

    static Color Alpha(Color color,int alpha)=>Color.FromArgb((byte)alpha,color.R,color.G,color.B);

    static LinearGradientBrush GlassProfile(Color lip, Color shoulder, Color bodyColor, Color foot)
    {
        var brush = new LinearGradientBrush { StartPoint = new Point(.5, 0), EndPoint = new Point(.5, 1) };
        brush.GradientStops.Add(new GradientStop(lip, 0));
        brush.GradientStops.Add(new GradientStop(shoulder, .13));
        brush.GradientStops.Add(new GradientStop(bodyColor, .63));
        brush.GradientStops.Add(new GradientStop(foot, 1));
        brush.Freeze();
        return brush;
    }

    static RadialGradientBrush EdgeLight(Color hue, Point origin, double width, double height, int strength)
    {
        var brush = new RadialGradientBrush(Alpha(hue, strength), Alpha(hue, 0)) {
            Center = origin, GradientOrigin = origin, RadiusX = width, RadiusY = height
        };
        brush.Freeze();
        return brush;
    }

    static RadialGradientBrush RoomGlow(Color hue,Point origin,int strength,double radiusX=.67,double radiusY=.64)
    {
        var brush=new RadialGradientBrush {
            Center=origin,GradientOrigin=origin,RadiusX=radiusX,RadiusY=radiusY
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

    static RadialGradientBrush Glint(Color hue)
    {
        var brush=new RadialGradientBrush();
        brush.GradientStops.Add(new GradientStop(Blend(hue,Colors.White,.86),0));
        brush.GradientStops.Add(new GradientStop(Alpha(hue,208),.078));
        brush.GradientStops.Add(new GradientStop(Alpha(hue,53),.30));
        brush.GradientStops.Add(new GradientStop(Alpha(hue,0),1));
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
        var interior = new Grid();
        var finish=new Grid {CacheMode=new BitmapCache(.5),IsHitTestVisible=false};
        interior.Children.Add(finish);
        finish.Children.Add(GlassMaterial.Layer("GlassInnerDepth"));
        finish.Children.Add(GlassMaterial.Layer("GlassSheen",.27));
        finish.Children.Add(GlassMaterial.Layer("GlassFoot", .18));
        interior.Children.Add(child);
        GlassMaterial.Clip(interior,14);
        var border = new Border { Child = interior, BorderThickness = new Thickness(1) };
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

    // Transient inspectors and Replay windows must be collectible when closed.
    readonly System.Runtime.CompilerServices.ConditionalWeakTable<ScrollViewer, SmoothWheel> wheelViewers = new();

    void ConfigureScroll(ScrollViewer target, UIElement content, Window owner = null)
    {
        target.Resources[typeof(System.Windows.Controls.Primitives.ScrollBar)] = Resources["LivingScroll"];
        target.VerticalScrollBarVisibility = ScrollBarVisibility.Auto;
        target.HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled;
        target.Content = content;
        wheelViewers.GetValue(target, view => new SmoothWheel(view, () =>
            smooth && (owner == null ? DecorativeActive : DecorativeMotion && owner.IsActive && owner.IsVisible)));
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
        AddSwitch(panel, "Visual Effects", new Sw(livingEffects), value => { livingEffects = value; Save("visual_effects", value); });
        AddSwitch(panel, "Smooth scrolling", new Sw(smooth), value => { smooth = value; Save("smooth_scrolling", value); });
        var intensity = new Slider { Minimum = .25, Maximum = 1, Value = materialIntensity };
        System.Windows.Automation.AutomationProperties.SetName(intensity, "Material intensity");
        Space(panel, Detail("Material intensity", 12), 8);
        panel.Children.Add(intensity);
        intensity.ValueChanged += (_, _) => { materialIntensity = intensity.Value; ApplyLivingPalette(current); };
        intensity.LostMouseCapture += (_, _) => Save("material_intensity", materialIntensity);
        intensity.LostKeyboardFocus += (_, _) => Save("material_intensity", materialIntensity);
        var opacity=new Slider{Minimum=.68,Maximum=1,Value=panelOpacity,SmallChange=.025};
        System.Windows.Automation.AutomationProperties.SetName(opacity,"Panel material opacity");
        Space(panel,Detail("Panel material opacity",12),10);
        panel.Children.Add(opacity);
        opacity.ValueChanged+=(_,_)=>{panelOpacity=opacity.Value;ApplyLivingPalette(current);};
        opacity.LostMouseCapture+=(_,_)=>Save("panel_opacity",panelOpacity);
        opacity.LostKeyboardFocus+=(_,_)=>Save("panel_opacity",panelOpacity);
        var meters=new StackPanel();
        panel.Children.Add(new Expander{Header="Status bar",Content=meters});
        for(int index=0;index<meterNames.Length;index++)
        {
            int i=index;
            AddSwitch(meters,meterNames[i],new Sw(showMeter[i]),value=>{
                showMeter[i]=value;
                meterViews[i].Visibility=value?Visibility.Visible:Visibility.Collapsed;
                Save("show_"+meterNames[i],value);
                nextSample=DateTime.MinValue;
                RefreshResourceBar();
            });
        }
        var backdrop=new Slider{Minimum=0,Maximum=.85,Value=backdropAmount,SmallChange=.025};
        System.Windows.Automation.AutomationProperties.SetName(backdrop,"Desktop backdrop transparency");
        Space(panel,Detail("Desktop backdrop transparency",12),12);
        panel.Children.Add(backdrop);
        Space(panel,Detail("Available in native workspaces on supported Windows 11 systems. Set to zero for opaque glass.",12),5);
        backdrop.ValueChanged+=(_,_)=>{backdropAmount=backdrop.Value;ApplyBackdrop();};
        backdrop.LostMouseCapture+=(_,_)=>Save("backdrop_amount",backdropAmount);
        backdrop.LostKeyboardFocus+=(_,_)=>Save("backdrop_amount",backdropAmount);
    }
}
