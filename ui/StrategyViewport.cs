using ReflexCore.Vision;
using System;
using System.IO;

namespace ReflexCore.Studio;

// One measured rectangle for the field reader, word boxes and pointer.
// The signed worker is a separate assembly. No window handle or input grant
// belongs to this transform.
public sealed class StrategyViewport
{
    const int Columns = 960, Rows = 540;
    public const int DialogLimit = VisionFrameInfo.MaxWidth;
    public int FrameWidth { get; }
    public int FrameHeight { get; }
    public int Left { get; }
    public int Top { get; }
    public int Width { get; }
    public int Height { get; }
    public bool Padded => Width != FrameWidth || Height != FrameHeight;
    readonly int[] xOffsets, yOffsets;
    object capture;

    StrategyViewport(int w, int h, int left, int top, int width, int height)
    {
        FrameWidth = w; FrameHeight = h;
        Left = left; Top = top; Width = width; Height = height;
        if (width == Columns && height == Rows) return;
        xOffsets = new int[Columns];
        yOffsets = new int[Rows];
        for (int x = 0; x < Columns; ++x)
            xOffsets[x] = 4 * (left + (2 * x + 1) * width / (2 * Columns));
        for (int y = 0; y < Rows; ++y)
            yOffsets[y] = 4 * w * (top + (2 * y + 1) * height / (2 * Rows));
    }

    static bool WithinNativeTolerance(int w, int h) => Math.Abs(9 * w - 16 * h) <= 32;

    // WGC truncates the scaled height. A 269-row frame is usable only
    // within the native 16:9 tolerance, before any padding is considered.
    public static bool CanContain(int w, int h) =>
        w is >= 480 and <= 4096 && h is >= 269 and <= 2304 &&
        (h != 269 || WithinNativeTolerance(w, h)) &&
        4 * w >= 5 * h && 5 * w <= 13 * h;

    internal static bool NativeShape(int w, int h) =>
        CanContain(w, h) && WithinNativeTolerance(w, h);

    // Measure both margins independently. A title bar, a single dark edge,
    // a blank frame or a nonuniform surround is not evidence of a centred field.
    static int Margin(byte[] pixels, int w, int h, bool horizontal, bool far, int expected, int inset = 0)
    {
        int length = horizontal ? w : h, depth = horizontal ? h : w;
        for (int i = inset; i <= expected + 2; i++)
        {
            int at = far ? depth - 1 - i : i, lit = 0;
            for (int j = 0; j < 32; ++j)
            {
                int pos = inset + (2 * j + 1) * (length - 2 * inset) / 64;
                int p = 4 * (horizontal ? at * w + pos : pos * w + at);
                if (pixels[p] > 16 || pixels[p + 1] > 16 || pixels[p + 2] > 16) lit++;
            }
            if (lit >= 8) return i;
            if (lit > 1) return -1;
        }
        return -1;
    }

    // A guest can keep its previous 16:9 surface at the top left of
    // another 16:9 client. Check BOTH trailing bands well inside any
    // decorative edge. A single dark strip cannot move the origin.
    static bool CornerField(byte[] pixels, int w, int h, out int width, out int height)
    {
        width = w; height = h;
        const int inset = 18, minimumBand = inset + 6;
        if (w < 540 || h < 300) return false;
        bool Dark(int x, int y)
        {
            int p = 4 * (y * w + x);
            return pixels[p] <= 16 && pixels[p + 1] <= 16 && pixels[p + 2] <= 16;
        }
        if (!Dark(w - minimumBand, h / 2) || !Dark(w / 2, h - minimumBand) ||
            Margin(pixels, w, h, false, false, 0) != 0 ||
            Margin(pixels, w, h, true, false, 0) != 0) return false;
        int bottom = Margin(pixels, w, h, true, true, h / 2, inset);
        if (bottom < minimumBand) return false;
        int expectedRight = w - (16 * (h - bottom) + 4) / 9;
        if (expectedRight < minimumBand || expectedRight > w / 2) return false;
        int right = Margin(pixels, w, h, false, true, expectedRight, inset);
        if (right < minimumBand || !NativeShape(w - right, h - bottom)) return false;
        width -= right; height -= bottom;
        return true;
    }

    // Reuse the lookup tables, never the decision that black bands still exist.
    public static StrategyViewport Resolve(byte[] pixels, int w, int h, StrategyViewport prior)
    {
        if (!CanContain(w, h) || pixels == null || pixels.Length < 4 * w * h) return null;
        int left = 0, top = 0, width = w, height = h;
        if (NativeShape(w, h))
        {
            if (!CornerField(pixels, w, h, out width, out height) &&
                prior != null && prior.Padded && prior.FrameWidth == w && prior.FrameHeight == h)
                return null;
        }
        else
        {
            bool horizontal = 16 * h > 9 * w;
            int extra = horizontal ? h - (9 * w + 8) / 16 : w - (16 * h + 4) / 9;
            int a = Margin(pixels, w, h, horizontal, false, extra / 2);
            int b = Margin(pixels, w, h, horizontal, true, extra / 2);
            if (a == 0 && b == 0)
            {
                // Both outer edges contain real content. Accept at most one
                // percent of rounding/stretch, not an arbitrary desktop crop.
                if (100 * Math.Abs(9 * w - 16 * h) > 9 * w) return null;
            }
            else
            {
                if (a < 1 || b < 1 || Math.Abs(a - b) > 1 || Math.Abs(a + b - extra) > 2) return null;
                if (horizontal) { top = a; height -= a + b; }
                else { left = a; width -= a + b; }
                if (!NativeShape(width, height)) return null;
            }
        }
        if (prior != null && prior.FrameWidth == w && prior.FrameHeight == h &&
            prior.Left == left && prior.Top == top && prior.Width == width && prior.Height == height)
            return prior;
        return new StrategyViewport(w, h, left, top, width, height);
    }

    public void Normalize(byte[] pixels, byte[] output)
    {
        if (pixels == null || pixels.Length < 4 * FrameWidth * FrameHeight ||
            output?.Length != 4 * Columns * Rows || ReferenceEquals(pixels, output))
            throw new InvalidDataException();
        if (xOffsets == null)
        {
            if (!Padded) Buffer.BlockCopy(pixels, 0, output, 0, output.Length);
            else CopyRows(pixels, output);
            return;
        }
        int i = 0;
        for (int y = 0; y < Rows; y++)
        {
            int row = yOffsets[y];
            for (int x = 0; x < Columns; x++)
            {
                int p = row + xOffsets[x];
                output[i++] = pixels[p]; output[i++] = pixels[p + 1];
                output[i++] = pixels[p + 2]; output[i++] = pixels[p + 3];
            }
        }
    }

    void CopyRows(byte[] source, byte[] dest)
    {
        for (int y = 0; y < Height; ++y)
            Buffer.BlockCopy(source, ((Top + y) * FrameWidth + Left) * 4, dest, y * Width * 4, Width * 4);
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
        CopyRows(pixels, buffer);
        return new VisionFrameInfo(Width, Height, frame.Sequence, frame.Generation, frame.Captured100ns, capture == null ? null : this);
    }

    // Map pixel centres directly from field to client. Rounding to a capture
    // pixel first introduces a second rounding error on large windows.
    public bool TryClientPoint(int clientWidth, int clientHeight, int x, int y, out int px, out int py)
        => Project(clientWidth, clientHeight, Columns, x, y, out px, out py);

    // Only the disconnected session uses the larger capture. Its one control
    // still comes from the same measured field and normalized label box.
    public bool TryReconnectPoint(int clientWidth, int clientHeight, int x, int y, out int px, out int py)
    {
        px = py = 0;
        return x is >= 370 and <= 385 && y is >= 303 and <= 317 &&
            Project(clientWidth, clientHeight, DialogLimit, x, y, out px, out py);
    }

    bool Project(int clientWidth, int clientHeight, int limit, int x, int y, out int px, out int py)
    {
        px = py = 0;
        if ((uint)x >= Columns || (uint)y >= Rows || !CanContain(clientWidth, clientHeight) ||
            FrameWidth != Math.Min(clientWidth, limit) ||
            FrameHeight != (long)clientHeight * FrameWidth / clientWidth) return false;
        px = (int)(((2L * x + 1) * Width + 2L * Columns * Left) * clientWidth / (2L * Columns * FrameWidth));
        py = (int)(((2L * y + 1) * Height + 2L * Rows * Top) * clientHeight / (2L * Rows * FrameHeight));
        return true;
    }
}
