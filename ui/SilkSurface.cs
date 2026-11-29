using System;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Effects;

namespace ReflexCore.Studio;

// Only the decorative rectangle is an effect input. Text and controls are
// composed afterwards at native resolution. Constants are shared per profile.
sealed class SilkSurface : ShaderEffect
{
    internal static bool Supported => RenderCapability.IsPixelShaderVersionSupported(3, 0)
        && RenderOptions.ProcessRenderMode != System.Windows.Interop.RenderMode.SoftwareOnly;
    static DependencyProperty Constant(string name, Type type, object initial, int register) =>
        DependencyProperty.Register(name,type,typeof(SilkSurface),
            new UIPropertyMetadata(initial,PixelShaderConstantCallback(register)));

    internal static readonly DependencyProperty Phase = Constant("Phase",typeof(double),0d,0);
    internal static readonly DependencyProperty Profile = Constant("Profile",typeof(double),0d,1);
    internal static readonly DependencyProperty Accent = Constant("Accent",typeof(Color),Color.FromRgb(39,255,182),2);
    internal static readonly DependencyProperty Reflection = Constant("Reflection",typeof(Color),Color.FromRgb(71,205,255),3);
    internal static readonly DependencyProperty Intensity = Constant("Intensity",typeof(double),1.3d,4);

    static readonly System.Collections.Generic.Dictionary<string,PixelShader> programs=new();
    internal SilkSurface(string name,double profile)
    {
        if(!programs.TryGetValue(name,out var shader))
        {
            shader=new PixelShader { UriSource=new Uri("/ReflexCore.Studio;component/Shaders/"+name+".ps",UriKind.Relative) };
            shader.Freeze();
            programs.Add(name,shader);
        }
        PixelShader=shader;
        SetValue(Profile,profile);
        foreach(var property in new[]{Phase, Profile, Accent, Reflection, Intensity})UpdateShaderValue(property);
    }
}
