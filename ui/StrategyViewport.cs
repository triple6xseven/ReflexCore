using ReflexCore.Vision;
using System;
using System.IO;

namespace ReflexCore.Studio;

// One measured rectangle for the field reader, word boxes and pointer.
// The signed worker is a separate assembly. No window handle or input grant
// belongs to this transform.
public sealed class StrategyViewport
{
    public const int DialogLimit = VisionFrameInfo.MaxWidth;
    readonly StrategyGeometry geometry;
    readonly StrategyMenuContrast captions = StrategyMenuContrast.ForWorker();
    readonly bool reloadOnly = StrategyMenuContrast.ForReload;
    object capture;

    StrategyViewport(StrategyGeometry geometry) => this.geometry = geometry;

    public int FrameWidth => geometry.FrameWidth;
    public int FrameHeight => geometry.FrameHeight;
    public int Left => geometry.Left;
    public int Top => geometry.Top;
    public int Width => geometry.Width;
    public int Height => geometry.Height;
    public bool Padded => geometry.Padded;
    public static bool CanContain(int w, int h) => StrategyGeometry.CanContain(w, h);
    internal static bool NativeShape(int w, int h) => StrategyGeometry.NativeShape(w, h);

    public static StrategyViewport Resolve(byte[] pixels, int w, int h, StrategyViewport prior)
    {
        var next = StrategyGeometry.Resolve(pixels, w, h, prior?.geometry);
        if (next == null) return null;
        return next == prior?.geometry ? prior : new StrategyViewport(next);
    }

    public void Normalize(byte[] pixels, byte[] output)
    {
        geometry.Normalize(pixels, output);
        if (reloadOnly && Width > StrategyGeometry.Columns) ReadDialog(pixels, output);
        captions?.Observe(output);
    }

    // The older reader enlarges this crop again for OCR. Preserve thin
    // letter strokes by sampling the original frame at field pixel centres.
    // No thresholds, labels or pixels outside the dialog are changed.
    void ReadDialog(byte[] pixels, byte[] output)
    {
        int stride = FrameWidth * 4;
        for (int y = 187; y < 332; y++)
        {
            double sy = (y + 0.5) * Height / StrategyGeometry.Rows - 0.5;
            int row = (Top + (int)sy) * stride + Left * 4;
            double dy = sy - (int)sy;
            for (int x = 327; x < 633; x++)
            {
                double sx = (x + 0.5) * Width / StrategyGeometry.Columns - 0.5;
                double dx = sx - (int)sx;
                int p = row + (int)sx * 4;
                int at = (y * StrategyGeometry.Columns + x) * 4;
                for (int k = p; k < p + 3; k++)
                {
                    double upper = pixels[k] * (1 - dx) + pixels[k + 4] * dx;
                    double lower = pixels[k + stride] * (1 - dx) + pixels[k + stride + 4] * dx;
                    output[at++] = (byte)(upper * (1 - dy) + lower * dy + 0.5);
                }
            }
        }
    }

    // OCR keeps native glyphs, timing and generation. A different crop cannot
    // verify this reading because its capture identity is a different object.
    public VisionFrameInfo CropForText(VisionFrameInfo frame, byte[] pixels, ref byte[] buffer)
    {
        if (frame == null || frame.Width != FrameWidth || frame.Height != FrameHeight ||
            pixels == null || pixels.Length < 4 * FrameWidth * FrameHeight) throw new InvalidDataException();
        if (!Padded) return frame;
        if (capture == null) capture = frame.Capture;
        if (!ReferenceEquals(capture, frame.Capture)) throw new InvalidDataException();
        if (buffer?.Length != 4 * Width * Height) buffer = new byte[4 * Width * Height];
        geometry.CopyRows(pixels, buffer);
        return new VisionFrameInfo(Width, Height, frame.Sequence, frame.Generation, frame.Captured100ns, capture == null ? null : this);
    }

    // Map pixel centres directly from field to client. Rounding to a capture
    // pixel first introduces a second rounding error on large windows.
    public bool TryClientPoint(int clientWidth, int clientHeight, int x, int y, out int px, out int py)
        => reloadOnly ? TryReconnectPoint(clientWidth, clientHeight, x, y, out px, out py)
                      : geometry.Project(clientWidth, clientHeight, StrategyGeometry.Columns, x, y, out px, out py);

    // Only the disconnected session uses the larger capture. Its one control
    // still comes from the same measured field and normalized label box.
    public bool TryReconnectPoint(int clientWidth, int clientHeight, int x, int y, out int px, out int py)
    {
        px = py = 0;
        return x is >= 370 and <= 385 && y is >= 303 and <= 317 &&
            geometry.Project(clientWidth, clientHeight, DialogLimit, x, y, out px, out py);
    }
}
