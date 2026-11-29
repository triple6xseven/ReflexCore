using System;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;

namespace ReflexCore.Studio;

public static class GlassMaterial
{
    public static readonly DependencyProperty RadiusProperty=DependencyProperty.RegisterAttached(
        "Radius",typeof(CornerRadius),typeof(GlassMaterial),new PropertyMetadata(new CornerRadius(11)));
    public static void SetRadius(DependencyObject element,CornerRadius value)=>element.SetValue(RadiusProperty,value);
    public static CornerRadius GetRadius(DependencyObject element)=>(CornerRadius)element.GetValue(RadiusProperty);

    public static readonly DependencyProperty IlluminationProperty=DependencyProperty.RegisterAttached(
        "Illumination",typeof(double),typeof(GlassMaterial),new PropertyMetadata(0d));
    public static void SetIllumination(DependencyObject element,double value)=>element.SetValue(IlluminationProperty,value);
    public static double GetIllumination(DependencyObject element)=>(double)element.GetValue(IlluminationProperty);

    public static readonly DependencyProperty EdgeEffectProperty = DependencyProperty.RegisterAttached(
        "EdgeEffect", typeof(System.Windows.Media.Effects.Effect), typeof(GlassMaterial));
    public static void SetEdgeEffect(DependencyObject element, System.Windows.Media.Effects.Effect value) =>
        element.SetValue(EdgeEffectProperty, value);
    public static System.Windows.Media.Effects.Effect GetEdgeEffect(DependencyObject element) =>
        (System.Windows.Media.Effects.Effect)element.GetValue(EdgeEffectProperty);

    // Only a hovered glass face allocates a per-control brush. The idle face
    // resumes the shared theme resource when the pointer leaves.
    public static readonly DependencyProperty FollowPointerProperty=DependencyProperty.RegisterAttached(
        "FollowPointer",typeof(bool),typeof(GlassMaterial),new PropertyMetadata(false,FollowChanged));
    public static void SetFollowPointer(DependencyObject element,bool value)=>element.SetValue(FollowPointerProperty,value);
    public static bool GetFollowPointer(DependencyObject element)=>(bool)element.GetValue(FollowPointerProperty);
    static void FollowChanged(DependencyObject obj,DependencyPropertyChangedEventArgs args)
    {
        if(obj is not Border face)return;
        face.Loaded-=Attach;
        face.Unloaded-=Detach;
        if((bool)args.NewValue)
        {
            face.Loaded+=Attach;face.Unloaded+=Detach;
            if(face.IsLoaded)Attach(face,null);
        }
        else Detach(face,null);
    }
    static void Attach(object sender,RoutedEventArgs args)
    {
        var face=(Border)sender;
        if(face.TemplatedParent is not Button owner)return;
        owner.MouseMove-=Reflect;
        owner.MouseMove+=Reflect;
        owner.MouseLeave-=Restore;
        owner.MouseLeave+=Restore;
    }
    static void Detach(object sender,RoutedEventArgs args)
    {
        var face=(Border)sender;
        if(face.TemplatedParent is Button owner)
        {
            owner.MouseMove-=Reflect;
            owner.MouseLeave-=Restore;
        }
        face.SetResourceReference(Border.BackgroundProperty,"GlassHighlight");
    }
    static void Reflect(object sender,System.Windows.Input.MouseEventArgs args)
    {
        var owner=(Button)sender;
        if(owner.Template.FindName("Light",owner) is not Border face || face.ActualWidth<=0 || face.ActualHeight<=0)return;
        if(face.Background is not RadialGradientBrush brush)return;
        if(brush.IsFrozen){brush=brush.Clone();face.Background=brush;}
        var point=args.GetPosition(face);
        brush.Center=brush.GradientOrigin=new Point(point.X/face.ActualWidth,point.Y/face.ActualHeight);
    }
    static void Restore(object sender,System.Windows.Input.MouseEventArgs args)
    {
        var owner=(Button)sender;
        if(owner.Template.FindName("Light",owner) is Border face)face.SetResourceReference(Border.BackgroundProperty,"GlassHighlight");
    }

    internal static Border Layer(string brush,double opacity=1)
    {
        var layer=new Border{Opacity=opacity,IsHitTestVisible=false};
        layer.SetResourceReference(Border.BackgroundProperty,brush);
        return layer;
    }

    internal static void Clip(FrameworkElement element,double radius)
    {
        var clip=new RectangleGeometry{RadiusX=radius,RadiusY=radius};
        element.Clip=clip;
        element.SizeChanged+=(_,e)=>clip.Rect=new Rect(e.NewSize);
    }
}
