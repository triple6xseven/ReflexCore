using System.Windows;
using System.Windows.Controls;
using System.Windows.Documents;

namespace ReflexCore.Studio;

public static class StudioText
{
    public static readonly DependencyProperty ScaleProperty=DependencyProperty.RegisterAttached(
        "Scale",typeof(double),typeof(StudioText),new FrameworkPropertyMetadata(1d,
            FrameworkPropertyMetadataOptions.Inherits,Resize));
    public static readonly DependencyProperty BaseSizeProperty=DependencyProperty.RegisterAttached(
        "BaseSize",typeof(double),typeof(StudioText),new PropertyMetadata(0d,Resize));

    public static double GetScale(DependencyObject element)=>(double)element.GetValue(ScaleProperty);
    public static void SetScale(DependencyObject element,double value)=>element.SetValue(ScaleProperty,value);
    public static double GetBaseSize(DependencyObject element)=>(double)element.GetValue(BaseSizeProperty);
    public static void SetBaseSize(DependencyObject element,double value)=>element.SetValue(BaseSizeProperty,value);

    static void Resize(DependencyObject element,DependencyPropertyChangedEventArgs args)
    {
        double size=GetBaseSize(element);
        if(size>0)element.SetCurrentValue(TextElement.FontSizeProperty,size*GetScale(element));
    }
}