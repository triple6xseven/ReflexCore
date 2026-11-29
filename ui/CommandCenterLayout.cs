using System;
using System.Diagnostics;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    readonly TextBlock studioResources = new();
    TimeSpan resourceCpu;
    long resourceClock;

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

    FrameworkElement ResourceBar()
    {
        var row = new DockPanel { Margin=new Thickness(14,6,14,6) };
        var details = LivingButton("Diagnostics", () => SelectPage(2));
        details.FontSize = 11;
        details.MinHeight = 24;
        details.Padding = new Thickness(8,3,8,3);
        DockPanel.SetDock(details,Dock.Right);
        row.Children.Add(details);
        studioResources.SetResourceReference(TextBlock.ForegroundProperty,"Sub");
        studioResources.FontSize = 11;
        studioResources.SetResourceReference(TextBlock.FontFamilyProperty,"TypeMetric");
        row.Children.Add(studioResources);
        return LivingCard(row);
    }

    void RefreshResourceBar()
    {
        using var process = Process.GetCurrentProcess();
        long now = Stopwatch.GetTimestamp();
        var cpu = process.TotalProcessorTime;
        string usage = resourceClock == 0 ? "Sampling" :
            $"{Math.Max(0, Math.Min(100, (cpu-resourceCpu).TotalSeconds * Stopwatch.Frequency * 100 /
                ((now-resourceClock) * (double)Environment.ProcessorCount))):0.0}% CPU";
        resourceCpu = cpu;
        resourceClock = now;
        studioResources.Text = $"Studio process     {usage}     ·     {process.PrivateMemorySize64 / 1048576.0:0} MiB private memory";
    }
}
