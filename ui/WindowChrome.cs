using System;
using System.IO;
using System.Reflection;
using System.Text.RegularExpressions;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Shell;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    readonly DockPanel chromeRoot=new();
    readonly DockPanel caption=new(){Height=62};
    readonly Grid captionFrame=new(){Height=62,ClipToBounds=true};
    readonly DockPanel captionActions=new(){VerticalAlignment=VerticalAlignment.Center};
    void InitCaption()
    {
        Content=background;
        captionFrame.SetResourceReference(Panel.BackgroundProperty,"HeaderSurface");
        captionFrame.Children.Add(living.LightField(.40));
        var crest = living.Waves(.98, crest:true);
        crest.OpacityMask = LivingMotion.GradientMask();
        captionFrame.Children.Add(crest);
        captionFrame.Children.Add(caption);
        DockPanel.SetDock(captionFrame,Dock.Top);
        chromeRoot.Children.Add(captionFrame);
        chromeRoot.Children.Add(layout);
        PopulateCaption(this,caption,"ReflexCore Studio");
        caption.Background=Brushes.Transparent;
        StateChanged+=(_,_)=>UpdateChromeInset();
        ApplyCaption(captionSwitch.On);
    }
    static void PopulateCaption(Window window,DockPanel bar,string windowTitle)
    {
        bar.SetResourceReference(Panel.BackgroundProperty,"Card");
        bool primary = window is StudioWindow;
        var keys = new StackPanel { Orientation=Orientation.Horizontal };
        var capsule = new Border {
            Child=keys,CornerRadius=new CornerRadius(22),BorderThickness=new Thickness(1),
            Padding=new Thickness(3,2,3,2),Margin=primary?new Thickness(12,0,13,0):new Thickness(4,0,5,0),
            VerticalAlignment=VerticalAlignment.Center
        };
        capsule.SetResourceReference(Border.BackgroundProperty,"CaptionGlass");
        capsule.SetResourceReference(Border.BorderBrushProperty,"CaptionOutline");
        WindowChrome.SetIsHitTestVisibleInChrome(capsule,true);
        DockPanel.SetDock(capsule,Dock.Right);
        bar.Children.Add(capsule);

        var minimise = CaptionButton("Minimize","M1,5 L13,5",() => SystemCommands.MinimizeWindow(window));
        var maximise = CaptionButton("Maximize","M2,1 L12,1 12,11 2,11 Z",() =>
        {
            if(window.WindowState==WindowState.Maximized)SystemCommands.RestoreWindow(window);
            else SystemCommands.MaximizeWindow(window);
        });
        var close = CaptionButton("Close","M2,1 L12,11 M12,1 L2,11",window.Close);
        close.SetResourceReference(Control.ForegroundProperty,"Accent");
        foreach (var button in new[]{minimise,maximise,close})
        {
            button.Width=primary?43:29;
            button.Height=primary?30:23;
            keys.Children.Add(button);
        }
        window.StateChanged+=(_,_)=>{
            bool isMax=window.WindowState==WindowState.Maximized;
            string action=isMax?"Restore":"Maximize";
            ((System.Windows.Shapes.Path)maximise.Content).Data=CaptionGeometry(isMax
                ?"M2,4 L10,4 10,12 2,12 Z M5,4 L5,1 13,1 13,9 10,9"
                :"M2,1 L12,1 12,11 2,11 Z");
            maximise.ToolTip=action;
            System.Windows.Automation.AutomationProperties.SetName(maximise,action);
        };

        if(window is StudioWindow studio)
        {
            WindowChrome.SetIsHitTestVisibleInChrome(studio.captionActions,true);
            DockPanel.SetDock(studio.captionActions,Dock.Right);
            bar.Children.Add(studio.captionActions);
        }

        if(primary && window.Icon!=null)
        {
            var mark=new Border {
                CornerRadius=new CornerRadius(16),Width=32,Height=32,VerticalAlignment=VerticalAlignment.Center,
                BorderThickness=new Thickness(1),Margin=new Thickness(16,0,10,0),
                Child=new Image{Source=window.Icon,Width=23,Height=23}
            };
            mark.SetResourceReference(Border.BackgroundProperty,"CaptionGlass");
            mark.SetResourceReference(Border.BorderBrushProperty,"CaptionOutline");
            bar.Children.Add(mark);
        }
        var name=Heading(windowTitle,primary?20:13);
        name.Margin=new Thickness(primary?0:12,0,0,0);
        if(primary)
        {
            var build=ReadCaptionBuild();
            name.Inlines.Add(new System.Windows.Documents.Run("   "+build)
                { FontSize=12, FontWeight=FontWeights.Normal });
            name.TextTrimming=TextTrimming.CharacterEllipsis;
            name.ToolTip=windowTitle+" · "+build;
        }
        bar.Children.Add(name);
    }

    static string ReadCaptionBuild()
    {
        // A managed update can keep an earlier installer and add-on contract.
        // Show the executing Studio version, with the hosting revision when available.
        var product = typeof(StudioWindow).Assembly.GetCustomAttribute<AssemblyInformationalVersionAttribute>()?.InformationalVersion;
        if (string.IsNullOrEmpty(product) || !Regex.IsMatch(product, @"\A[0-9][0-9A-Za-z.+-]{0,47}\z"))
            product = "Development build";
        string version = Regex.Replace(product, @"-beta\.([0-9]+)\z", " Beta $1");
        var revision = ReadStudioRevision();
        return revision == null ? version : version + " · " + revision;
    }

    static string ReadStudioRevision()
    {
        var root=Path.GetFullPath(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"..","..","..",".."));
        try
        {
            var revision=ReadCaptionStamp(Path.Combine(root,"SOURCE-REVISION.txt"));
            if(Regex.IsMatch(revision,@"\A[0-9a-f]{40}\z"))
                return revision.Substring(0,7);
        }
        catch(IOException) { }
        catch(UnauthorizedAccessException) { }
        return null;
    }

    static string ReadCaptionStamp(string path)
    {
        var file=new FileInfo(path);
        return file.Exists && file.Length<=128 ? File.ReadAllText(path).Trim() : "";
    }

    static Button CaptionButton(string label,string shape,Action click)
    {
        var button=Command(label,click);
        var icon=new System.Windows.Shapes.Path {
            Data=CaptionGeometry(shape),Width=13,Height=12,StrokeThickness=1.55,
            StrokeStartLineCap=PenLineCap.Round,StrokeEndLineCap=PenLineCap.Round,
            Stretch=Stretch.None,IsHitTestVisible=false
        };
        icon.Fill=Brushes.Transparent;
        icon.SetBinding(System.Windows.Shapes.Shape.StrokeProperty,new System.Windows.Data.Binding(nameof(Control.Foreground)){
            Source=button
        });
        button.Content=icon;
        button.ToolTip=label;
        button.SetResourceReference(StyleProperty,"LivingCaptionButton");
        return button;
    }

    static Geometry CaptionGeometry(string outline)
    {
        var geometry=Geometry.Parse(outline);
        geometry.Freeze();
        return geometry;
    }

    static void SetThemedDialogContent(Window window,UIElement content)
    {
        var frame=new DockPanel();
        var bar=new DockPanel {Height=34};
        PopulateCaption(window,bar,window.Title);
        DockPanel.SetDock(bar,Dock.Top);
        frame.Children.Add(bar);
        frame.Children.Add(content);
        window.Content=frame;
        WindowChrome.SetWindowChrome(window,CreateCaptionChrome());
        window.StateChanged+=(_,_)=>frame.Margin=CaptionInset(window.WindowState==WindowState.Maximized);
    }

    static Thickness CaptionInset(bool maximized)
    {
        var border=SystemParameters.WindowResizeBorderThickness;
        return maximized ? new Thickness(border.Left+4,border.Top+4,border.Right+4,border.Bottom+4) : new Thickness(0);
    }

    static WindowChrome CreateCaptionChrome(double height=34)=>new WindowChrome {CaptionHeight=height,
        ResizeBorderThickness=new Thickness(6),GlassFrameThickness=new Thickness(0),
        CornerRadius=new CornerRadius(0),UseAeroCaptionButtons=false};

    void UpdateChromeInset()
    {
        chromeRoot.Margin=CaptionInset(caption.Visibility==Visibility.Visible && WindowState==WindowState.Maximized);
    }
    void ApplyCaption(bool custom)
    {
        captionFrame.Visibility=caption.Visibility=custom?Visibility.Visible:Visibility.Collapsed;
        WindowChrome.SetWindowChrome(this,custom?CreateCaptionChrome(62):null);
        ApplyBackdrop();
        if(active==OverviewPage && pageActions.Parent is Panel parent)
        {
            var next=custom?captionActions:(Panel)pageHead.Child;
            if(parent!=next){parent.Children.Remove(pageActions);next.Children.Insert(0,pageActions);}
            pageHead.Visibility=custom?Visibility.Collapsed:Visibility.Visible;
        }
        UpdateChromeInset();
    }
}

