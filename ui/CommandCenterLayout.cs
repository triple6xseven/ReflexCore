using System;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using ReflexCore.Bridge;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    static readonly string[] meterNames = { "CPU", "GPU", "RAM", "Workspace", "Runtime", "Session" };
    readonly bool[] showMeter = { true,true,true,true,true,true };
    readonly FrameworkElement[] meterViews = new FrameworkElement[meterNames.Length];
    readonly TextBlock[] meterValues = new TextBlock[meterNames.Length];
    readonly Border[][] meterBars = new Border[2][];
    readonly ResourceCounters hostCounters = new();
    bool readingMeters, metersClosed;
    DateTime nextSample;
    static TextBlock Glyph(string icon, double size = 17)
    {
        var label = Label(icon,size,"Accent");
        label.FontFamily = new FontFamily("Segoe MDL2 Assets");
        return label;
    }

    static FrameworkElement SectionTitle(string text, string icon)
    {
        var panel = new DockPanel();
        var glyph = Glyph(icon);
        glyph.Margin = new Thickness(0,0,9,0);
        panel.Children.Add(glyph);
        panel.Children.Add(Heading(text,16));
        return panel;
    }

    static Border Divider()
    {
        var line = new Border { Height=1, Margin=new Thickness(0,10,0,10) };
        line.SetResourceReference(Border.BackgroundProperty,"LivingLine");
        return line;
    }

    Border Pill(string text, string key = "Sub")
    {
        var border = new Border
        {
            Child=Label(text,11,key), Padding=new Thickness(9,4,9,4),
            CornerRadius=new CornerRadius(11), BorderThickness=new Thickness(1)
        };
        border.SetResourceReference(Border.BorderBrushProperty,"LivingLine");
        border.SetResourceReference(Border.BackgroundProperty,"LivingWell");
        return border;
    }

    Grid SplitWorkspace(FrameworkElement main, FrameworkElement inspector, double sideWidth = 280)
    {
        var grid = new Grid();
        var side = new ColumnDefinition();
        grid.ColumnDefinitions.Add(new ColumnDefinition());
        grid.ColumnDefinitions.Add(side);
        grid.RowDefinitions.Add(new RowDefinition { Height=GridLength.Auto });
        grid.RowDefinitions.Add(new RowDefinition { Height=GridLength.Auto });
        grid.Children.Add(main);
        grid.Children.Add(inspector);
        void Arrange(double width)
        {
            bool wide = width >= sideWidth + 480;
            side.Width = new GridLength(wide ? sideWidth : 0);
            Grid.SetColumn(inspector,wide ? 1 : 0);
            Grid.SetRow(inspector,wide ? 0 : 1);
            inspector.Margin = wide ? new Thickness(12,0,0,0) : new Thickness(0,12,0,0);
        }
        grid.SizeChanged += (_,e) => Arrange(e.NewSize.Width);
        Arrange(0);
        return grid;
    }

    readonly System.Collections.Generic.List<int> meterOrder=new(){0,1,2,3,4,5};
    readonly WrapPanel metersPanel=new();
    void ApplyMeterOrder()
    {
        metersPanel.Children.Clear();
        foreach(int id in meterOrder)if(meterViews[id]!=null)metersPanel.Children.Add(meterViews[id]);
    }

    FrameworkElement ResourceBar()
    {
        var row = new DockPanel { Margin=new Thickness(14,6,14,6) };
        var details = LivingButton("Diagnostics", () => SelectPage(2));
        StudioText.SetBaseSize(details,11);
        details.MinHeight = 24;
        details.Padding = new Thickness(8,3,8,3);
        DockPanel.SetDock(details,Dock.Right);
        row.Children.Add(details);

        string[] icons = { "\uE950", "\uE7F4", "\uE964", "\uEDA2", "\uE7E8", "\uE77B" };
        for (int i=0; i<meterNames.Length; i++)
        {
            var slot = new StackPanel {Orientation=Orientation.Horizontal, Margin=new Thickness(0,0,20,0),
                VerticalAlignment=VerticalAlignment.Center, Visibility=showMeter[i]?Visibility.Visible:Visibility.Collapsed};
            slot.Children.Add(Glyph(icons[i],15));
            var value=Label(meterNames[i]+"  —",12);
            value.Margin=new Thickness(7,0,5,0);
            slot.Children.Add(value);
            if(i<2)
            {
                meterBars[i]=new Border[8];
                for(int k=0;k<8;k++)
                {
                    var bar=new Border {Width=5, Height=7, Margin=new Thickness(0,0,1,0),CornerRadius=new CornerRadius(1)};
                    bar.SetResourceReference(Border.BackgroundProperty,"Track");
                    slot.Children.Add(bar);
                    meterBars[i][k]=bar;
                }
            }

            meterViews[i]=slot;
            meterValues[i]=value;
        }
        ApplyMeterOrder();
        row.Children.Add(metersPanel);
        Closed+=(_,_)=>{metersClosed=true;if(!readingMeters)hostCounters.Dispose();};
        return LivingCard(row);
    }

    async void RefreshResourceBar()
    {
        if(metersClosed || readingMeters || !IsVisible || WindowState==WindowState.Minimized ||
            meterValues[0]==null || DateTime.UtcNow<nextSample || !showMeter.Any(v=>v))return;
        nextSample=DateTime.UtcNow.AddSeconds(3);
        meterValues[4].Text="Runtime  "+readStage();
        meterValues[5].Text="Session  Local";
        if(!showMeter.Take(4).Any(v=>v))return;
        readingMeters=true;
        var enabled=(bool[])showMeter.Clone();
        try
        {
            var values=new string[4];
            var loads=new double?[2];
            await Task.Run(()=>
            {
                if(enabled[0])loads[0]=hostCounters.ReadCpuPercent();
                if(enabled[1])loads[1]=hostCounters.ReadAdapters().Select(g=>(double?)g.UtilizationPercent).Max();
                for(int i=0;i<2;i++) if(loads[i].HasValue)values[i]=$"{loads[i]:0}%";
                if(enabled[2] && hostCounters.ReadMemory() is ResourceCounters.MemoryReading ram)
                    values[2]=$"{ram.UsedBytes/1073741824d:0.0} / {ram.TotalBytes/1073741824d:0.0} GiB";
                if(enabled[3] && !string.IsNullOrEmpty(projectRoot))
                {
                    var drive=new DriveInfo(Path.GetPathRoot(projectRoot));
                    if(drive.IsReady)values[3]=$"{drive.AvailableFreeSpace/1073741824d:0.0} GiB free";
                }
            });
            if(metersClosed)return;
            for(int i=0;i<4;i++)
            {
                meterValues[i].Text=meterNames[i]+"  "+(values[i]??"—");
                if(i<2)for(int k=0;k<8;k++)
                    meterBars[i][k].SetResourceReference(Border.BackgroundProperty,k<Math.Ceiling((loads[i]??0)*.08)?"Accent":"Track");
            }
        }
        catch(Exception ex) when(ex is IOException || ex is UnauthorizedAccessException || ex is System.ComponentModel.Win32Exception || ex is InvalidOperationException)
        {
            for(int i=0;i<4;i++)meterValues[i].Text=meterNames[i]+"  —";
            foreach(var group in meterBars)foreach(var bar in group)bar.SetResourceReference(Border.BackgroundProperty,"Track");
        }
        finally {readingMeters=false;if(metersClosed)hostCounters.Dispose();}
    }
}
