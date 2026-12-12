using System;
using System.Globalization;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    // Capture a draft once. Confirmation and the signed site approval use the same values.
    sealed class PageRule
    {
        internal readonly int Width, Height, Limit, MinimumBytes, MaximumBytes;
        internal readonly bool SkipIdentical;
        internal readonly string Shape;
        internal readonly bool Photos;
        internal PageRule(int width, int height, int limit, string shape, bool photos, int lower, int upper, bool skipIdentical)
        {
            Width = width;
            Height = height;
            Limit = limit;
            Shape = shape;
            Photos = photos;
            MinimumBytes = lower;
            MaximumBytes = upper;
            SkipIdentical = skipIdentical;
        }

        string SizeLabel => (MinimumBytes > 1 ? $" · ≥ {MinimumBytes / 1000:N0} kB" : "") +
            (MaximumBytes < 8388608 ? $" · ≤ {MaximumBytes / 1000:N0} kB" : "");

        internal string Summary => $"At least {Width:N0} × {Height:N0} px · {(Shape == "any" ? "any shape" : Shape)} · " +
            (Photos ? "PNG, JPEG, static WebP" : "PNG only") + SizeLabel + $" · up to {Limit} " + (Limit == 1 ? "image" : "images") +
            (SkipIdentical ? " · skip identical copies in this watch" : "");
    }

    (StackPanel Panel, Action<int> Open) CreatePageRuleEditor(Func<PageRule, Task> confirm)
    {
        var panel = new StackPanel { Visibility = Visibility.Collapsed };
        var fields = new WrapPanel();
        void Field(string name, FrameworkElement control)
        {
            AutomationProperties.SetName(control, name);
            var group = new StackPanel { Margin = new Thickness(0, 3, 10, 4) };
            group.Children.Add(Detail(name, 12));
            Space(group, control, 3);
            fields.Children.Add(group);
        }
        TextBox NumberField(string name, int digits)
        {
            var box = new TextBox { MinWidth = 94, MaxLength = digits };
            box.SetResourceReference(StyleProperty, "LivingInput");
            Field(name, box);
            return box;
        }
        var width = NumberField("Min width (px)", 4);
        var height = NumberField("Min height (px)", 4);
        var shape = new ComboBox { ItemsSource = new[] { "Any", "Landscape", "Portrait", "Square" }, MinWidth = 116 };
        Field("Image shape", shape);
        var formats = new ComboBox { ItemsSource = new[] { "All supported", "PNG only" }, MinWidth = 139 };
        Field("Image formats", formats);
        var limit = NumberField("Max images", 2);
        var minimum = NumberField("Min size (kB)", 8);
        var maximum = NumberField("Max size (kB)", 8);
        minimum.ToolTip = maximum.ToolTip = "Optional. 1 kB is 1,000 bytes. Leave both blank for the normal 8 MiB limit.";
        var skip = new CheckBox { Content = "Skip identical copies in this watch", IsChecked = false,
            ToolTip = "Check identical bytes against a retained save in this watch. This can prevent a second file after the download." };
        skip.SetResourceReference(Control.ForegroundProperty, "Text");
        AutomationProperties.SetName(skip, "Skip identical copies");
        var note = Detail("");
        AutomationProperties.SetName(note, "Collection filter summary");
        AutomationProperties.SetLiveSetting(note, AutomationLiveSetting.Polite);
        PageRule draft = null;
        var choose = LivingButton("Choose folder and review…", async () =>
        {
            if (draft != null) await confirm(draft);
        });
        void Validate()
        {
            draft = null;
            choose.IsEnabled = false;
            bool Number(TextBox field, int max, out int n) => int.TryParse(field.Text, NumberStyles.None,
                CultureInfo.InvariantCulture, out n) && n > 0 && n <= max;
            if (!Number(width, 8192, out int w) || !Number(height, 8192, out int h) ||
                !Number(limit, 16, out int count) || shape.SelectedIndex < 0 || formats.SelectedIndex < 0)
            {
                note.Text = "Enter 1–8,192 pixels on each side and a limit of 1–16 images.";
                return;
            }
            int x = w, y = h;
            string kind = ((string)shape.SelectedItem).ToLowerInvariant();
            if (kind == "landscape") x = Math.Max(x, y + 1);
            if (kind == "portrait") y = Math.Max(y, x + 1);
            if (kind == "square") x = y = Math.Max(x, y);
            if (x > 8192 || y > 8192 || x * y > 8_000_000)
            {
                note.Text = "No image of that shape fits the 8 million pixel limit. Lower the minimum size.";
                return;
            }
            int Bound(TextBox field, int fallback) => field.Text.Length == 0 ? fallback :
                Number(field, 8388, out int n) ? n * 1000 : 0;
            int lower = Bound(minimum, 1), upper = Bound(maximum, 8388608);
            if (lower == 0 || upper < lower)
            {
                note.Text = "Use 1–8,388 kB or leave size blank. Maximum must be at least the minimum.";
                return;
            }
            draft = new PageRule(w, h, count, kind, formats.SelectedIndex == 0, lower, upper, skip.IsChecked == true);
            note.Text = draft.Summary;
            choose.IsEnabled = true;
        }
        foreach (var box in new[] { width, height, limit, minimum, maximum }) box.TextChanged += (_, _) => Validate();
        skip.Checked += (_, _) => Validate();
        skip.Unchecked += (_, _) => Validate();
        foreach (var list in new[] { shape, formats }) list.SelectionChanged += (_, _) => Validate();
        // Presets change only the draft. Keep the operator's format, upper
        // size bound, duplicate choice and link budget intact, even on reset.
        int reviewedWidth = 1;
        var sizes = new WrapPanel();
        void Size(string title, string description, int w, int h, int aspect, string kb)
        {
            var button = LivingButton(title, () =>
            {
                width.Text = (w == 0 ? reviewedWidth : w).ToString(CultureInfo.InvariantCulture);
                height.Text = h.ToString(CultureInfo.InvariantCulture);
                shape.SelectedIndex = aspect;
                minimum.Text = kb;
                Validate();
            });
            button.Margin = new Thickness(0, 0, 6, 4);
            button.ToolTip = description;
            AutomationProperties.SetName(button, title);
            AutomationProperties.SetHelpText(button, description);
            sizes.Children.Add(button);
        }
        Size("QHD wallpaper", "Landscape, at least 2560 × 1440 pixels and 500 kB.", 2560, 1440, 1, "500");
        Size("Phone wallpaper", "Portrait, at least 1080 × 1920 pixels. Clears the minimum file size.", 1080, 1920, 2, "");
        Size("Reset minimums", "Restore the reviewed width, any height and shape, and no minimum file size.", 0, 1, 0, "");
        Space(panel, Heading("Collect from this site", 15), 6);
        Space(panel, sizes, 5);
        Space(panel, fields, 4);
        Space(panel, skip, 4);
        Space(panel, note, 3);
        var buttons = new WrapPanel();
        choose.Margin = new Thickness(0, 0, 8, 3);
        buttons.Children.Add(choose);
        buttons.Children.Add(LivingButton("Close filters", () => panel.Visibility = Visibility.Collapsed));
        Space(panel, buttons, 5);
        void Open(int selectedWidth)
        {
            reviewedWidth = selectedWidth;
            width.Text = selectedWidth.ToString(CultureInfo.InvariantCulture);
            height.Text = "1";
            limit.Text = "16";
            minimum.Clear();
            maximum.Clear();
            skip.IsChecked = false;
            shape.SelectedIndex = formats.SelectedIndex = 0;
            Validate();
            panel.Visibility = Visibility.Visible;
            panel.UpdateLayout();
            panel.BringIntoView();
        }
        return (panel, Open);
    }
}
