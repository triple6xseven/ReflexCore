using System;
using System.IO;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Effects;

namespace ReflexCore.Studio;

// The caption ribbon sits below the controls. It has no window or animation clock.
sealed class SilkSurface : ShaderEffect
{
    internal static bool Supported => RenderCapability.IsPixelShaderVersionSupported(3, 0)
        && RenderOptions.ProcessRenderMode != System.Windows.Interop.RenderMode.SoftwareOnly;

    static DependencyProperty Constant(string name, object value, int register) =>
        DependencyProperty.Register(name, value.GetType(), typeof(SilkSurface),
            new UIPropertyMetadata(value, PixelShaderConstantCallback(register)));

    internal static readonly DependencyProperty Phase = Constant("Phase", 0d, 0);
    static readonly DependencyProperty Profile = Constant("Profile", 0d, 1);
    internal static readonly DependencyProperty Accent = Constant("Accent", Colors.MediumSpringGreen, 2);
    internal static readonly DependencyProperty Reflection = Constant("Reflection", Colors.DeepSkyBlue, 3);
    static readonly DependencyProperty Intensity = Constant("Intensity", 1.3d, 4);

    public SilkSurface()
    {
        using var stream = typeof(SilkSurface).Assembly.GetManifestResourceStream("Studio.Silk.ps")
            ?? throw new InvalidDataException("Missing caption shader.");
        var shader = new PixelShader();
        shader.SetStreamSource(stream);
        shader.Freeze();
        PixelShader = shader;
        foreach (var property in new[] { Phase, Profile, Accent, Reflection, Intensity })
            UpdateShaderValue(property);
    }
}
