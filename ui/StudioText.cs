using System;
using System.Globalization;
using System.Windows;
using System.Windows.Data;
using System.Windows.Documents;

namespace ReflexCore.Studio;

public static class StudioText
{
    public static readonly DependencyProperty ScaleProperty=DependencyProperty.RegisterAttached(
        "Scale",typeof(double),typeof(StudioText),new FrameworkPropertyMetadata(1d,FrameworkPropertyMetadataOptions.Inherits));
    public static readonly DependencyProperty BaseSizeProperty=DependencyProperty.RegisterAttached(
        "BaseSize",typeof(double),typeof(StudioText),new PropertyMetadata(0d,BindSize));

    public static double GetScale(DependencyObject element)=>(double)element.GetValue(ScaleProperty);
    public static void SetScale(DependencyObject element,double value)=>element.SetValue(ScaleProperty,value);
    public static double GetBaseSize(DependencyObject element)=>(double)element.GetValue(BaseSizeProperty);
    public static void SetBaseSize(DependencyObject element,double value)=>element.SetValue(BaseSizeProperty,value);

    static void BindSize(DependencyObject element,DependencyPropertyChangedEventArgs args)
    {
        var source=new RelativeSource(RelativeSourceMode.Self);
        var binding=new MultiBinding{Converter=ScaleText.Instance,Mode=BindingMode.OneWay};
        binding.Bindings.Add(new Binding{RelativeSource=source,Path=new PropertyPath("(0)",BaseSizeProperty)});
        binding.Bindings.Add(new Binding{RelativeSource=source,Path=new PropertyPath("(0)",ScaleProperty)});
        BindingOperations.SetBinding(element,TextElement.FontSizeProperty,binding);
    }

    sealed class ScaleText : IMultiValueConverter
    {
        internal static readonly ScaleText Instance=new();
        public object Convert(object[] values,Type type,object parameter,CultureInfo culture)=>
            values.Length==2 && values[0] is double size && size>0 && values[1] is double scale ? size*scale : DependencyProperty.UnsetValue;
        public object[] ConvertBack(object value,Type[] types,object parameter,CultureInfo culture)=>throw new NotSupportedException();
    }
}