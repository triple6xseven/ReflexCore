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
