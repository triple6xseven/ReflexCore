using System;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Shell;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    const int DwmSystemBackdropType=38;
    const int DwmImmersiveDarkMode=20;
    const int BackdropNone=1;
    const int BackdropTransientWindow=3;
    WindowChrome previousBackdropChrome;
    bool? lastBackdropTheme;
    bool backdropEnabled;
    bool previousHosted;

    [DllImport("dwmapi.dll")]
    static extern int DwmSetWindowAttribute(IntPtr window,int attribute,ref int value,int size);

    [StructLayout(LayoutKind.Sequential)]
    struct GlassMargins
    {
        public int Left, Right, Top, Bottom;
    }

    [DllImport("dwmapi.dll")]
    static extern int DwmExtendFrameIntoClientArea(IntPtr window,ref GlassMargins margins);

    void ApplyBackdrop()
    {
        if(current==null)return;
        var source=PresentationSource.FromVisual(this) as HwndSource;
        var chrome=WindowChrome.GetWindowChrome(this);
        bool hosted=native.Visibility==Visibility.Visible;
        bool desired=source!=null && chrome!=null &&
            backdropAmount>0 && motionPreset!=2 && !SystemParameters.HighContrast;
        if(source!=null && lastBackdropTheme!=current.Dark)
        {
            int darkMode=current.Dark?1:0;
            DwmSetWindowAttribute(source.Handle,DwmImmersiveDarkMode,ref darkMode,sizeof(int));
            lastBackdropTheme=current.Dark;
        }
        if(source!=null && (desired!=backdropEnabled || desired && (chrome!=previousBackdropChrome || hosted!=previousHosted)))
        {
            int kind=desired?BackdropTransientWindow:BackdropNone;
            // The supported DWM attribute returns a failure HRESULT on older Windows releases.
            backdropEnabled=DwmSetWindowAttribute(source.Handle,DwmSystemBackdropType,ref kind,sizeof(int))>=0 && desired;
            if(previousBackdropChrome!=null && previousBackdropChrome!=chrome)
                previousBackdropChrome.GlassFrameThickness=new Thickness(0);
            if(chrome!=null)chrome.GlassFrameThickness=backdropEnabled
                ? hosted ? new Thickness(0,captionFrame.Height,0,0) : new Thickness(-1)
                : new Thickness(0);
            previousHosted=hosted;
            if(!backdropEnabled)
            {
                var margins=new GlassMargins();
                DwmExtendFrameIntoClientArea(source.Handle,ref margins);
            }
            previousBackdropChrome=chrome;
        }
        if(source?.CompositionTarget!=null)
            source.CompositionTarget.BackgroundColor=backdropEnabled?Colors.Transparent:
                SystemParameters.HighContrast?SystemColors.WindowColor:Col(current.Bg);
        var dark=Col(current.Bg);
        if(SystemParameters.HighContrast)
        {
            Background=background.Background=SystemColors.WindowBrush;
            body.Background=hosted?SystemColors.WindowBrush:null;
            return;
        }
        body.Background=hosted?Fill(dark):null;
        Background=backdropEnabled?Brushes.Transparent:Fill(dark);
        var alpha=backdropEnabled?(int)(255*(1-backdropAmount)):255;
        var blue=Blend(dark,Col(current.Accent2),.027);
        background.Background=Gradient(Alpha(dark,alpha),Alpha(blue,alpha));
        if(current.ControlKind!=1 && current.ControlKind!=2)
        {
            int headerAlpha=backdropEnabled?(int)(255*(1-backdropAmount*.77)):255;
            Resources["HeaderSurface"]=Gradient(Alpha(Blend(dark,Col(current.Accent),.025),headerAlpha),
                Alpha(Blend(dark,Col(current.Accent2),.075),headerAlpha));
        }
    }
}
