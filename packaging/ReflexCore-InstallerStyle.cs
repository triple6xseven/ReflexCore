using System.Drawing;
using System.Windows.Forms;

internal static class InstallerStyle
{
    internal static readonly Color Ink = Color.FromArgb(22, 34, 27);
    internal static readonly Color Green = Color.FromArgb(45, 106, 73);

    internal static void Configure(Form form, string title)
    {
        form.Text = title;
        form.Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        form.Font = new Font("Segoe UI", 10);
        form.BackColor = Color.White;
        form.ForeColor = Ink;
        form.StartPosition = FormStartPosition.CenterScreen;
        form.FormBorderStyle = FormBorderStyle.FixedDialog;
        form.MinimizeBox = false;
        form.MaximizeBox = false;
        form.AutoScaleMode = AutoScaleMode.Font;
    }

    internal static Label Heading(string text, int left, int top)
    {
        return new Label { Text = text, Left = left, Top = top, AutoSize = true, Font = new Font("Segoe UI", 16, FontStyle.Bold) };
    }

    internal static Label Copy(string text, int top, int height)
    {
        return new Label { Text = text, Left = 28, Top = top, Width = 526, Height = height };
    }
}
