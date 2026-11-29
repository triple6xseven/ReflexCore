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
    static readonly Geometry Ribbon = ParseGeometry("M-10,29 C18,16 29,13 46,34 C63,58 76,53 90,29 C98,17 105,12 119,14 L119,22 C102,23 100,29 92,41 C76,67 60,70 43,48 C25,25 16,26 -10,35 Z");
    static readonly Geometry Strand = ParseGeometry("M-10,35 C16,26 25,25 43,48 C60,70 76,67 92,41 C100,29 102,23 119,22");
    static readonly Geometry Orbit = ParseGeometry("M2,36 C2,17 36,2 77,2 C118,2 152,17 152,36 C152,55 118,70 77,70 C36,70 2,55 2,36 Z");
    static readonly Geometry OrbitFace = ParseGeometry("F0 M2,36 C2,17 36,2 77,2 C118,2 152,17 152,36 C152,55 118,70 77,70 C36,70 2,55 2,36 Z M9,33 C9,17 42,6 79,6 C113,6 146,21 146,33 C146,43 111,54 75,55 C35,56 9,45 9,33 Z");
    static readonly Geometry CrestFace = ParseGeometry("M-10,29 C15,10 28,8 41,32 C51,53 60,58 73,28 C84,2 97,3 119,22 L119,24 C97,13 87,12 77,39 C64,72 53,71 39,49 C24,24 16,25 -10,34 Z");
    static readonly Geometry CrestStrand = ParseGeometry("M-10,34 C16,25 24,24 39,49 C53,71 64,72 77,39 C87,12 97,13 119,24");
    readonly DispatcherTimer timer = new(DispatcherPriority.Background);
    readonly Stopwatch clock = new();
    readonly List<(Grid Subject, TranslateTransform Offset, ScaleTransform Scale, double Phase)> waves = new();
    readonly List<(Ellipse Glow, TranslateTransform Offset, double Phase, double Strength)> fields = new();
    readonly List<Ellipse> cores = new();
    readonly List<(System.Windows.Shapes.Rectangle Sheet, TranslateTransform Drift, RotateTransform Turn, double Phase)> roomLights = new();

    internal Grid BackgroundField()
    {
        var field=new Grid { ClipToBounds=true,IsHitTestVisible=false };
        surfaces.Add(field);
        string[] layers={"LivingRoomEmerald","LivingRoomCyan","LivingRoomViolet"};
        for(int i=0;i<layers.Length;i++)
        {
            var drift=new TranslateTransform();
            var turn=new RotateTransform(i*7-7);
            var transform=new TransformGroup();
            transform.Children.Add(turn);
            transform.Children.Add(drift);
            var sheet=new System.Windows.Shapes.Rectangle {
                RenderTransform=transform,RenderTransformOrigin=new Point(.5,.5),
                Margin=new Thickness(-170,-135,-170,-135),Opacity=.62
            };
            sheet.SetResourceReference(Shape.FillProperty,layers[i]);
            field.Children.Add(sheet);
            roomLights.Add((sheet,drift,turn,i*2.1));
        }
        return field;
    }
    double verifiedAt = double.NegativeInfinity;
    bool working, verifying;
    const double EmblemWidth=386, EmblemHeight=213;
    static readonly (double Width,double Height,double Angle)[] OrbitLayout={
        (334,104,-12), (207,98,55), (215,96,-49)
    };
    readonly List<(Grid Layer,RotateTransform Rotation,double Angle)> orbits = new();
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

    internal Grid Waves(double opacity,bool stationary=false,bool crest=false)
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
                Margin=new Thickness(-42,-2,-42,0), IsHitTestVisible=false };
            if(!stationary)
            {
                group.CacheMode=new BitmapCache();
                waves.Add((group,movement,scale,i*1.65+waves.Count/3*.14));
            }
            else
            {
                movement.X = 11-i*16;
                movement.Y = i*15-7;
                scale.ScaleY = .76 + i*.13;
            }
            var fill = new Path { Data = crest?CrestFace:Ribbon, Stretch = Stretch.Fill, Opacity = .68 - .14*i };
            var line = new Path { Data = crest?CrestStrand:Strand, Stretch = Stretch.Fill, StrokeThickness = i == 0 ? 1.7 : .9, Opacity = .95 - .14*i };
            (i == 0 ? accents : i == 1 ? secondary : violet).Add(fill);
            (i == 0 ? accents : i == 1 ? secondary : violet).Add(line);
            group.Children.Add(fill);
            group.Children.Add(line);
            for(int j=0;j<6;j++)
            {
                var weave=new Path { Data=crest?CrestStrand:Strand,Stretch=Stretch.Fill,StrokeThickness=.65,
                    Opacity=.32-j*.035,Margin=new Thickness(0,j*2+2,0,0) };
                (i==0?accents:i==1?secondary:violet).Add(weave);
                group.Children.Add(weave);
            }
            surface.Children.Add(group);
        }
        return surface;
    }

    // The rail contours remain independent of pointer and navigation layout.
    internal Grid QuietCurrent()
    {
        var field=Waves(.82,true);
        field.OpacityMask=GradientMask();
        return field;
    }

    static LinearGradientBrush GradientMask()
    {
        var mask=new LinearGradientBrush { StartPoint=new Point(.5,0),EndPoint=new Point(.5,1) };
        mask.GradientStops.Add(new GradientStop(Colors.Transparent,0));
        mask.GradientStops.Add(new GradientStop(Colors.White,.20));
        mask.GradientStops.Add(new GradientStop(Colors.White,.75));
        mask.GradientStops.Add(new GradientStop(Colors.Transparent,1));
        mask.Freeze();
        return mask;
    }

    internal Grid Emblem()
    {
        var mark = new Grid { Width = EmblemWidth, Height = EmblemHeight, IsHitTestVisible = false, ClipToBounds = true };

        var core = new Ellipse { Width = 176, Height = 176, Opacity = .80 };
        core.SetResourceReference(Shape.FillProperty, "LivingHalo");
        mark.Children.Add(core);
        cores.Add(core);
        for (int i = 0; i < 3; i++)
        {
            var spec=OrbitLayout[i];
            var rotation=new RotateTransform(spec.Angle);
            var layer = new Grid{Width=spec.Width,Height=spec.Height,HorizontalAlignment=HorizontalAlignment.Center,
                VerticalAlignment=VerticalAlignment.Center,RenderTransformOrigin=new Point(.5,.5),RenderTransform=rotation,
                CacheMode=new BitmapCache()};
            orbits.Add((layer,rotation,spec.Angle));
            mark.Children.Add(layer);
            var palette=i==0?accents:i==1?secondary:violet;
            var glass = new Path { Data=OrbitFace, Stretch=Stretch.Fill, Opacity=i==0?1:.80 };
            palette.Add(glass);
            layer.Children.Add(glass);
            foreach(double spread in new[]{8d,4d})
            {
                var glow=new Path{Data=Orbit,Stretch=Stretch.Fill,StrokeThickness=spread,Opacity=spread==8?.10:.25};
                palette.Add(glow);
                layer.Children.Add(glow);
            }
            for(int strand=0;strand<5;strand++)
            {
                var ribbon = new Path { Data=Orbit, Margin=new Thickness(strand*6,strand*4,strand*6,strand*4),
                    Stretch=Stretch.Fill, StrokeThickness=.75, Opacity=.20-strand*.029 };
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

    static Brush RibbonBrush(Color color,bool edge)
    {
        var brush = new LinearGradientBrush { StartPoint = new(.02,.3), EndPoint = new(.95,.8) };
        brush.GradientStops.Add(new(Color.FromArgb(0,color.R,color.G,color.B), 0));
        brush.GradientStops.Add(new(Color.FromArgb(edge?(byte)220:(byte)135,color.R,color.G,color.B),.38));
        brush.GradientStops.Add(new(Color.FromArgb(edge?(byte)250:(byte)92,
            (byte)((color.R+255)/2),(byte)((color.G+255)/2),(byte)((color.B+255)/2)),.57));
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
            var gradient = RibbonBrush(color,false);
            var crest = RibbonBrush(color,true);
            var orbital=new LinearGradientBrush(Color.FromArgb(48,color.R,color.G,color.B),color,34);
            orbital.GradientStops.Add(new GradientStop(Color.FromArgb(23,color.R,color.G,color.B),.30));
            orbital.GradientStops.Add(new GradientStop(Color.FromArgb(180,color.R,color.G,color.B),.63));
            orbital.GradientStops.Add(new GradientStop(Color.FromArgb(246,
                (byte)((color.R+255)/2),(byte)((color.G+255)/2),(byte)((color.B+255)/2)),.81));
            orbital.Freeze();
            var glass=new LinearGradientBrush { StartPoint=new Point(0,.15),EndPoint=new Point(1,.89) };
            glass.GradientStops.Add(new GradientStop(Color.FromArgb(8,color.R,color.G,color.B),0));
            glass.GradientStops.Add(new GradientStop(Color.FromArgb(112,color.R,color.G,color.B),.30));
            glass.GradientStops.Add(new GradientStop(Color.FromArgb(16,color.R,color.G,color.B),.48));
            glass.GradientStops.Add(new GradientStop(Color.FromArgb(165,color.R,color.G,color.B),.81));
            glass.GradientStops.Add(new GradientStop(Color.FromArgb(25,color.R,color.G,color.B),1));
            glass.Freeze();
            foreach (var path in paths)
            {
                if (path.Data == Ribbon || path.Data==CrestFace) path.Fill = gradient;
                else if(path.Data==OrbitFace) path.Fill=glass;
                else path.Stroke = path.Data==Orbit?orbital:crest;
            }
        }
    }

    internal void Set(bool enabled, bool upper, bool hidden, bool staticOnly)
    {
        ultra = upper;
        if(staticOnly)verifiedAt=double.NegativeInfinity;
        foreach (var surface in surfaces)
            surface.Visibility = staticOnly ? Visibility.Hidden : Visibility.Visible;
        if (!enabled || hidden || staticOnly)
        {
            if (clock.IsRunning) elapsed += clock.Elapsed.TotalSeconds;
            clock.Reset();
            timer.Stop();
            return;
        }
        var interval = TimeSpan.FromMilliseconds(ultra ? 42 : 83);
        if (timer.Interval != interval) timer.Interval = interval;
        if (!timer.IsEnabled) { clock.Restart(); timer.Start(); }
    }

    internal static bool OrbitFits()
    {
        foreach(var orbit in OrbitLayout)
        {
            for(double turn=orbit.Angle-12;turn<=orbit.Angle+12;turn+=.25)
            {
                double angle=turn*Math.PI/180;
                double x=orbit.Width*Math.Cos(angle), y=orbit.Height*Math.Sin(angle);
                if(Math.Sqrt(x*x+y*y)+8>=EmblemWidth)return false;
                x=orbit.Width*Math.Sin(angle);y=orbit.Height*Math.Cos(angle);
                if(Math.Sqrt(x*x+y*y)+8>=EmblemHeight)return false;
            }
        }
        return true;
    }

    void Frame()
    {
        TickCount++;
        double activeTime=elapsed+clock.Elapsed.TotalSeconds;
        double angle=activeTime*(ultra?1:.65);
        double completion=Math.Max(0,1-(activeTime-verifiedAt)/1.45);
        double breathing=Math.Sin(angle*.41);
        foreach(var light in roomLights)
        {
            if(!light.Sheet.IsVisible)continue;
            double phase=angle*.28+light.Phase;
            light.Drift.X=Math.Sin(phase)*(ultra?145:90);
            light.Drift.Y=Math.Cos(phase*.87)*(ultra?95:62);
            light.Turn.Angle=Math.Sin(phase*.64)*6;
            light.Sheet.Opacity=.64+.25*Math.Sin(phase+.5);
        }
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
        for(int i=0;i<orbits.Count;i++)
        {
            var orbit=orbits[i];
            if(orbit.Layer.IsVisible)
            {
                orbit.Rotation.Angle=orbit.Angle+Math.Sin(angle*(verifying?.76:working?.56:.43)+i)*(ultra?12:8);
                orbit.Layer.Opacity=.87+.13*Math.Cos(angle*.29+i*2.3);
            }
        }
    }
}
