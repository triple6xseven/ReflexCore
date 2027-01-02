using System;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Threading;
using Forms = System.Windows.Forms;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    string chosenWall;
    void BuildAppearance()
    {
        var page=new StackPanel{Margin=new Thickness(22,18,22,26)};
        ConfigureScroll(appearance, page);
        var filters=new WrapPanel{Margin=new Thickness(0,0,0,12)};
        category.ItemsSource=new[]{"All themes","Studio","Retro","Dark","Light","With artwork"};
        category.SelectedIndex=0;category.MinWidth=140;System.Windows.Automation.AutomationProperties.SetName(category,"Theme category");
        filters.Children.Add(category);page.Children.Add(filters);
        var detail=new Flow{MinW=310,MaxCols=2,Gap=14,Anim=animate};
        page.Children.Insert(0,new Expander{Header="Background and motion",Content=detail,Margin=new Thickness(0,0,0,12)});
        page.Children.Add(gallery);category.SelectionChanged+=(_,_)=>FillGallery();
        var material=Section(detail,"Material and background");
        AddSwitch(material,"Show theme artwork",wallpaperSwitch,v=>{showWallpaper=v;RefreshBackground();});
        var wall=Choice(material,"Background",new[]{"Use theme default","Alienwave","Dark Fantasy","zxc 2003","Overdrive"});
        wall.SelectionChanged+=(_,_)=>{chosenWall=new[]{null,"alien-studio.png","gothic-studio.png","zxc-2003-studio.png","zxc-overdrive-rain.png"}[wall.SelectedIndex];RefreshBackground();};
        var tintLabel=Label("",12,"Sub");material.Children.Add(tintLabel);
        var slider=new Sld(0,100,tint);material.Children.Add(slider);
        System.Windows.Automation.AutomationProperties.SetName(slider,"Theme artwork tint");
        void PaintTint(){tintLabel.Text="Theme artwork tint · "+tint.ToString("0")+"%";}
        slider.Changed+=v=>{tint=v;PaintTint();RefreshBackground();};PaintTint();
        var behaviour=Section(detail,"Motion");
        var appearanceFeedback = WidgetHint("");
        BuildLivingSettings(behaviour, appearanceFeedback);
        void SaveAppearance(string key, bool value)
        {
            try
            {
                WidgetSettings.Save(new System.Collections.Generic.Dictionary<string,object> { [key]=value },
                    new[] { key }, "studio-appearance.json");
                appearanceFeedback.Text = "";
            }
            catch (System.IO.IOException) { appearanceFeedback.Text = "Couldn't save appearance settings."; }
            catch (UnauthorizedAccessException) { appearanceFeedback.Text = "Appearance settings folder is unavailable."; }
        }
        AddSwitch(behaviour,"Theme animations",motionSwitch,v=>{
            animate=v;detail.Anim=v && DecorativeActive;UpdateLivingClock();
            SaveAppearance("theme_animations",v);
        });
        AddSwitch(behaviour,"Themed title bar",captionSwitch,v=>{
            ApplyCaption(v);
            SaveAppearance("themed_title_bar",v);
        });
        behaviour.Children.Add(appearanceFeedback);
        var typography=new StackPanel();
        typographySection=typography;
        var fontSection=new Expander{Header="Typography Studio",Content=typography,Margin=new Thickness(0,0,0,12)};
        page.Children.Insert(1,fontSection);
        var capture = new DockPanel { LastChildFill = true, Margin = new Thickness(12,9,14,9) };
        var swatch = new Image { Width = 108, Height = 68, Margin = new Thickness(0,0,15,0), IsHitTestVisible = false };
        capture.Children.Add(swatch);
        var copy = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        var header = new DockPanel();
        var style = Heading("Window capture", 15);
        style.TextWrapping = TextWrapping.Wrap;
        style.VerticalAlignment = VerticalAlignment.Center;
        var help = Detail("", 12);
        var options = new WrapPanel { Margin = new Thickness(-6,4,0,3) };
        var timeout = new DispatcherTimer { Interval = TimeSpan.FromSeconds(4) };
        IDisposable demo = null;
        Button preview = null;
        void Describe()
        {
            bool enabled = glowSwitch.On;
            bool advanced = enabled && advancedGlow.On;
            advancedGlow.IsEnabled = pointerGlow.IsEnabled = enabled;
            style.Text = "Window capture  ·  " + (enabled ? "Sun" : "Classic");
            swatch.Source = OracleGlow.Preview(enabled, advanced, pointerGlow.On);
            help.Text = appearanceFeedback.Text.Length > 0 ? appearanceFeedback.Text :
                SystemParameters.HighContrast ? "High contrast keeps the Windows capture indicator." :
                demo != null ? (pointerGlow.On ? "Preview on Studio · Move the pointer here. Ends in 4 seconds." :
                    "Preview on Studio · Cursor glow is off. Ends in 4 seconds.") :
                advanced ? "Sun lights the window and display. Theme animations control drift. Windows may show its own capture indicator." :
                enabled ? "Sun lights the window. Windows may show its own capture indicator. Advanced glow also lights the display." :
                "Only the Windows capture indicator is shown. Turn on Sun for window and cursor lighting.";
            preview.IsEnabled = enabled && !SystemParameters.HighContrast;
            preview.Content = demo == null ? "Preview 4s" : "Stop preview";
        }
        void StopDemo()
        {
            timeout.Stop();
            if (demo == null) return;
            demo.Dispose();
            demo = null;
            Describe();
        }
        void StartDemo()
        {
            StopDemo();
            if (glowSwitch.On && appearance.IsVisible && WindowState != WindowState.Minimized && !SystemParameters.HighContrast)
            {
                demo = DemonstrateCaptureLight();
                timeout.Start();
            }
            Describe();
        }
        preview = LivingButton("Preview 4s", () => { if (demo == null) StartDemo(); else StopDemo(); });
        preview.MinWidth = 112;
        System.Windows.Automation.AutomationProperties.SetName(preview, "Preview capture style");
        DockPanel.SetDock(preview, Dock.Right);
        header.Children.Add(preview);
        header.Children.Add(style);
        copy.Children.Add(header);
        copy.Children.Add(options);
        copy.Children.Add(help);
        capture.Children.Add(copy);
        var tile = new Border { Child = capture, CornerRadius = new CornerRadius(8), BorderThickness = new Thickness(1),
            Margin = new Thickness(0,0,0,12) };
        tile.SetResourceReference(Border.BackgroundProperty,"SurfaceFill");
        tile.SetResourceReference(Border.BorderBrushProperty,"PanelOutline");
        page.Children.Insert(2, tile);
        void Option(Sw toggle, string text, string key, string tip)
        {
            AddSwitch(options, text, toggle, enabled =>
            {
                SaveAppearance(key, enabled);
                StartDemo();
            });
            toggle.ToolTip = tip;
            toggle.Margin = new Thickness(0, 0, 14, 0);
        }
        Option(glowSwitch, "Sun", "oracle_glow", "Show a violet-to-amber rim in Oracle, ReflexVision and Strategy Games.");
        System.Windows.Automation.AutomationProperties.SetName(glowSwitch, "Sun for window capture");
        Option(advancedGlow, "Advanced glow", "oracle_glow_advanced", "Light the observed display with drifting violet, pink and gold clouds.");
        Option(pointerGlow, "Cursor glow", "oracle_glow_pointer", "Soft light around the real pointer over the captured window.");
        timeout.Tick += (_, _) => StopDemo();
        appearance.IsVisibleChanged += (_, _) => { if (!appearance.IsVisible) StopDemo(); };
        StateChanged += (_, _) => { if (WindowState == WindowState.Minimized) StopDemo(); };
        Deactivated += (_, _) => StopDemo();
        Closed += (_, _) => StopDemo();
        Describe();
        fontSection.Expanded+=(_,_)=>{if(typography.Children.Count==0)TypographySettings(typography);};
        FillGallery();
    }
    static StackPanel Section(Panel parent,string text)
    {
        var content=new StackPanel{Margin=new Thickness(12)};
        var name=Label(text,16);name.FontWeight=FontWeights.SemiBold;name.Margin=new Thickness(0,0,0,8);content.Children.Add(name);
        var surface=new Border{Child=content,CornerRadius=new CornerRadius(7),BorderThickness=new Thickness(1)};
        surface.SetResourceReference(Border.BackgroundProperty,"SurfaceFill");surface.SetResourceReference(Border.BorderBrushProperty,"PanelOutline");
        parent.Children.Add(surface);return content;
    }
    static void AddSwitch(Panel parent,string text,Sw control,Action<bool> change)
    {
        control.Content=text;
        control.Padding=new Thickness(7,5,7,5);
        control.Margin=new Thickness(0,3,0,3);
        control.Changed+=change;
        System.Windows.Automation.AutomationProperties.SetName(control,text);
        parent.Children.Add(control);
    }
    static ComboBox Choice(Panel panel,string text,string[] options){
        var label=Label(text,12,"Sub");label.Margin=new Thickness(0,6,0,3);panel.Children.Add(label);
        var box=new ComboBox{ItemsSource=options,SelectedIndex=0,Padding=new Thickness(7,4,7,4)};
        System.Windows.Automation.AutomationProperties.SetName(box,text);panel.Children.Add(box);return box;
    }
    void FillGallery()
    {
        gallery.Children.Clear();
        foreach(var theme in Theme.All){
            bool studio=theme.Glass||theme.ControlKind>=3;
            bool retro=theme.Pixel||theme.ControlKind==1||theme.ControlKind==2||theme.Name=="zxc 2003";
            if(category.SelectedIndex==1&&!studio || category.SelectedIndex==2&&!retro ||
                category.SelectedIndex==3&&!theme.Dark || category.SelectedIndex==4&&theme.Dark ||
                category.SelectedIndex==5&&theme.Artwork==null)continue;
            var tile=ThemeTile(theme,true);tile.Click+=(_,_)=>ApplyTheme(theme,true);gallery.Children.Add(tile);
        }
        PaintTiles();
    }
    void PaintTiles(){
        foreach(Button b in gallery.Children)b.SetResourceReference(Control.BorderBrushProperty,
            (string)b.Tag==current.Name?"Accent":"TransparentBrush");
    }
    // Exercise the same view and dispatch paths as an operator, without writing preferences.
    public void VerifyView()
    {
        for(int i=1;i<6;i++){
            SelectPage(i);UpdateLayout();Forms.Application.DoEvents();
            if(i==3 && actions?.GameTool!=null){
                if(!localPlay.IsVisible || localPlay.Content==null || native.IsVisible)
                    throw new InvalidOperationException("Local play workspace did not become visible");
                continue;
            }
            if(pages.SelectedIndex!=i || !native.IsVisible || !pages.TabPages[i].Visible)
                throw new InvalidOperationException("An operator page did not become visible");
        }
        SelectPage(6);UpdateLayout();
        if(gallery.Children.Count!=Theme.All.Length||!appearance.IsVisible)throw new InvalidOperationException("Appearance gallery incomplete");
        category.SelectedIndex=3;
        if(gallery.Children.Count!=Theme.All.Count(theme=>theme.Dark))throw new InvalidOperationException("Theme category filter failed");
        category.SelectedIndex=0;
        SelectPage(7);UpdateLayout();
        if(!widgets.IsVisible || native.IsVisible || widgets.Content==null)throw new InvalidOperationException("Widget settings page unavailable");
        SelectPage(6);
        foreach(var theme in Theme.All){ApplyTheme(theme,false);UpdateLayout();}
        VerifyTypography();
        if(typographySection.Children.Count==0)TypographySettings(typographySection);
        // The hosted fixture builds the same navigation without opening the operator's library.
        if (navLabels.Count(label => label.Text == "ReflexReplay") != 1 ||
            navLabels.SkipWhile(label => label.Text != "Agent").Skip(1).FirstOrDefault()?.Text != "ReflexReplay" ||
            (replayLauncher.Visibility == Visibility.Visible) != (replay != null))
            throw new InvalidOperationException("ReflexReplay is missing from Workspace");
        SelectPage(6);UpdateLayout();
        if(typographySection.Children.Count!=1)throw new InvalidOperationException("Typography gallery did not initialize");
        var settings=typeSettings;
        try{
            typeSettings=new System.Collections.Generic.Dictionary<string,object>{{"size",18},{"font","Inter"}};
            ApplyTypography();
            SelectPage(7);UpdateLayout();
            var companion=navLabels.Single(label=>label.Text=="Companion & Widgets");
            if(Math.Abs(companion.FontSize-13d*18/14)>.05 ||
                !Equals(companion.FontFamily,TypefaceFor("Inter")) || companion.ActualWidth<=0)
                throw new InvalidOperationException("Navigation did not inherit the global typography");
        }finally{typeSettings=settings;ApplyTypography();}
        SelectPage(6);
        Width=900;UpdateLayout();if(railWidth.Width.Value!=66)throw new InvalidOperationException("Compact navigation failed");
        Width=1180;UpdateLayout();ApplyCaption(true);ApplyCaption(false);
        SelectPage(0);VisitHistory(-1);
        if(active!=6)throw new InvalidOperationException("Navigation history failed");
    }
}

