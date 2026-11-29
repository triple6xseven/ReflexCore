using System;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Interop;
using System.Windows.Media;
using System.Runtime.InteropServices;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr hwnd,int index);
    [DllImport("user32.dll")] static extern int SetWindowLong(IntPtr hwnd,int index,int value);

    void AllowOrbitOverflow(Viewbox anchor, FrameworkElement emblem)
    {
        var face=new Border {IsHitTestVisible=false,Background=new VisualBrush(emblem){Stretch=Stretch.Fill}};
        var popup=new Popup {Child=face,PlacementTarget=anchor,Placement=PlacementMode.Relative,
            AllowsTransparency=true,StaysOpen=true,IsHitTestVisible=false,Focusable=false};
        popup.Opened+=(_,_)=>{
            if(PresentationSource.FromVisual(face) is HwndSource source)
                SetWindowLong(source.Handle,-20,GetWindowLong(source.Handle,-20)|0x20|0x08000000);
        };
        void Refresh()
        {
            if(!IsActive || !anchor.IsVisible || WindowState==WindowState.Minimized || !DecorativeActive ||
                PresentationSource.FromVisual(emblem)==null){popup.IsOpen=false;return;}
            var shape=emblem.TransformToAncestor(this).TransformBounds(new Rect(emblem.RenderSize));
            var window=new Rect(RenderSize);
            if(shape.IsEmpty || window.Contains(shape) || !window.IntersectsWith(shape)){popup.IsOpen=false;return;}
            var visible=Rect.Intersect(window,shape);
            visible.Offset(-shape.X,-shape.Y);
            face.Width=shape.Width;face.Height=shape.Height;
            face.Clip=new CombinedGeometry(GeometryCombineMode.Exclude,new RectangleGeometry(new Rect(shape.Size)),new RectangleGeometry(visible));
            var origin=anchor.TranslatePoint(new Point(),this);
            popup.HorizontalOffset=shape.X-origin.X;popup.VerticalOffset=shape.Y-origin.Y;
            popup.IsOpen=true;
        }
        overview.ScrollChanged+=(_,_)=>Refresh();
        anchor.SizeChanged+=(_,_)=>Refresh();
        anchor.IsVisibleChanged+=(_,_)=>Refresh();
        LocationChanged+=(_,_)=>Refresh();
        StateChanged+=(_,_)=>Refresh();
        Activated+=(_,_)=>Refresh();
        Deactivated+=(_,_)=>popup.IsOpen=false;
        Closed+=(_,_)=>popup.IsOpen=false;
    }
}
