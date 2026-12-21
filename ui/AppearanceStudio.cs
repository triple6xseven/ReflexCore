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
        appearance.Content=page;new SmoothWheel(appearance,()=>smooth && DecorativeActive,()=>210);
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
        var capture = new DockPanel { LastChildFill = true, Margin = new Thickness(10,7,14,7) };
        var swatch = new Image { Width = 86, Height = 50, Margin = new Thickness(0,0,9,0), IsHitTestVisible = false };
        capture.Children.Add(swatch);
        glowSwitch.Content = "Sunset glow";
        glowSwitch.Padding = new Thickness(7,5,7,5);
        glowSwitch.VerticalAlignment = VerticalAlignment.Center;
        System.Windows.Automation.AutomationProperties.SetName(glowSwitch,"Sunset glow for window capture");
        DockPanel.SetDock(glowSwitch, Dock.Right);
        capture.Children.Add(glowSwitch);
        var copy = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0,0,8,0) };
        var style = Label("",14);
        style.FontWeight = FontWeights.SemiBold;
        copy.Children.Add(style);
        const string captureHelp = "Oracle, Strategy Games and ReflexVision · The Windows capture indicator stays on.";
        var help = Label(captureHelp,12,"Sub");
        help.TextWrapping = TextWrapping.Wrap;
        copy.Children.Add(help);
        capture.Children.Add(copy);
        var tile = new Border { Child = capture, CornerRadius = new CornerRadius(8), BorderThickness = new Thickness(1),
            Margin = new Thickness(0,0,0,12) };
        tile.SetResourceReference(Border.BackgroundProperty,"SurfaceFill");
        tile.SetResourceReference(Border.BorderBrushProperty,"PanelOutline");
        page.Children.Insert(2, tile);
        void Preview(bool enabled)
        {
            style.Text = enabled ? "Window capture  ·  Vaporwave" : "Window capture  ·  Classic";
            swatch.Source = OracleGlow.Preview(enabled);
            glowSwitch.ToolTip = enabled
                ? "Sunset frame and pointer glow over the captured window. Turn off for Classic."
                : "Show the sunset frame and pointer glow during capture.";
        }
        Preview(glowSwitch.On);
        glowSwitch.Changed += enabled =>
        {
            Preview(enabled);
            SaveAppearance("oracle_glow",enabled);
            help.Text = appearanceFeedback.Text.Length == 0 ?
                captureHelp : appearanceFeedback.Text;
        };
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

