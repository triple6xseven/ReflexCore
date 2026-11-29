using System;
using System.Windows;
using System.Windows.Media;

namespace ReflexCore.Studio;

// Draw both sides of a twisted strip in the same projected coordinate system.
// The frozen artwork is reused while the existing motion clock turns its plane.
internal static class OrbitalRibbon
{
    const int Samples = 64;

    static Point Project(double angle, double across)
    {
        double twist = .72 + .32*Math.Sin(angle-.35);
        double radius = 1 + across * .12 * Math.Cos(twist);
        return new Point(.5 + .43 * radius * Math.Cos(angle),
            .5 + .32 * radius * Math.Sin(angle) + across * .09 * Math.Sin(angle+.3) * Math.Sin(twist));
    }

    static StreamGeometry Surface(double start, double from, double to)
    {
        var geometry = new StreamGeometry();
        using (var path = geometry.Open())
        {
            path.BeginFigure(Project(start, from), true, true);
            for (int i = 1; i <= Samples; ++i)
                path.LineTo(Project(start + Math.PI * i / Samples, from), true, false);
            for (int i = Samples; i >= 0; --i)
                path.LineTo(Project(start + Math.PI * i / Samples, to), true, false);
        }
        geometry.Freeze();
        return geometry;
    }

    internal static ImageSource Draw(Color hue, Color reflection, bool front)
    {
        var drawing = new DrawingGroup();
        using (var dc = drawing.Open())
        {
            dc.DrawRectangle(Brushes.Transparent, null, new Rect(0, 0, 1, 1));
            double start = front ? 0 : Math.PI;
            const int strips = 18;
            for (int i = 0; i < strips; ++i)
            {
                double u = i / (double)(strips - 1);
                double shine = Math.Pow(u, 4);
                var brush = new LinearGradientBrush {
                    StartPoint = new Point(0, .25), EndPoint = new Point(1, .75)
                };
                Color Tint(Color c, double alpha) => Color.FromArgb(
                    (byte)(alpha * (front ? 1 : .65)), c.R, c.G, c.B);
                brush.GradientStops.Add(new GradientStop(Tint(reflection, 80 + 90 * shine), 0));
                brush.GradientStops.Add(new GradientStop(Tint(hue, 5 + 22 * u), .28));
                brush.GradientStops.Add(new GradientStop(Tint(hue, 32 + 221 * shine), .63));
                brush.GradientStops.Add(new GradientStop(Tint(reflection, 75 + 179 * shine), .78));
                brush.GradientStops.Add(new GradientStop(Tint(hue, 28 + 58 * u), 1));
                brush.Freeze();
                double from = -1 + 2d * i / strips;
                dc.DrawGeometry(brush, null, Surface(start, from, from + 2d / strips));
                if (i == 0 || i == strips - 1) {
                    // A fine glint follows the actual silhouette, including where the strip turns edge-on.
                    double edge = i == 0 ? -1 : 1;
                    var contour = new StreamGeometry();
                    using (var path = contour.Open()) {
                        path.BeginFigure(Project(start, edge), false, false);
                        for (int j=1; j<=Samples; ++j)
                            path.LineTo(Project(start + Math.PI*j/Samples, edge), true, false);
                    }
                    contour.Freeze();
                    var glint = new LinearGradientBrush(Tint(hue, 10), Tint(reflection, 210), 13);
                    glint.GradientStops.Add(new GradientStop(Tint(hue, 165), .31));
                    glint.GradientStops.Add(new GradientStop(Tint(hue, 14), .52));
                    var pen = new Pen(glint, .0026);
                    pen.Freeze();
                    dc.DrawGeometry(null, pen, contour);
                }
            }
        }
        drawing.Freeze();
        var image = new DrawingImage(drawing);
        image.Freeze();
        return image;
    }
}
