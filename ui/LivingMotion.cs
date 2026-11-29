using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Shapes;
using System.Windows.Threading;

namespace ReflexCore.Studio;

sealed class LivingMotion
{
    static readonly Geometry Ribbon = ParseGeometry("M-10,56 C22,55 31,16 56,27 C73,35 85,50 115,14 L115,33 C90,64 70,50 52,39 C30,26 24,71 -10,65 Z");
    static readonly Geometry Strand = ParseGeometry("M0,62 C27,66 31,23 52,33 C72,42 88,57 110,23");
    static readonly Geometry Orbit = ParseGeometry("M2,36 C2,17 36,2 77,2 C118,2 152,17 152,36 C152,55 118,70 77,70 C36,70 2,55 2,36 Z");
    readonly DispatcherTimer timer = new(DispatcherPriority.Background);
    readonly Stopwatch clock = new();
    readonly List<(Grid Subject, TranslateTransform Offset, ScaleTransform Scale, double Phase)> waves = new();
    readonly List<(Ellipse Glow, TranslateTransform Offset, double Phase, double Strength)> fields = new();
    readonly List<Ellipse> cores = new();
    double verifiedAt = double.NegativeInfinity;
    bool working, verifying;
    readonly List<RotateTransform> orbits = new();
    readonly List<Path> accents = new();
    readonly List<Path> secondary = new();
    readonly List<Path> violet = new();
    readonly List<System.Windows.Controls.Panel> surfaces = new();
    double elapsed;
    bool ultra;
    internal int TickCount { get; private set; }
    internal bool Running => timer.IsEnabled;

    internal LivingMotion() => timer.Tick += (_, _) => Frame();

    static Geometry ParseGeometry(string value)
    {
        var geometry = Geometry.Parse(value);
        geometry.Freeze();
        return geometry;
    }

    internal Grid LightField(double strength)
    {
        var surface = new Grid { IsHitTestVisible=false, ClipToBounds=true };
        surfaces.Add(surface);
        var canvas=new Canvas { IsHitTestVisible=false };
        surface.Children.Add(canvas);
        for(int i=0;i<2;i++)
        {
            var drift=new TranslateTransform();
            var glow=new Ellipse { RenderTransform=drift, Opacity=strength*(i==0?.62:.46) };
            glow.SetResourceReference(Shape.FillProperty,i==0?"LivingAmbient":"LivingAmbientSecondary");
            bool leading=i==0;
            glow.Width=i==0?660:780;

            glow.Height=i==0?420:470;
            fields.Add((glow,drift,i*Math.PI,strength));
            canvas.Children.Add(glow);
            surface.SizeChanged+=(_,e)=>
            {
                Canvas.SetLeft(glow,leading?-60:e.NewSize.Width-glow.Width+60);
                Canvas.SetTop(glow,leading?-40:e.NewSize.Height-glow.Height+45);
            };
        }
        return surface;
    }

    internal void Status(bool executing, bool checking)
    {
        working=executing;
        verifying=checking;
    }

    internal void Verified()
    {
        if(Running)verifiedAt=elapsed+clock.Elapsed.TotalSeconds;
    }

    internal Grid Waves(double opacity)
    {
        var surface = new Grid { IsHitTestVisible = false, ClipToBounds = true, Opacity = opacity };
        surfaces.Add(surface);
        for (int i = 0; i < 3; i++)
        {
            var movement = new TranslateTransform(0,i*7);
            var scale = new ScaleTransform(1,1);
            var transform = new TransformGroup();
            transform.Children.Add(scale);
            transform.Children.Add(movement);
            var group = new Grid { RenderTransform=transform, RenderTransformOrigin=new Point(.5,.55),
                Margin=new Thickness(-80,-10,-80,0), IsHitTestVisible=false };
            waves.Add((group,movement,scale,i*1.65+waves.Count/3*.14));
            var fill = new Path { Data = Ribbon, Stretch = Stretch.Fill, Opacity = .54 - .12*i };
            var line = new Path { Data = Strand, Stretch = Stretch.Fill, StrokeThickness = i == 0 ? 1.7 : .9, Opacity = .95 - .14*i };
            (i == 0 ? accents : i == 1 ? secondary : violet).Add(fill);
            (i == 0 ? accents : i == 1 ? secondary : violet).Add(line);
            group.Children.Add(fill);
            group.Children.Add(line);
            for(int j=0;j<3;j++)
            {
                var weave=new Path { Data=Strand,Stretch=Stretch.Fill,StrokeThickness=.65,
                    Opacity=.27-j*.046,Margin=new Thickness(0,j*4+3,0,0) };
                (i==0?accents:i==1?secondary:violet).Add(weave);
                group.Children.Add(weave);
            }
            surface.Children.Add(group);
        }
        return surface;
    }

    internal Grid Emblem()
    {
        var mark = new Grid { Width = 320, Height = 216, IsHitTestVisible = false, ClipToBounds = true };

        var core = new Ellipse { Width = 176, Height = 176, Opacity = .80 };
        core.SetResourceReference(Shape.FillProperty, "LivingHalo");
        mark.Children.Add(core);
        cores.Add(core);
        for (int i = 0; i < 3; i++)
        {
            var rotation = new RotateTransform(i == 0 ? -16 : i == 1 ? 56 : -49);
            orbits.Add(rotation);
            var layer = new Grid{Width=275-i*13,Height=96+i*10,HorizontalAlignment=HorizontalAlignment.Center,
                VerticalAlignment=VerticalAlignment.Center,RenderTransformOrigin=new Point(.5,.5),RenderTransform=rotation};
            mark.Children.Add(layer);
            var palette=i==0?accents:i==1?secondary:violet;
            for(int strand=0;strand<5;strand++)
            {
                var ribbon = new Path { Data=Orbit, Margin=new Thickness(strand*6,strand*4,strand*6,strand*4),
                    Stretch=Stretch.Fill, StrokeThickness=1, Opacity=.32-strand*.035 };
                palette.Add(ribbon);
                layer.Children.Add(ribbon);
            }
            var ring = new Path
            {
                Data=Orbit, Stretch=Stretch.Fill,StrokeThickness=i==0?2.2:1.4,Opacity=i==0?1:.82
            };
            palette.Add(ring);
            layer.Children.Add(ring);
        }
        return mark;
    }

    static Brush RibbonBrush(Color color)
    {
        var brush = new LinearGradientBrush { StartPoint = new(.02,.3), EndPoint = new(.95,.8) };
        brush.GradientStops.Add(new(Color.FromArgb(0,color.R,color.G,color.B), 0));
        brush.GradientStops.Add(new(Color.FromArgb(175,color.R,color.G,color.B), .55));
        brush.GradientStops.Add(new(Color.FromArgb(0,color.R,color.G,color.B), 1));
        brush.Freeze();
        return brush;
    }

    internal void Palette(Color accent, Color cyan, Color purple)
    {
        Apply(accent, accents);
        Apply(cyan, secondary);
        Apply(purple, violet);

        static void Apply(Color color, List<Path> paths)
        {
            var gradient = RibbonBrush(color);
            var orbital=new LinearGradientBrush(Color.FromArgb(130,color.R,color.G,color.B),color,35);
            orbital.GradientStops.Add(new GradientStop(Color.FromArgb(18,color.R,color.G,color.B),.40));
            orbital.Freeze();
            foreach (var path in paths)
            {
                if (path.Data == Ribbon) path.Fill = gradient;
                else path.Stroke = path.Data==Orbit?orbital:gradient;
            }
        }
    }

    internal void Set(bool enabled, bool upper, bool hidden, bool staticOnly)
    {
        ultra = upper;
        foreach (var surface in surfaces)
            surface.Visibility = staticOnly ? Visibility.Hidden : Visibility.Visible;
        if (!enabled || hidden || staticOnly)
        {
            if (clock.IsRunning) elapsed += clock.Elapsed.TotalSeconds;
            clock.Reset();
            timer.Stop();
            return;
        }
        var interval = TimeSpan.FromMilliseconds(ultra ? 34 : 67);
        if (timer.Interval != interval) timer.Interval = interval;
        if (!timer.IsEnabled) { clock.Restart(); timer.Start(); }
    }

    void Frame()
    {
        TickCount++;
        double activeTime=elapsed+clock.Elapsed.TotalSeconds;
        double angle=activeTime*(ultra?1:.65);
        double completion=Math.Max(0,1-(activeTime-verifiedAt)/1.45);
        double breathing=Math.Sin(angle*.41);
        foreach(var field in fields)
        {
            if(!field.Glow.IsVisible)continue;
            double phase=angle*.26+field.Phase;
            field.Offset.X=Math.Sin(phase)*(ultra?114:60);
            field.Offset.Y=Math.Cos(phase*.85)*(ultra?42:24);
            field.Glow.Opacity=field.Strength*(.56+.21*Math.Sin(phase+.6));
        }
        foreach(var core in cores)
            if(core.IsVisible)
                core.Opacity=Math.Min(1,(verifying?.76:working?.65:.56)+.16*breathing+.36*completion);
        for (int i = 0; i < waves.Count; i++)
        {
            var wave=waves[i];
            if(!wave.Subject.IsVisible)continue;
            double phase=angle*(.34+.065*(i%3))+wave.Phase;
            wave.Offset.X=Math.Sin(phase)*(ultra?105:56);
            wave.Offset.Y=i%3*6+Math.Cos(phase)*7;
            wave.Scale.ScaleY=.83+.22*Math.Sin(phase+.8);
            wave.Subject.Opacity=.66+.30*Math.Sin(phase+1.4);
        }
        for (int i = 0; i < orbits.Count; i++)
            orbits[i].Angle = (i == 0 ? -16 : i == 1 ? 56 : -49) + Math.Sin(angle*(verifying?.76:working?.56:.43)+i)*(ultra?20:12);
    }
}
