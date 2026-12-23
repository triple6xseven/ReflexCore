using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using static ReflexCore.Studio.MediaWorkerTransport;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    // Capture a draft once. Confirmation and the signed site approval use the same values.
    sealed class PageRule
    {
        internal readonly int Width, Height, Limit, MinimumBytes, MaximumBytes;
        internal readonly bool SkipIdentical, Uhd;
        internal readonly string Shape;
        internal readonly bool Photos;
        internal PageRule(int width, int height, int limit, string shape, bool photos, int lower, int upper, bool skipIdentical, bool uhd)
        {
            Width = width;
            Height = height;
            Limit = limit;
            Shape = shape;
            Photos = photos;
            MinimumBytes = lower;
            MaximumBytes = upper;
            SkipIdentical = skipIdentical;
            Uhd = uhd;
        }

        internal object ImageFilter => new { min_height = Height, shape = Shape, max_images = Limit, uhd = Uhd };

        string SizeLabel => (MinimumBytes > 1 ? $" · ≥ {MinimumBytes / 1000:N0} kB" : "") +
            (MaximumBytes < 8388608 ? $" · ≤ {MaximumBytes / 1000:N0} kB" : "");

        internal string Summary => $"At least {Width:N0} × {Height:N0} px · {(Shape == "any" ? "any shape" : Shape)} · " +
            (Uhd ? "up to 4K UHD" : "up to 8 MP") + " · " +
            (Photos ? "PNG, JPEG, static WebP" : "PNG only") + SizeLabel + $" · up to {Limit} " + (Limit == 1 ? "image" : "images") +
            (SkipIdentical ? " · skip identical copies in this watch" : "");

        internal bool Within(PageRule approved) => Limit == approved.Limit && Width >= approved.Width &&
            Height >= approved.Height && (approved.Shape == "any" || Shape == approved.Shape) &&
            (!Photos || approved.Photos) && (!Uhd || approved.Uhd) && MinimumBytes >= approved.MinimumBytes &&
            MaximumBytes <= approved.MaximumBytes && (!approved.SkipIdentical || SkipIdentical);

        internal static PageRule Read(object value)
        {
            if (value is not Dictionary<string, object> fields || fields.Count != 4 ||
                !fields.TryGetValue("min_width", out var x) || x is not int width || width is < 1 or > 8192 ||
                !fields.TryGetValue("include_photos", out var p) || p is not bool photos ||
                !fields.TryGetValue("filter", out var f) || f is not Dictionary<string, object> filter ||
                (filter.Count != 3 && (filter.Count != 4 || !filter.TryGetValue("uhd", out var flag) || flag is not bool)) ||
                !filter.TryGetValue("min_height", out var y) || y is not int height || height is < 1 or > 8192 ||
                !filter.TryGetValue("max_images", out var n) || n is not int limit || limit is < 1 or > 16 ||
                !filter.TryGetValue("shape", out var s) || s is not string shape ||
                shape is not ("any" or "landscape" or "portrait" or "square") ||
                !fields.TryGetValue("files", out var b) || b is not Dictionary<string, object> bytes || bytes.Count != 3 ||
                !bytes.TryGetValue("min", out var low) || low is not int min || min < 1 ||
                !bytes.TryGetValue("max", out var high) || high is not int max || max < min || max > 8388608 ||
                !bytes.TryGetValue("skip_identical", out var skip) || skip is not bool identical)
                throw new InvalidDataException();
            if ((min != 1 && min % 1000 != 0) || (max != 8388608 && max % 1000 != 0))
                throw new MediaCommandException("This rule uses exact bytes. Set up a new collection to use whole kB.");
            bool uhd = filter.TryGetValue("uhd", out var u) && Equals(u, true);
            if (!MediaDimensions(width, height, uhd)) throw new InvalidDataException();
            return new PageRule(width, height, limit, shape, photos, min, max, identical, uhd);
        }
    }

    sealed class RuleEdit
    {
        internal PageRule Current, Approved;
        internal string Origin, Revision;

        internal byte[] Apply(PageRule draft) => Encoding.UTF8.GetBytes(new JavaScriptSerializer().Serialize(new
        {
            revision = Revision,
            filters = new
            {
                min_width = draft.Width, include_photos = draft.Photos,
                files = new { min = draft.MinimumBytes, max = draft.MaximumBytes, skip_identical = draft.SkipIdentical },
                filter = draft.ImageFilter
            }
        }) + "\n");

        internal static async Task<RuleEdit> Load(string root)
        {
            string reply = await MediaReply(root, "auto-filters", null, 8192, 10000, default);
            var json = new JavaScriptSerializer { MaxJsonLength = 8192, RecursionLimit = 6 };
            if (json.DeserializeObject(reply) is not Dictionary<string, object> data ||
                !data.TryGetValue("status", out var status)) throw new InvalidDataException();
            if (Equals(status, "failed")) DecodeMediaState(reply);
            if (!Equals(status, "ok") || data.Count != 5 ||
                !data.TryGetValue("origin", out var site) || site is not string origin ||
                !Uri.TryCreate(origin, UriKind.Absolute, out var address) ||
                address.GetLeftPart(UriPartial.Authority) != origin || address.UserInfo.Length != 0 ||
                (address.Scheme != "https" && !(address.Scheme == "http" && address.Host == "127.0.0.1")) ||
                !data.TryGetValue("revision", out var revision) || revision is not string key ||
                !Regex.IsMatch(key, @"\A[a-f0-9]{64}\z") || !data.TryGetValue("approved", out var approved) ||
                !data.TryGetValue("current", out var current)) throw new InvalidDataException();
            var edit = new RuleEdit { Current = PageRule.Read(current), Approved = PageRule.Read(approved),
                Origin = origin, Revision = key };
            if (!edit.Current.Within(edit.Approved)) throw new InvalidDataException();
            return edit;
        }
    }

    (StackPanel Panel, Action<int> Open) CreatePageRuleEditor(Func<PageRule, Task> confirm, RuleEdit edit = null)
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
        var pixels = new ComboBox { ItemsSource = new[] { "4K UHD · 8,294,400", "8,000,000" }, MinWidth = 154 };
        Field("Max pixels", pixels);
        var limit = NumberField("Max images", 2);
        if (edit != null)
        {
            limit.IsReadOnly = true;
            limit.ToolTip = "The original link limit and time remaining do not reset.";
            shape.IsEnabled = edit.Approved.Shape == "any";
            formats.IsEnabled = edit.Approved.Photos;
            pixels.IsEnabled = edit.Approved.Uhd;
        }
        var minimum = NumberField("Min size (kB)", 8);
        var maximum = NumberField("Max size (kB)", 8);
        minimum.ToolTip = maximum.ToolTip = "Optional. 1 kB is 1,000 bytes. Leave both blank for the normal 8 MiB limit.";
        var skip = new CheckBox { Content = "Skip identical copies in this watch", IsChecked = false,
            ToolTip = "Check identical bytes against a retained save in this watch. This can prevent a second file after the download." };
        skip.SetResourceReference(Control.ForegroundProperty, "Text");
        skip.IsEnabled = edit?.Approved.SkipIdentical != true;
        AutomationProperties.SetName(skip, "Skip identical copies");
        var note = Detail("");
        AutomationProperties.SetName(note, "Collection filter summary");
        AutomationProperties.SetLiveSetting(note, AutomationLiveSetting.Polite);
        PageRule draft = null;
        var choose = LivingButton(edit == null ? "Choose folder and review…" : "Apply filters", async () =>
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
                !Number(limit, 16, out int count) || shape.SelectedIndex < 0 || formats.SelectedIndex < 0 || pixels.SelectedIndex < 0)
            {
                note.Text = "Enter 1–8,192 pixels on each side and a limit of 1–16 images.";
                return;
            }
            int x = w, y = h;
            string kind = ((string)shape.SelectedItem).ToLowerInvariant();
            if (kind == "landscape") x = Math.Max(x, y + 1);
            if (kind == "portrait") y = Math.Max(y, x + 1);
            if (kind == "square") x = y = Math.Max(x, y);
            bool uhd = pixels.SelectedIndex == 0;
            if (!MediaDimensions(x, y, uhd))
            {
                note.Text = !uhd && MediaDimensions(x, y)
                    ? (pixels.IsEnabled ? "Select 4K UHD under Max pixels or lower the minimum size."
                        : "This watch allows up to 8 MP. Set up a new collection for 4K UHD.")
                    : "No image of that shape fits the 4K UHD limit. Lower the minimum size.";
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
            draft = new PageRule(w, h, count, kind, formats.SelectedIndex == 0, lower, upper, skip.IsChecked == true, uhd);
            if (edit != null && !draft.Within(edit.Approved))
            {
                draft = null;
                note.Text = "Outside the original limits. Use the approved limits or set up a new collection in Chrome tools.";
                return;
            }
            note.Text = draft.Summary;
            choose.IsEnabled = true;
        }
        foreach (var box in new[] { width, height, limit, minimum, maximum }) box.TextChanged += (_, _) => Validate();
        skip.Checked += (_, _) => Validate();
        skip.Unchecked += (_, _) => Validate();
        foreach (var list in new[] { shape, formats, pixels }) list.SelectionChanged += (_, _) => Validate();
        // Presets change only the draft. Keep the operator's format, upper
        // size bound, duplicate choice and link budget intact, even on reset.
        int reviewedWidth = 1;
        void SetFields(PageRule values)
        {
            width.Text = values.Width.ToString(CultureInfo.InvariantCulture);
            height.Text = values.Height.ToString(CultureInfo.InvariantCulture);
            limit.Text = values.Limit.ToString(CultureInfo.InvariantCulture);
            minimum.Text = values.MinimumBytes == 1 ? "" : (values.MinimumBytes / 1000).ToString(CultureInfo.InvariantCulture);
            maximum.Text = values.MaximumBytes == 8388608 ? "" : (values.MaximumBytes / 1000).ToString(CultureInfo.InvariantCulture);
            skip.IsChecked = values.SkipIdentical;
            shape.SelectedIndex = Array.IndexOf(new[] { "any", "landscape", "portrait", "square" }, values.Shape);
            formats.SelectedIndex = values.Photos ? 0 : 1;
            pixels.SelectedIndex = values.Uhd ? 0 : 1;
            Validate();
        }
        var sizes = new WrapPanel();
        void Size(string title, string description, int w, int h, int aspect, string kb, bool uhd = false)
        {
            var button = LivingButton(title, () =>
            {
                width.Text = (w == 0 ? reviewedWidth : w).ToString(CultureInfo.InvariantCulture);
                height.Text = h.ToString(CultureInfo.InvariantCulture);
                shape.SelectedIndex = aspect;
                minimum.Text = kb;
                if (uhd) pixels.SelectedIndex = 0;
                Validate();
            });
            button.Margin = new Thickness(0, 0, 6, 4);
            button.ToolTip = description;
            AutomationProperties.SetName(button, title);
            AutomationProperties.SetHelpText(button, description);
            sizes.Children.Add(button);
        }
        if (edit == null)
        {
            Size("QHD wallpaper", "Landscape, at least 2560 × 1440 pixels and 500 kB.", 2560, 1440, 1, "500");
            Size("4K UHD wallpaper", "3840 × 2160 landscape. Selects the 4K pixel limit and clears the minimum file size.", 3840, 2160, 1, "", true);
            Size("Phone wallpaper", "Portrait, at least 1080 × 1920 pixels. Clears the minimum file size.", 1080, 1920, 2, "");
            Size("Reset minimums", "Restore the reviewed width, any height and shape, and no minimum file size.", 0, 1, 0, "");
            Space(panel, Heading("Collect from this site", 15), 6);
        }
        else
        {
            Space(panel, Heading("Edit collection · " + edit.Origin, 15), 6);
            Space(panel, Detail("Original limits · " + edit.Approved.Summary), 3);
            Space(panel, Detail("Applies to waiting and new links. Skipped links still count and will not be retried. " +
                "Active saves keep their filters. Saved files stay in place."), 3);
            sizes.Children.Add(LivingButton("Use original limits", () => SetFields(edit.Approved)));
        }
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
            SetFields(edit?.Current ?? new PageRule(selectedWidth, 1, 16, "any", true, 1, 8388608, false, true));
            panel.Visibility = Visibility.Visible;
            panel.UpdateLayout();
            panel.BringIntoView();
        }
        return (panel, Open);
    }
}
