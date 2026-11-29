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
    // Each filament follows the same swell. The two waist points keep the
    // reflected colours together while the edges of the sheet fan out.
    static Geometry Wave(double t,bool crest,bool face)
    {
        Point P(double x,double y,double spread)=>new Point(x,y+t*(6+Math.Abs(spread)*.65));
        var shape=new StreamGeometry();
        using(var g=shape.Open())
        {
            void Sweep(double edge,bool reverse)
            {
                t=edge;
                Point a=P(-14,crest?18:51,2), b=P(15,crest?4:64,28), c=P(28,crest?66:60,-11);
                Point d=P(54,crest?50:38,1), e=P(78,crest?56:10,34), f=P(83,crest?4:19,-13), h=P(121,crest?20:42,1);
                if(!reverse)
                {
                    g.BeginFigure(a,face,face);
                    g.BezierTo(b,c,d,true,true);
                    g.BezierTo(e,f,h,true,true);
                }
                else {g.LineTo(h,true,true);g.BezierTo(f,e,d,true,true);g.BezierTo(c,b,a,true,true);}
            }
            Sweep(t,false);
            if(face)Sweep(1,true);
        }
        shape.Freeze();
        return shape;
    }
    readonly List<(FrameworkElement Host, SilkSurface Effect, string Material)> silk = new();
    bool subscribed;
    double lastFrame=-1;
    internal double Speed=1, SilkIntensity=1.35;
    internal bool Flow=true, Aurora=true;
    Color accentTone=Colors.MediumSpringGreen, reflectTone=Colors.DeepSkyBlue;

    Grid ShaderPanel(string shader,double profile)
    {
        var host=new Grid {IsHitTestVisible=false,ClipToBounds=true};
        var effect=new SilkSurface(shader,profile);
        effect.SetValue(SilkSurface.Accent,accentTone);
        effect.SetValue(SilkSurface.Reflection,reflectTone);
        effect.SetValue(SilkSurface.Intensity,SilkIntensity);
        host.Children.Add(new Rectangle {Fill=Brushes.White,Effect=effect});
        silk.Add((host,effect,shader));
        return host;
    }

    internal void UpdateSilk()
    {
        foreach(var sheet in silk)
        {
            sheet.Effect.SetValue(SilkSurface.Intensity,SilkIntensity);
            if(sheet.Material=="Aurora")sheet.Host.Visibility=Aurora?Visibility.Visible:Visibility.Collapsed;
        }
        foreach(var light in roomLights)light.Sheet.Visibility=Aurora?Visibility.Visible:Visibility.Collapsed;
    }
    readonly Stopwatch clock = new();
    readonly List<(Grid Subject, TranslateTransform Offset, ScaleTransform Scale, double Phase)> waves = new();
    readonly List<(Ellipse Glow, TranslateTransform Offset, double Phase, double Strength)> fields = new();
    readonly List<Ellipse> cores = new();
    readonly List<(System.Windows.Shapes.Rectangle Sheet, TranslateTransform Drift, RotateTransform Turn, double Phase)> roomLights = new();

    internal Grid BackgroundField()
    {
        var field=new Grid { ClipToBounds=true,IsHitTestVisible=false };
        surfaces.Add(field);
        if(SilkSurface.Supported)
        {
            var room=ShaderPanel("Aurora",3);
            room.CacheMode=new BitmapCache(.25);
            field.Children.Add(room);
            return field;
        }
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
                HorizontalAlignment=i==0?HorizontalAlignment.Left:HorizontalAlignment.Right,
                VerticalAlignment=i==1?VerticalAlignment.Bottom:VerticalAlignment.Top,
                Opacity=.62, CacheMode=new BitmapCache(.25)
            };
            bool broad=i==0;
            field.SizeChanged+=(_,e)=>{
                sheet.Width=e.NewSize.Width*(broad?.88:.74);
                sheet.Height=e.NewSize.Height*(broad?.98:.85);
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
        (356,132,-8), (216,148,45), (218,150,-45)
    };
    readonly List<(Grid Layer,RotateTransform Rotation,double Angle)> orbits = new();
    readonly List<(Image Image,int Plane,bool Front)> orbitFaces = new();
    readonly List<Path> accents = new();
    readonly List<Path> secondary = new();
    readonly List<Path> violet = new();
    readonly List<System.Windows.Controls.Panel> surfaces = new();
    double elapsed, nextRoomFrame;
    bool ultra;
    internal int TickCount { get; private set; }
    internal bool Running => subscribed;

    void OnRendering(object sender,EventArgs args)
    {
        double now=((RenderingEventArgs)args).RenderingTime.TotalSeconds;
        if(now==lastFrame || !ultra && now-lastFrame<.040)return;
        lastFrame=now;
        Frame();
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
            var glow=new Ellipse { RenderTransform=drift, CacheMode=new BitmapCache(.35), Opacity=strength*(i==0?.62:.46) };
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

    internal Grid Waves(double opacity,bool stationary=false,bool crest=false,double profile=1)
    {
        if(SilkSurface.Supported && !stationary)
        {
            var sheet=ShaderPanel("Silk",crest?0:profile);
            sheet.Opacity=opacity;
            surfaces.Add(sheet);
            return sheet;
        }
        var surface = new Grid { IsHitTestVisible = false, ClipToBounds = true, Opacity = opacity };
        surfaces.Add(surface);
        var movement = new TranslateTransform();
        var scale = new ScaleTransform(1,1);
        var transform = new TransformGroup();
        transform.Children.Add(scale);
        transform.Children.Add(movement);
        var group = new Grid { RenderTransform=transform, RenderTransformOrigin=new Point(.5,.55),
            Margin=new Thickness(-42,-2,-42,0), IsHitTestVisible=false };
        if(!stationary)
        {
            group.CacheMode=new BitmapCache();
            waves.Add((group,movement,scale,waves.Count*.21));
        }
        else
        {
            movement.X = 11;
            movement.Y = -7;
            scale.ScaleY = .76;
        }
        // Use one coordinate space for the face and its filaments. Stretching
        // the bounds of each individual curve independently separates the edges.
        var fabric = new Canvas { Width=129, Height=74 };
        group.Children.Add(new Viewbox { Child=fabric, Stretch=Stretch.Fill });
        fabric.RenderTransform=new TranslateTransform(10,0);
        var fill=new Path {Data=Wave(-1,crest,true),Tag="sheet",Opacity=.77};
        accents.Add(fill);
        fabric.Children.Add(fill);
        for(int strand=0;strand<=26;strand++)
        {
            double t=strand/13d-1;
            var weave=new Path {Data=Wave(t,crest,false),StrokeThickness=strand==26?.55:.23,
                Opacity=.40+.56*Math.Pow(Math.Abs(t),3)};
            (strand<12?accents:strand<23?secondary:violet).Add(weave);
            fabric.Children.Add(weave);
        }
        surface.Children.Add(group);
        return surface;
    }

    // The rail contours remain independent of pointer and navigation layout.
    internal Grid QuietCurrent()
    {
        var field=Waves(.87,profile:2);
        if(!SilkSurface.Supported)field.OpacityMask=GradientMask();
        return field;
    }

    internal static LinearGradientBrush GradientMask()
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

        var core = new Ellipse { Width = 270, Height = 170, Opacity = .80 };
        core.SetResourceReference(Shape.FillProperty, "LivingHalo");
        mark.Children.Add(core);
        cores.Add(core);
        if(SilkSurface.Supported)
        {
            mark.Children.Add(ShaderPanel("Orbit",0));
            return mark;
        }
        for (int plane=0; plane<OrbitLayout.Length; ++plane)
        {
            var spec=OrbitLayout[plane];
            var turn=new RotateTransform(spec.Angle);
            for (int face=0; face<2; ++face)
            {
                var layer=new Grid { Width=spec.Width, Height=spec.Height, RenderTransform=turn,
                    RenderTransformOrigin=new Point(.5,.5), CacheMode=new BitmapCache(1.25) };
                var image=new Image { Stretch=Stretch.Fill, IsHitTestVisible=false };
                layer.Children.Add(image);
                Panel.SetZIndex(layer, face==0 ? -2 : 2);
                mark.Children.Add(layer);
                orbitFaces.Add((image,plane,face==1));
                if(face==1)
                {
                    orbits.Add((layer,turn,spec.Angle));
                    var glint=new Ellipse {Width=46,Height=30,HorizontalAlignment=HorizontalAlignment.Center,
                        VerticalAlignment=VerticalAlignment.Center,RenderTransform=new TranslateTransform(spec.Width*.34,spec.Height*.23)};
                    glint.SetResourceReference(Shape.FillProperty,plane==0?"EmeraldGlint":"CyanGlint");
                    layer.Children.Add(glint);
                }
            }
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
        brush.GradientStops.Add(new(Color.FromArgb(edge?(byte)245:(byte)165,color.R,color.G,color.B),.61));
        brush.GradientStops.Add(new(Color.FromArgb(edge?(byte)40:(byte)12,color.R,color.G,color.B),.74));
        brush.GradientStops.Add(new(Color.FromArgb(0,color.R,color.G,color.B), 1));
        brush.Freeze();
        return brush;
    }

    internal void Palette(Color accent, Color cyan, Color purple)
    {
        accentTone=accent;
        reflectTone=cyan;
        foreach(var sheet in silk)
        {
            sheet.Effect.SetValue(SilkSurface.Accent,accent);
            sheet.Effect.SetValue(SilkSurface.Reflection,cyan);
        }
        var hues = new[] {accent, cyan, purple};
        foreach(var face in orbitFaces)
            face.Image.Source=OrbitalRibbon.Draw(hues[face.Plane], face.Plane==2 ? cyan : Colors.LightCyan, face.Front);
        Apply(accent, accents);
        Apply(cyan, secondary);
        Apply(purple, violet);

        static void Apply(Color color, List<Path> paths)
        {
            var gradient = RibbonBrush(color,false);
            var crest = RibbonBrush(color,true);
            foreach (var path in paths)
            {
                if (Equals(path.Tag,"sheet")) path.Fill = gradient;
                else path.Stroke = crest;
            }
        }
    }

    internal void Set(bool enabled, bool upper, bool hidden, bool staticOnly)
    {
        ultra = upper;
        if(staticOnly)verifiedAt=double.NegativeInfinity;
        foreach(var layer in silk)if(layer.Material=="Orbit")layer.Host.Visibility=SystemParameters.HighContrast?Visibility.Hidden:Visibility.Visible;
        foreach (var surface in surfaces)
            surface.Visibility = staticOnly ? Visibility.Hidden : Visibility.Visible;
        if (!enabled || hidden || staticOnly)
        {
            if (clock.IsRunning) elapsed += clock.Elapsed.TotalSeconds;
            clock.Reset();
            if(subscribed)CompositionTarget.Rendering-=OnRendering;
            subscribed=false;
            return;
        }
        if(!subscribed)
        {
            clock.Restart();
            lastFrame=-1;
            CompositionTarget.Rendering+=OnRendering;
            subscribed=true;
        }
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
        double angle=activeTime*Speed;
        object phaseValue=angle;
        foreach(var sheet in silk)
            if(sheet.Host.IsVisible && (sheet.Material!="Silk" || Flow))sheet.Effect.SetValue(SilkSurface.Phase,phaseValue);
        double completion=Math.Max(0,1-(activeTime-verifiedAt)/1.45);
        double breathing=Math.Sin(angle*.41);
        if(Aurora && activeTime>=nextRoomFrame)
        {
            nextRoomFrame=activeTime+.12;
            foreach(var light in roomLights)
            {
                if(!light.Sheet.IsVisible)continue;
                double phase=angle*.28+light.Phase;
                light.Drift.X=Math.Sin(phase)*(ultra?145:90);
                light.Drift.Y=Math.Cos(phase*.87)*(ultra?95:62);
                light.Turn.Angle=Math.Sin(phase*.64)*6;
                light.Sheet.Opacity=.64+.25*Math.Sin(phase+.5);
            }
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
            if(!Flow || !wave.Subject.IsVisible)continue;
            double phase=angle*(.34+.065*(i%3))+wave.Phase;
            wave.Offset.X=Math.Sin(phase)*(ultra?28:18);
            wave.Offset.Y=Math.Cos(phase)*4;
            wave.Scale.ScaleY=.83+.22*Math.Sin(phase+.8);
            wave.Subject.Opacity=.89+.11*Math.Sin(phase+1.4);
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
