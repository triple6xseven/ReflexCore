using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Forms.Integration;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Media.Animation;
using System.Windows.Threading;
using Forms = System.Windows.Forms;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow : Window
{
    readonly Forms.TabControl pages;
    readonly Action stop;
    readonly Action<string> save;
    readonly Func<string> readStage;
    readonly ColumnDefinition railWidth = new();
    readonly StackPanel rail = new(), nav = new();
    readonly TranslateTransform navMarkerOffset = new();
    readonly Border navMarker = new() { Width=3, Height=21, CornerRadius=new CornerRadius(2),
        VerticalAlignment=VerticalAlignment.Top, HorizontalAlignment=HorizontalAlignment.Left, IsHitTestVisible=false };
    Grid navSurface;
    readonly Grid layout = new(), body = new();
    readonly TextBlock title = new(), brand = new(), stage = new();
    readonly List<TextBlock> navGroups = new();
    readonly Border sidebar = new(), pageHead = new();
    readonly StackPanel pageActions=new(){Orientation=Orientation.Horizontal};
    readonly WindowsFormsHost native = new();
    readonly ScrollViewer localPlay=new();
    readonly ScrollViewer appearance = new() { VerticalScrollBarVisibility = ScrollBarVisibility.Auto };
    readonly Grid background = new();
    readonly Border wallpaper = new() { IsHitTestVisible = false };
    readonly HackerRain rain = new();
    readonly Dictionary<string,ImageBrush> artwork = new();
    readonly List<Button> navButtons = new();
    readonly List<TextBlock> navLabels = new();
    readonly List<int> history = new();
    readonly DispatcherTimer pulse = new() { Interval = TimeSpan.FromSeconds(1) };
    readonly string[] names = { "Agent", "Models", "Diagnostics", "CS 1.6 & Control", "Citadel Lab", "OpenAI API", "Appearance", "Companion & Widgets", "Overview", "Queue & History", "Skill Flow", "Logs", "File Intelligence", "Project Oracle", StrategyGamesTitle };
    readonly string[] glyphs = { "\uE768", "\uE950", "\uE9D9", "\uE7FC", "\uE7FC", "\uE774", "\uE790", "\uE790", "\uE80F", "\uE8FD", "\uE943", "\uE9D5", "\uE8B7", "\uE890", "\uE7FC" };
    readonly string projectRoot;
    Theme current;
    int active = -1, historyIndex = -1;
    bool hostedAgentTest;
    bool smooth = true, animate, showWallpaper = true;
    double tint = 88;

    readonly WrapPanel gallery = new();
    readonly ComboBox category = new();
    readonly Sw motionSwitch = new(false);
    readonly Sw captionSwitch = new(false);
    readonly Sw glowSwitch = new(true), advancedGlow = new(true), pointerGlow = new(true);
    readonly Sw wallpaperSwitch = new(true);

    public StudioWindow(Forms.TabControl pages, string initialTheme, Action<string> save, Action stop, Func<string> readStage)
        : this(pages, initialTheme, save, stop, readStage, null) { }

    public StudioWindow(Forms.TabControl pages, string initialTheme, Action<string> save, Action stop, Func<string> readStage, string projectRoot)
        : this(pages, initialTheme, save, stop, readStage, projectRoot, null, false) { }

    public StudioWindow(Forms.TabControl pages, string initialTheme, Action<string> save, Action stop, Func<string> readStage,
        string projectRoot, StudioActions actions, bool openOverview, bool startHostedAgent = false)
    {
        this.actions = actions;
        hostedAgentTest = startHostedAgent;
        this.pages=pages; this.save=save; this.stop=stop; this.readStage=readStage; this.projectRoot=projectRoot;
        Title="ReflexCore Studio";
        var iconPath = System.IO.Path.Combine(projectRoot ?? "", "assets", "reflexcore.ico");
        if (System.IO.File.Exists(iconPath))
            Icon = System.Windows.Media.Imaging.BitmapFrame.Create(new Uri(System.IO.Path.GetFullPath(iconPath)));
        Width=Math.Min(1440,SystemParameters.WorkArea.Width); Height=Math.Min(928,SystemParameters.WorkArea.Height); MinWidth=820; MinHeight=590;
        WindowStartupLocation=WindowStartupLocation.CenterScreen;
        current=Theme.All.FirstOrDefault(t=>t.Name==initialTheme) ?? Theme.All.First(t=>t.Name=="Nord");
        var appearanceSettings = WidgetSettings.Read(Path.Combine(WidgetSettings.Folder, "studio-appearance.json"));
        animate = Fx.Fun = WidgetSettings.Bool(appearanceSettings, "theme_animations", true);
        motionSwitch.Put(animate);
        captionSwitch.Put(WidgetSettings.Bool(appearanceSettings, "themed_title_bar", true));
        glowSwitch.Put(WidgetSettings.Bool(appearanceSettings, "oracle_glow", true));
        advancedGlow.Put(WidgetSettings.Bool(appearanceSettings, "oracle_glow_advanced", true));
        pointerGlow.Put(WidgetSettings.Bool(appearanceSettings, "oracle_glow_pointer", true));
        LoadLiving(); LoadOperationalLog(); InitStudioButtons(); InitSurfaceStyles();
        InitializeLimitNote();
        BuildShell(); ApplyTheme(current,false);
        native.Child=pages;
        var hostedWheel=new HostedWheel(pages,()=>smooth && DecorativeActive,VisitHistory,SwitchLastPage);
        SelectPage(openOverview ? OverviewPage : Math.Max(0,pages.SelectedIndex));
        pulse.Tick+=(_,_)=>{stage.Text=readStage(); RefreshLiving(); RefreshResourceBar(); if(active==7)RefreshWidgetStatus(); if(active==LogsPage)RefreshLogs();};
        SourceInitialized+=(_,_)=>{
            var hwnd = new System.Windows.Interop.WindowInteropHelper(this).Handle;
            StudioTaskbar.Register(hwnd,projectRoot);
            if (actions != null && !hostedAgentTest && !string.IsNullOrEmpty(projectRoot))
                replay = new ReplayDesk(this, hwnd, System.IO.Path.Combine(
                    Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "ReflexCore", "replay"));
            ApplyBackdrop();
        };
        ContentRendered+=(_,_)=>{ stage.Text=readStage(); RefreshLiving(); UpdateLivingClock(); UpdateStatusPolling(); };
        StateChanged+=(_,_)=>{ if(WindowState==WindowState.Minimized){EndControl();mcpProbe?.Revoke();oracle?.Stop();gameX?.OnMinimize();} mcpProbe?.Refresh(); UpdateStatusPolling(); RefreshBackground(); };
        IsVisibleChanged+=(_,_)=>{if(!IsVisible){EndControl();mcpProbe?.Revoke();oracle?.Stop();gameX?.Stop();}mcpProbe?.Refresh();UpdateStatusPolling();};
        SizeChanged+=(_,_)=>{
            SizeRail();
            Dispatcher.BeginInvoke(DispatcherPriority.Loaded, new Action(RevealActiveNavigation));
        };
        MouseDown+=NavigationMouseDown;
        Closing+=(_,e)=>{
            EndControl();
            replay?.Stop();
            oracle?.CloseFrameSharing();
            mcpProbe?.Revoke();
            gameX?.Stop();
            if(changedWidgetKeys.Count>0 && !ApplyWidgetChanges())e.Cancel=true;
            if(!e.Cancel && fileWorkspace?.WaitForMonitoringClose()==true)e.Cancel=true;
        };
        Closed+=(_,_)=>{replay?.Dispose();mcpProbe?.Revoke();oracle?.Stop();hostedWheel.Dispose();widgetSave.Stop();pulse.Stop();rain.SetRunning(false);native.Child=null;native.Dispose();};
    }
    void UpdateStatusPolling() => pulse.IsEnabled=IsVisible && WindowState!=WindowState.Minimized;
    static Color Col(string hex)=>(Color)ColorConverter.ConvertFromString(hex);
    static SolidColorBrush Brush(string hex) { var b=new SolidColorBrush(Col(hex));b.Freeze();return b; }
    ImageBrush Artwork(string name,int width)
    {
        string key=name+"|"+width;
        if(artwork.TryGetValue(key,out var existing))return existing;
        var image=new BitmapImage();
        image.BeginInit();image.CacheOption=BitmapCacheOption.OnLoad;image.DecodePixelWidth=width;
        image.UriSource=new Uri("pack://application:,,,/ReflexCore.Studio;component/Art/"+name,UriKind.Absolute);
        image.EndInit();image.Freeze();
        var brush=new ImageBrush(image){Stretch=Stretch.UniformToFill};brush.Freeze();
        return artwork[key]=brush;
    }
    static TextBlock Label(string value,double size,string key="Text")
    {
        var label=new TextBlock{Text=value,VerticalAlignment=VerticalAlignment.Center};
        StudioText.SetBaseSize(label,size);
        label.SetResourceReference(TextBlock.ForegroundProperty,key);return label;
    }
    static Button Command(string text,Action handler)
    {
        var b=new Button{Content=text};b.Click+=(_,_)=>handler();AutomationProperties.SetName(b,text);return b;
    }
    void BuildShell()
    {
        InitCaption();background.Children.Add(wallpaper);background.Children.Add(living.BackgroundField());background.Children.Add(rain);background.Children.Add(chromeRoot);
        layout.ColumnDefinitions.Add(railWidth);layout.ColumnDefinitions.Add(new ColumnDefinition());
        sidebar.BorderThickness=new Thickness(0,0,1,0);sidebar.SetResourceReference(Border.BorderBrushProperty,"PanelOutline");
        var sidebarLayout=new DockPanel();
        var support=LivingButton("GitHub Support",()=>System.Diagnostics.Process.Start(
            new System.Diagnostics.ProcessStartInfo("https://github.com/sponsors/triple6xseven"){UseShellExecute=true}));
        support.ToolTip="GitHub Support";
        support.Margin=new Thickness(8,8,8,10);
        DockPanel.SetDock(support,Dock.Bottom);
        sidebarLayout.Children.Add(support);
        var mcpSettingsPath=System.IO.Path.Combine(projectRoot ?? "","data","settings");
        var mcpEnabledPath=System.IO.Path.Combine(mcpSettingsPath,"mcp.enabled");
        var mcpToggle=new Sw(System.IO.File.Exists(mcpEnabledPath)){Margin=new Thickness(8,0,8,3)};
        mcpToggle.Padding=new Thickness(10,7,10,7);
        void UpdateMcpLabel()
        {
            var status=mcpToggle.IsChecked==true?"MCP On":"MCP Off";
            mcpToggle.Content=ActualWidth<1000?"":status;
            mcpToggle.ToolTip=status;
            AutomationProperties.SetName(mcpToggle,"Enable or disable MCP tools");
        }
        UpdateMcpLabel();
        mcpToggle.Changed+=enabled=>{
            if(!enabled)mcpProbe?.Revoke();
            try {
                if(enabled){
                    System.IO.Directory.CreateDirectory(mcpSettingsPath);
                    System.IO.File.WriteAllText(mcpEnabledPath,"on");
                }else System.IO.File.Delete(mcpEnabledPath);
            }catch(System.IO.IOException){MessageBox.Show(this,"Could not save MCP status.","MCP settings");}
             catch(UnauthorizedAccessException){MessageBox.Show(this,"Could not save MCP status.","MCP settings");}
            mcpToggle.Put(System.IO.File.Exists(mcpEnabledPath));
            mcpProbe?.Refresh();
            ChangeActivitySharing();
            if (!McpOn()) { EndControl(); oracle?.CloseFrameSharing(); }
            gameX?.UpdateBridge();
            UpdateMcpLabel();
        };
        var mcpSettings=LivingButton("MCP settings",()=>ShowMcpSettings(mcpSettingsPath,mcpToggle));
        mcpSettings.Margin=new Thickness(8,3,8,3);
        DockPanel.SetDock(mcpToggle,Dock.Bottom);
        DockPanel.SetDock(mcpSettings,Dock.Bottom);
        sidebarLayout.Children.Add(mcpToggle);
        sidebarLayout.Children.Add(mcpSettings);
        mcpSettings.ToolTip="MCP settings";
        SizeChanged+=(_,_)=>{
            bool compact=ActualWidth<1000;
            support.Content=compact?"♥":"GitHub Support";
            mcpSettings.Content=compact?"MCP":"MCP settings";
            if(compact)mcpSettings.Padding=new Thickness(1,6,1,6);
            else mcpSettings.ClearValue(PaddingProperty);
            mcpToggle.Padding=compact?new Thickness(2,7,2,7):new Thickness(10,7,10,7);
            UpdateMcpLabel();
        };

        var back=BuildHistoryButton();
        DockPanel.SetDock(back,Dock.Bottom);
        sidebarLayout.Children.Add(back);

        var railScroll=new ScrollViewer { Content=rail, VerticalScrollBarVisibility=ScrollBarVisibility.Hidden, HorizontalScrollBarVisibility=ScrollBarVisibility.Disabled };
        new SmoothWheel(railScroll, () => smooth && DecorativeActive);
        railScroll.Resources[typeof(System.Windows.Controls.Primitives.ScrollBar)]=Resources["LivingScroll"];
        var railInlay=living.QuietCurrent();
        railInlay.Height=0;
        railInlay.VerticalAlignment=VerticalAlignment.Bottom;
        railInlay.IsHitTestVisible=false;
        GlassMaterial.Clip(railInlay,14);
        // Paint the inlay only in unused rail space. It does not reserve a row.
        railScroll.ScrollChanged+=(_,_)=>{
            double unused=railScroll.ViewportHeight-railScroll.ExtentHeight;
            railInlay.Height=Math.Max(0,Math.Min(86,unused));
        };
        sidebarLayout.Children.Add(new Grid { Children={railScroll,railInlay} });
        sidebar.Child=sidebarLayout;layout.Children.Add(sidebar);
        brand.Text="WORKSPACE";brand.FontSize=10;brand.FontWeight=FontWeights.SemiBold;brand.Margin=new Thickness(20,17,10,9);
        brand.SetResourceReference(TextBlock.ForegroundProperty,"Sub");rail.Children.Add(brand); navGroups.Add(brand);
        navSurface=new Grid { Margin=new Thickness(8,0,8,0) };
        navSurface.Children.Add(nav);
        navMarker.RenderTransform=navMarkerOffset;
        navMarker.SetResourceReference(Border.BackgroundProperty,"Accent");
        navSurface.Children.Add(navMarker);rail.Children.Add(navSurface);
        navSurface.Loaded+=(_,_)=>MoveNavMarker(false);
        navSurface.SizeChanged+=(_,_)=>MoveNavMarker(false);
        var tpl=NavigationTemplate();
        Button NavigationRow(string name, string glyph, Action open)
        {
            var row = new DockPanel { LastChildFill = true };
            var icon = Label(glyph, 16);
            icon.FontFamily = new FontFamily("Segoe MDL2 Assets");
            icon.Width = 34;
            row.Children.Add(icon);
            var caption = Label(name, 13);
            caption.TextWrapping = TextWrapping.Wrap;
            row.Children.Add(caption);
            navLabels.Add(caption);
            var button = new Button
            {
                Template = tpl, Content = row, ToolTip = name, Cursor = Cursors.Hand,
                HorizontalContentAlignment = HorizontalAlignment.Stretch,
                Padding = new Thickness(12, 6, 8, 6), Margin = new Thickness(0, 0, 0, 3)
            };
            button.SetResourceReference(Control.BackgroundProperty, "TransparentBrush");
            button.SetResourceReference(Control.BorderBrushProperty, "TransparentBrush");
            AutomationProperties.SetName(button, name);
            button.Click += (_, _) => open();
            nav.Children.Add(button);
            return button;
        }

        foreach (int index in new[]{ OverviewPage,0,FileIntelligencePage,QueuePage,SkillsPage,1,OraclePage,GameXPage,3,4,5,2,LogsPage,7,6 }) {
            if(index==FileIntelligencePage && actions?.FileIndex==null)continue;
            string group = index==1 ? "RUNTIME" : index==2 ? "ENGINEERING" : index==7 ? "CUSTOMIZATION" : null;
            if(group!=null){
                var label=Label(group,10,"Sub"); label.Margin=new Thickness(12,10,0,7);
                nav.Children.Add(label); navGroups.Add(label);
            }
            var button = NavigationRow(names[index], glyphs[index], () => SelectPage(index));
            button.Tag = index;
            navButtons.Add(button);
            // Replay is a companion window. Opening it must preserve the page and history.
            if (index == 0)
            {
                replayLauncher = NavigationRow("ReflexReplay", "\uE72C", ShowReplay);
                replayLauncher.Visibility = Visibility.Collapsed;
            }
        }
        var main=new DockPanel();Grid.SetColumn(main,1);layout.Children.Add(main);
        var head=new DockPanel{Margin=new Thickness(17,10,16,9)};
        var stopper = LivingButton("■  Stop task", () =>
        {
            replay?.Stop();
            stopFieldWatch?.Invoke();
            gameX?.Stop();
            oracle?.Stop();
            limitRequest?.Cancel();
            stopAgentSearch?.Invoke();
            stopFolderCheck?.Invoke();
            stopChromeHeading?.Invoke();
            stopBrowserSummary?.Invoke();
            stopSubjectSearch?.Invoke();
            stopReflexBatch?.Invoke();
            fileWorkspace?.StopAllFileWork();
            stop();
        });
        stopper.ToolTip = "Stop the current agent task, image matching, batch conversion, indexing, live monitoring and observation";
        StudioText.SetBaseSize(stage,12);stage.Margin=new Thickness(12,0,16,0);stage.VerticalAlignment=VerticalAlignment.Center;stage.SetResourceReference(TextBlock.ForegroundProperty,"Sub");
        var find=LivingButton("Find action",ShowCommandPalette);find.ToolTip="Find an action (Ctrl+K)";
        find.Margin=new Thickness(6,0,0,0);
        pageActions.Children.Add(find);pageActions.Children.Add(stage);pageActions.Children.Add(stopper);
        pageActions.VerticalAlignment=VerticalAlignment.Center;
        DockPanel.SetDock(pageActions,Dock.Right);head.Children.Add(pageActions);
StudioText.SetBaseSize(title,26);title.FontWeight=FontWeights.SemiBold;title.VerticalAlignment=VerticalAlignment.Center;title.SetResourceReference(TextBlock.ForegroundProperty,"Text");head.Children.Add(title);
        pageHead.Child=head;DockPanel.SetDock(pageHead,Dock.Top);main.Children.Add(pageHead);
        var footer=ResourceBar();footer.Margin=new Thickness(16,0,16,9);
        DockPanel.SetDock(footer,Dock.Bottom);main.Children.Add(footer);
        RefreshResourceBar();
        body.Children.Add(native);body.Children.Add(localPlay);body.Children.Add(overview);body.Children.Add(agentWorkspace);
        body.Children.Add(queueWorkspace);body.Children.Add(skillWorkspace);body.Children.Add(logsWorkspace);body.Children.Add(appearance);body.Children.Add(widgets);
        body.Children.Add(fileIntelligenceWorkspace);body.Children.Add(oracleHost);main.Children.Add(body);
    }
    void SizeRail()
    {
        bool compact=ActualWidth<1000;railWidth.Width=new GridLength(compact?66:Math.Max(208,Math.Min(267,ActualWidth*.158)));
        foreach(var group in navGroups)group.Visibility=compact?Visibility.Collapsed:Visibility.Visible;
        foreach(var label in navLabels)label.Visibility=compact?Visibility.Collapsed:Visibility.Visible;
    }
    public void SelectPage(int index)=>SwitchPage(index,true);
    void VisitHistory(int delta){
        int next=historyIndex+delta;
        if(next>=0 && next<history.Count){historyIndex=next;SwitchPage(history[next],false);}
    }
    void SwitchPage(int index,bool remember)
    {
        if(index<0||index>=names.Length)return;
        if(remember && active!=index){
            history.RemoveRange(historyIndex+1,history.Count-historyIndex-1);
            if(history.Count==64)history.RemoveAt(0);
            history.Add(index);historyIndex=history.Count-1;
        }
        if (active!=index) { EndControl(); alternatePage=active; }
        active=index;title.Text=names[index];
        bool showAppearance=index==6, showWidgets=index==7, showOverview=index==OverviewPage,
            showNativeAgent=index==0 && actions!=null && !hostedAgentTest, showQueue=index==QueuePage, showSkills=index==SkillsPage;
        bool showFiles=index==FileIntelligencePage && actions?.FileIndex!=null;
        ShowFileIntelligence(showFiles);
        ShowOracle(index == OraclePage);
        ShowGameX(index == GameXPage);
        bool showLogs=index==LogsPage;
        if(showLogs && logsWorkspace.Children.Count==0)BuildLogsWorkspace();
        logsWorkspace.Visibility=showLogs?Visibility.Visible:Visibility.Collapsed;
        if(showLogs)RefreshLogs();
        bool showLocalPlay=index==3 && actions?.GameTool!=null;
        if(showLocalPlay && localPlay.Content==null)BuildLocalPlay();
        localPlay.Visibility=showLocalPlay?Visibility.Visible:Visibility.Collapsed;
        if(showAppearance && appearance.Content==null)BuildAppearance();
        if(showWidgets && widgets.Content==null)BuildWidgets();
        if(showOverview && overview.Content==null)BuildOverview();
        if(showNativeAgent && agentWorkspace.Content==null)BuildAgentWorkspace();
        if(showQueue && queueWorkspace.Children.Count==0)BuildQueueWorkspace();
        if(showSkills && skillWorkspace.Child==null)BuildSkillWorkspace();
        skillWorkspace.Visibility=showSkills?Visibility.Visible:Visibility.Collapsed;
        appearance.Visibility=showAppearance?Visibility.Visible:Visibility.Collapsed;
        widgets.Visibility=showWidgets?Visibility.Visible:Visibility.Collapsed;
        overview.Visibility=showOverview?Visibility.Visible:Visibility.Collapsed;
        agentWorkspace.Visibility=showNativeAgent?Visibility.Visible:Visibility.Collapsed;
        queueWorkspace.Visibility=showQueue?Visibility.Visible:Visibility.Collapsed;
        native.Visibility=index==OraclePage||index==GameXPage||showFiles||showLogs||showLocalPlay||showAppearance||showWidgets||showOverview||showNativeAgent||showQueue||showSkills?Visibility.Collapsed:Visibility.Visible;
        var actionHost=showOverview && caption.Visibility==Visibility.Visible?captionActions:(Panel)pageHead.Child;
        if(pageActions.Parent!=actionHost)
        {
            (pageActions.Parent as Panel)?.Children.Remove(pageActions);
            actionHost.Children.Insert(0,pageActions);
        }
        pageHead.Visibility=actionHost==captionActions?Visibility.Collapsed:Visibility.Visible;
        if(native.Visibility==Visibility.Visible && index<pages.TabCount)pages.SelectedIndex=index;
        foreach(var button in navButtons)
                    {
            bool chosen=(int)button.Tag==index;
            button.SetResourceReference(Control.BackgroundProperty,chosen?"LivingNavActive":"TransparentBrush");
            button.SetResourceReference(Control.BorderBrushProperty,chosen?"GlassRim":"TransparentBrush");
        }
        SizeRail();MoveNavMarker(DecorativeActive);RevealActiveNavigation();ApplyBackdrop();RefreshBackground();RefreshLiving();
    }
    void RevealActiveNavigation() =>
        navButtons.FirstOrDefault(button => (int)button.Tag == active && button.IsLoaded)?.BringIntoView();
    void MoveNavMarker(bool animateMarker)
    {
        if (navSurface == null || !navSurface.IsLoaded) return;
        var selected = navButtons.FirstOrDefault(button => (int)button.Tag == active);
        if (selected == null || selected.ActualHeight == 0) return;
        double previous = navMarkerOffset.Y;
        double next = selected.TranslatePoint(new Point(0, (selected.ActualHeight - navMarker.Height) / 2), navSurface).Y;
        navMarkerOffset.BeginAnimation(TranslateTransform.YProperty, null);
        navMarkerOffset.Y = next;
        if (animateMarker && Math.Abs(previous-next)>1)
        {
            navMarkerOffset.BeginAnimation(TranslateTransform.YProperty,
                new DoubleAnimation(previous, next, TimeSpan.FromMilliseconds(145))
                {
                    EasingFunction = new QuadraticEase { EasingMode = EasingMode.EaseOut },
                    FillBehavior = FillBehavior.Stop
                });
        }
    }

    public void SelectHostedAgentForTest()
    {
        hostedAgentTest = true;
        SwitchPage(0,false);
        UpdateLayout();
        Forms.Application.DoEvents();
        hostedAgentTest = false;
    }
    void ApplyTheme(Theme theme,bool persist)
    {
        current=theme;
        foreach(var item in new Dictionary<string,string>{
            {"Text",theme.Text},{"Sub",theme.Sub},{"Accent",theme.Accent},{"Accent2",theme.Accent2},{"OnAccent",theme.OnAccent},
            {"Track",theme.Track},{"Card",theme.Card},{"SurfaceFill",theme.Card},{"SurfaceInset",theme.Track},{"SurfaceOutline",theme.Track},
            {"PanelOutline",theme.Track},{"PopupSurface",theme.Card},{"ButtonSurface",theme.Track},{"ButtonText",theme.Text}})
            Resources[item.Key]=Brush(item.Value);
        int k=theme.ControlKind;Resources["ControlKind"]=k;
        Resources["ButtonCorner"]=Resources["SurfaceCorner"]=new CornerRadius(k==1||theme.Pixel?1:7);
        Resources["ThumbCorner"]=new CornerRadius(k==1?1:12);Resources["ButtonGloss"]=theme.Glass?.18:0d;
        string texture=k==3?"alien-alloy.png":k==4?"dark-forged.png":k==6?"zxc-overdrive-rain.png":null;
        Resources["ThemeTexture"]=texture==null?Brushes.Transparent:(System.Windows.Media.Brush)Artwork(texture,600);
        Resources["MaterialButtonTemplate"]=Resources[k==3?"AlienButtonTemplate":k==4?"FantasyButtonTemplate":k==5?"ZxcButtonTemplate":k==6?"OverdriveButtonTemplate":"ModernButtonTemplate"];
        Resources["ActiveButtonFace"]=Resources["NeonButtonFace"];
        if((k==1 || k==2) && !SystemParameters.HighContrast)
        {
            var face=ClassicButtonFace(k==1);
            Resources["MaterialButtonTemplate"]=Resources["ActiveButtonFace"]=face;
        }
        ApplyTypography();Background=background.Background=Brush(theme.Bg);
        sidebar.Background=Brush(theme.Card);pageHead.Background=Brush(theme.Card);

        PaintPages(pages,theme);PaintTiles();ApplyLivingPalette(theme);RefreshBackground();
        if(persist)save(theme.Name);
    }
    void RefreshBackground()
    {
        if(SystemParameters.HighContrast)
        {
            wallpaper.Background=null;sidebar.Background=pageHead.Background=SystemColors.WindowBrush;
            rain.SetRunning(false);return;
        }
        string asset=chosenWall ?? current.Artwork ?? (current.Name=="zxc"?"zxc-overdrive-rain.png":null);
        wallpaper.Background=asset!=null && showWallpaper?Artwork(asset,960):null;
        wallpaper.Opacity=(1-tint/125)*(active==6 ? 1 : .20);
        sidebar.SetResourceReference(Border.BackgroundProperty,"LivingRail");
        pageHead.Background=Brushes.Transparent;
        rain.SetRunning(animate && current.Name=="Hacker" && active==6 && DecorativeActive);
    }
    static void PaintPages(Forms.Control c,Theme theme)
    {
        var bg=System.Drawing.ColorTranslator.FromHtml(theme.Bg);
        var card=System.Drawing.ColorTranslator.FromHtml(theme.Card);
        var ink=System.Drawing.ColorTranslator.FromHtml(theme.Text);
        var track=System.Drawing.ColorTranslator.FromHtml(theme.Track);
        var accent=System.Drawing.ColorTranslator.FromHtml(theme.Accent);
        if(c is Forms.DataGridView grid){
            grid.BackgroundColor=bg;grid.GridColor=track;grid.DefaultCellStyle.BackColor=card;grid.DefaultCellStyle.ForeColor=ink;
            grid.DefaultCellStyle.SelectionBackColor=track;grid.DefaultCellStyle.SelectionForeColor=ink;
            grid.ColumnHeadersDefaultCellStyle.BackColor=track;grid.ColumnHeadersDefaultCellStyle.ForeColor=accent;
        }else if(c is Forms.ListView list){
            list.BackColor=card;list.ForeColor=ink;list.Invalidate();
        }else if(c is Forms.TabControl tab){
            tab.BackColor=bg;tab.ForeColor=ink;tab.Invalidate();
        }else if(c is Forms.Button b){
            b.BackColor=track;b.ForeColor=ink;b.FlatAppearance.BorderColor=accent;
        }else if(c is Forms.TextBoxBase || c is Forms.ComboBox || c is Forms.NumericUpDown){
            c.BackColor=card;c.ForeColor=ink;
        }else if(c is Forms.Label || c is Forms.Panel || c is Forms.TabPage || c is Forms.Form || c is Forms.UserControl){
            if(c.BackColor.A!=0)c.BackColor=bg;c.ForeColor=ink;
        }
        foreach(Forms.Control child in c.Controls)PaintPages(child,theme);
        if(c.Tag is Action<System.Drawing.Color,System.Drawing.Color,System.Drawing.Color> paintChart)paintChart(card,ink,accent);
    }
    public void RestorePage(int page){SelectPage(page);if(WindowState==WindowState.Minimized)WindowState=WindowState.Normal;Activate();}
}

