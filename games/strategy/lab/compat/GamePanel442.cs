// The 442 reader owns its VisionFrameInfo and capture identity. Preserve
// them for OCR. Only word positions, the field and the click projection need
// the extra upper-left guest measurement.
public sealed class GamePanel442
{
    readonly ReflexCore.Studio.StrategyViewport native;
    readonly ReflexCore.Studio.StrategyGeometry field;
    public int Width { get { return field.Width; } }
    public int Height { get { return field.Height; } }
    public bool Padded { get { return field.Padded; } }
    public bool TextPadded { get { return native.Padded; } }

    GamePanel442(ReflexCore.Studio.StrategyViewport native, ReflexCore.Studio.StrategyGeometry field)
    {
        this.native = native;
        this.field = field;
    }

    public static GamePanel442 Resolve(byte[] pixels, int w, int h, GamePanel442 prior)
    {
        var native = ReflexCore.Studio.StrategyViewport.Resolve(pixels, w, h, prior == null ? null : prior.native);
        if (native == null) return null;
        var field = ReflexCore.Studio.StrategyGeometry.Resolve(pixels, w, h, prior == null ? null : prior.field);
        if (field == null || native.Left != field.Left || native.Top != field.Top ||
            native.Width < field.Width || native.Height < field.Height) return null;
        if (prior != null && prior.field == field && prior.native == native) return prior;
        return new GamePanel442(native, field);
    }

    public void Normalize(byte[] pixels, byte[] output)
    {
        field.Normalize(pixels, output);
    }

    public ReflexCore.Vision.VisionFrameInfo CropForText(ReflexCore.Vision.VisionFrameInfo frame, byte[] pixels, ref byte[] buffer)
    {
        return native.CropForText(frame, pixels, ref buffer);
    }

    public bool TryClientPoint(int clientWidth, int clientHeight, int x, int y, out int px, out int py)
    {
        if (!native.TryClientPoint(clientWidth, clientHeight, x, y, out px, out py)) return false;
        return field.Project(clientWidth, clientHeight, ReflexCore.Studio.StrategyGeometry.Columns, x, y, out px, out py);
    }
}
