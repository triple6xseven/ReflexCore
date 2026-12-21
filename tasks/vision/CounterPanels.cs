// Owned grayscale panels. No screen, process, desktop or application input.
using System;
using System.Drawing;
using System.Drawing.Text;
using System.IO;
using System.Text;

public static class CounterPanels
{
    static void Write(Bitmap image, Graphics canvas, BinaryWriter file, Font font, string token,
        TextRenderingHint mode, int family, int variant, bool single)
    {
        canvas.Clear(Color.Black);
        canvas.TextRenderingHint = mode;
        canvas.DrawString(token, font, Brushes.White, single ? 3 : 6 + variant % 7, single ? 1 : 2 + variant % 4);
        canvas.Flush();
        file.Write((byte)family);
        file.Write((byte)font.Size);
        file.Write((byte)font.Style);
        file.Write((byte)mode);
        file.Write((byte)token.Length);
        file.Write(Encoding.ASCII.GetBytes(token));
        var pixels = new byte[image.Width * image.Height];
        for (int y = 0; y < image.Height; y++)
            for (int x = 0; x < image.Width; x++)
                pixels[y * image.Width + x] = image.GetPixel(x, y).R;
        file.Write(pixels);
    }

    public static void Generate(string output, string[] families, int[] sizes, string[] tokens, bool single)
    {
        if (single)
        {
            sizes = new[] {11, 13, 15, 17, 19, 21, 23, 25};
            tokens = Array.ConvertAll("0123456789xX%#+Akjm".ToCharArray(), c => c.ToString());
        }
        var modes = single ?
            new[] {TextRenderingHint.AntiAliasGridFit, TextRenderingHint.AntiAlias} :
            new[] {TextRenderingHint.AntiAliasGridFit};
        int total = families.Length * sizes.Length * tokens.Length * 2 * modes.Length;
        using (var image = new Bitmap(single ? 40 : 112, single ? 36 : 40))
        using (var canvas = Graphics.FromImage(image))
        using (var file = new BinaryWriter(new FileStream(output, FileMode.CreateNew, FileAccess.Write, FileShare.None)))
        {
            file.Write(Encoding.ASCII.GetBytes("GCV1"));
            file.Write((ushort)image.Width);
            file.Write((ushort)image.Height);
            file.Write(total);
            for (int j = 0; j < families.Length; j++)
            foreach (int size in sizes)
            foreach (var style in new[] {FontStyle.Regular, FontStyle.Bold})
            using (var font = new Font(families[j], size, style, GraphicsUnit.Pixel))
            {
                if (!String.Equals(font.Name, families[j], StringComparison.OrdinalIgnoreCase))
                    throw new InvalidDataException("A test typeface is unavailable.");
                foreach (var mode in modes)
                    for (int i = 0; i < tokens.Length; i++)
                        Write(image, canvas, file, font, tokens[i], mode, j, i + j, single);
            }
        }
    }
}
