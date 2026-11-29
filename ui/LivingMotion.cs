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
    readonly List<TranslateTransform> waves = new();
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

    internal Grid Waves(double opacity)
    {
        var surface = new Grid { IsHitTestVisible = false, ClipToBounds = true, Opacity = opacity };
        surfaces.Add(surface);
        for (int i = 0; i < 3; i++)
        {
            var movement = new TranslateTransform(0, i * 5);
            waves.Add(movement);
            var group = new Grid { RenderTransform = movement, Margin = new Thickness(-22, 0, -22, 0), IsHitTestVisible = false };
            var fill = new Path { Data = Ribbon, Stretch = Stretch.Fill, Opacity = 0.46 - 0.10*i };
            var line = new Path { Data = Strand, Stretch = Stretch.Fill, StrokeThickness = i == 0 ? 1.05 : .55, Opacity = .52 - .10*i };
            (i == 0 ? accents : i == 1 ? secondary : violet).Add(fill);
            (i == 0 ? accents : i == 1 ? secondary : violet).Add(line);
            group.Children.Add(fill);
            group.Children.Add(line);
            surface.Children.Add(group);
        }
        return surface;
    }

    internal Grid Emblem()
    {
        var mark = new Grid { Width = 238, Height = 166, IsHitTestVisible = false, ClipToBounds = true };
        surfaces.Add(mark);
        var core = new Ellipse { Width = 132, Height = 132, Opacity = .64 };
        core.SetResourceReference(Shape.FillProperty, "LivingHalo");
        mark.Children.Add(core);
        for (int i = 0; i < 3; i++)
        {
            var rotation = new RotateTransform(new[] { -16d, 56d, -49d }[i]);
            orbits.Add(rotation);
            var ring = new Path
            {
                Data = Orbit, Width = 192 - i*13, Height = 70 + i*5, Stretch = Stretch.Fill, StrokeThickness = i == 0 ? 1.5 : 1.0,
                Opacity = i == 0 ? .85 : .56, HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Center, RenderTransformOrigin = new Point(.5,.5), RenderTransform = rotation
            };
            (i == 0 ? accents : i == 1 ? secondary : violet).Add(ring);
            mark.Children.Add(ring);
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
            foreach (var path in paths)
            {
                if (path.Data == Ribbon) path.Fill = gradient;
                else path.Stroke = gradient;
            }
        }
    }

    internal void Set(bool enabled, bool upper, bool hidden, bool highContrast)
    {
        ultra = upper;
        foreach (var surface in surfaces)
            surface.Visibility = highContrast ? Visibility.Hidden : Visibility.Visible;
        if (!enabled || hidden || highContrast)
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
        double angle = (elapsed + clock.Elapsed.TotalSeconds) * (ultra ? 1 : .65);
        for (int i = 0; i < waves.Count; i++)
        {
            double offset = angle * (.35 + .035 * (i % 3)) + (i % 3) * 1.3;
            waves[i].X = Math.Sin(offset) * (ultra ? 20 : 11);
            waves[i].Y = i % 3 * 5 + Math.Sin(offset + .7) * 5;
        }
        for (int i = 0; i < orbits.Count; i++)
            orbits[i].Angle = (i == 0 ? -16 : i == 1 ? 56 : -49) + Math.Sin(angle * .43 + i) * (ultra ? 17 : 8);
    }
}
