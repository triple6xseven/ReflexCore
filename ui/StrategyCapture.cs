using ReflexCore.Studio;

namespace ReflexCore.Vision;

public sealed partial class VisionFrameSession
{
    // Only the dedicated, single-action Reload worker uses this adapter.
    // Its older API requests a 960-wide image even for tiny dialog text.
    static partial void ConfigureCaptureWidth(ref int width)
    {
        if (width == StrategyGeometry.Columns && StrategyMenuContrast.ForReload)
            width = StrategyViewport.DialogLimit;
    }
}
