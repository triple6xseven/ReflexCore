using System;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media;
using System.Windows.Media.Animation;

namespace ReflexCore.Studio;

internal sealed class Sw : ToggleButton
{
    public bool On => IsChecked==true;
    public event Action<bool> Changed;
    bool synchronizing;
    internal Sw(bool on)
    {
        IsChecked=on;
        SetResourceReference(StyleProperty,"LivingToggle");
    }
    public void Put(bool value)
    {
        if(On==value)return;
        synchronizing=true;
        try{IsChecked=value;}
        finally{synchronizing=false;}
    }

    protected override void OnChecked(RoutedEventArgs e)
    {
        base.OnChecked(e);
        if(!synchronizing)Changed?.Invoke(true);
    }

    protected override void OnUnchecked(RoutedEventArgs e)
    {
        base.OnUnchecked(e);
        if(!synchronizing)Changed?.Invoke(false);
    }
}

public sealed class SwitchThumb : Border
{
    public static readonly DependencyProperty InteractiveMotionProperty=DependencyProperty.RegisterAttached(
        "InteractiveMotion",typeof(bool),typeof(SwitchThumb),new PropertyMetadata(false));
    public static bool GetInteractiveMotion(DependencyObject target)=>(bool)target.GetValue(InteractiveMotionProperty);
    public static void SetInteractiveMotion(DependencyObject target,bool value)=>target.SetValue(InteractiveMotionProperty,value);
    public static readonly DependencyProperty IsOnProperty=DependencyProperty.Register(nameof(IsOn),typeof(bool),typeof(SwitchThumb),
        new PropertyMetadata(false,Changed));
    public static readonly DependencyProperty MotionProperty=DependencyProperty.Register(nameof(Motion),typeof(bool),typeof(SwitchThumb),
        new PropertyMetadata(false,Changed));
    readonly TranslateTransform offset=new();
    public bool IsOn { get=>(bool)GetValue(IsOnProperty); set=>SetValue(IsOnProperty,value); }
    public bool Motion { get=>(bool)GetValue(MotionProperty); set=>SetValue(MotionProperty,value); }

    public SwitchThumb()
    {
        RenderTransform=offset;
        Unloaded+=(_,_)=>Move(false);
    }

    static void Changed(DependencyObject sender,DependencyPropertyChangedEventArgs args)
    {
        var part=(SwitchThumb)sender;
        part.Move(args.Property==IsOnProperty && part.Motion && part.IsVisible);
    }

    void Move(bool animate)
    {
        var start=offset.X;
        var end=IsOn?17:0;
        offset.BeginAnimation(TranslateTransform.XProperty,null);
        offset.X=end;
        if(animate && Math.Abs(start-end)>.1)
            offset.BeginAnimation(TranslateTransform.XProperty,new DoubleAnimation(start,end,TimeSpan.FromMilliseconds(140)){
                EasingFunction=new QuadraticEase{EasingMode=EasingMode.EaseOut},FillBehavior=FillBehavior.Stop
            });
    }
}