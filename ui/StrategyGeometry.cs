// Shared with the controller source for Studio 442. Keep this pixel-only
// transform compatible with the .NET Framework C# compiler.
namespace ReflexCore.Studio
{
    using System;
    using System.IO;

    internal sealed class StrategyGeometry
    {
        internal const int Columns = 960, Rows = 540;
        public readonly int FrameWidth;
        public readonly int FrameHeight;
        public readonly int Left;
        public readonly int Top;
        public readonly int Width;
        public readonly int Height;
        public bool Padded { get { return Width != FrameWidth || Height != FrameHeight; } }
        readonly int[] xOffsets, yOffsets;

        StrategyGeometry(int w, int h, int left, int top, int width, int height)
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

        static bool WithinNativeTolerance(int w, int h) { return Math.Abs(9 * w - 16 * h) <= 32; }

        // WGC truncates the scaled height. A 269-row frame is usable only
        // within the native 16:9 tolerance, before any padding is considered.
        public static bool CanContain(int w, int h)
        {
            return w >= 480 && w <= 4096 && h >= 269 && h <= 2304 &&
                (h != 269 || WithinNativeTolerance(w, h)) &&
                4 * w >= 5 * h && 5 * w <= 13 * h;
        }

        internal static bool NativeShape(int w, int h)
        {
            return CanContain(w, h) && WithinNativeTolerance(w, h);
        }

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

        static bool Dark(byte[] pixels, int w, int x, int y)
        {
            int p = 4 * (y * w + x);
            return pixels[p] <= 16 && pixels[p + 1] <= 16 && pixels[p + 2] <= 16;
        }

        // A guest can keep its previous 16:9 surface at the top left of
        // another 16:9 client. Check BOTH trailing bands well inside any
        // decorative edge. A single dark strip cannot move the origin.
        static bool CornerField(byte[] pixels, int w, int h, out int width, out int height)
        {
            width = w; height = h;
            // If the first sample lands on the rim, move inward by up to three
            // pixels. Keep twelve dark scan lines in total and at least three
            // on each axis. A single strip is never enough to infer a crop.
            const int samples = 6, maxRim = 18;
            int inset = maxRim;
            while (inset >= 0 && (!Dark(pixels, w, w - inset - samples, h / 2) ||
                                  !Dark(pixels, w, w / 2, h - inset - samples))) --inset;
            if (inset < 0 || Margin(pixels, w, h, false, false, 0) != 0 ||
                Margin(pixels, w, h, true, false, 0) != 0) return false;
            int minimumBand = inset + samples;
            int last = Math.Min(maxRim, inset + samples / 2);
            for (; inset <= last; ++inset)
            {
                int bottom = Margin(pixels, w, h, true, true, h / 2, inset);
                if (bottom == inset) continue;
                if (bottom < minimumBand) return false;
                int expectedRight = w - (16 * (h - bottom) + 4) / 9;
                if (expectedRight < minimumBand || expectedRight > w / 2) return false;
                int right = Margin(pixels, w, h, false, true, expectedRight, inset);
                if (right == inset) continue;
                if (right < minimumBand || right + bottom - 2 * inset < 2 * samples ||
                    !NativeShape(w - right, h - bottom)) return false;
                width -= right; height -= bottom;
                return true;
            }
            return false;
        }

        // Reuse the lookup tables, never the decision that black bands still exist.
        public static StrategyGeometry Resolve(byte[] pixels, int w, int h, StrategyGeometry prior)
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
            return new StrategyGeometry(w, h, left, top, width, height);
        }

        public void Normalize(byte[] pixels, byte[] output)
        {
            if (pixels == null || pixels.Length < 4 * FrameWidth * FrameHeight ||
                output == null || output.Length != 4 * Columns * Rows || ReferenceEquals(pixels, output))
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

        internal void CopyRows(byte[] source, byte[] dest)
        {
            for (int y = 0; y < Height; ++y)
                Buffer.BlockCopy(source, ((Top + y) * FrameWidth + Left) * 4, dest, y * Width * 4, Width * 4);
        }

        // Map pixel centres directly from field to client. Rounding to a capture
        // pixel first introduces a second rounding error on large windows.
        internal bool Project(int clientWidth, int clientHeight, int limit, int x, int y, out int px, out int py)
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
}
