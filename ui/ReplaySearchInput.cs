using ReflexCore.Vision;
using System;
using System.Diagnostics;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Windows.Automation;
using Rect = System.Windows.Rect;

namespace ReflexCore.Studio;

internal sealed partial class ReplayAppSurface
{
    // One transient, typed input for a document search. The source is read
    // without activating it. Neither its value nor its identity is a lesson.
    internal sealed class SearchInput
    {
        internal readonly string Value;
        readonly VisionWindowSource owner, content;
        readonly int[] control, tab;

        SearchInput(string value, VisionWindowSource owner = null, VisionWindowSource content = null,
            int[] control = null, int[] tab = null)
        {
            Value = value;
            this.owner = owner;
            this.content = content;
            this.control = control;
            this.tab = tab;
        }

        internal bool Same(SearchInput other) => SameOrigin(other) && Value == other.Value;
        internal bool SameOrigin(SearchInput other) => other != null &&
            (owner == null ? other.owner == null : owner.SameWindow(other.owner) && content.SameWindow(other.content) &&
                control.SequenceEqual(other.control) && tab.SequenceEqual(other.tab));

        internal static SearchInput Read(ReplayTextRequest request, VisionWindowSource destination)
        {
            if (request.From == ReplayTextRequest.Input.Literal) return new SearchInput(request.Term);
            var source = request.Source;
            if (source == null || destination.SameWindow(source))
                throw new Document.Problem("Use two different windows. Choose the source first.");
            var client = Geometry(source, out _);
            if (request.From == ReplayTextRequest.Input.Selection)
            {
                var (root, edit, provider) = Document.Editor(source, client);
                var selection = provider.GetSelection();
                if (selection.Length != 1 || !selection[0].GetBoundingRectangles().Any(r =>
                    !r.IsEmpty && r.Width > 0 && r.Height > 0 && edit.Current.BoundingRectangle.IntersectsWith(r)))
                    throw new Document.Problem("Select text in the source editor and keep it in view.");
                string term = selection[0].GetText(97);
                if (!ReplayTextRequest.Literal(term))
                    throw new Document.Problem("Select a single phrase of 1–96 characters, without quotes or outer spaces.");
                return new SearchInput(term, source, source, Identity(edit), Document.ActiveTab(root));
            }

            var app = ReplayTarget.FrameContent(source) ?? source;
            if (!Calculator(app)) throw new Document.Problem("Choose the standard Windows Calculator as the source.");
            var window = AutomationElement.FromHandle(app.Window);
            var display = window.FindAll(TreeScope.Descendants,
                new PropertyCondition(AutomationElement.AutomationIdProperty, "CalculatorResults"));
            if (window.Current.ProcessId != app.Pid || display.Count != 1)
                throw new Document.Problem("Open the standard view of Windows Calculator and leave the display visible.");
            var result = display[0];
            var info = result.Current;
            var bounds = info.BoundingRectangle;
            if (info.ProcessId != app.Pid || info.IsOffscreen || info.IsPassword || bounds.IsEmpty ||
                bounds.Width <= 0 || bounds.Height <= 0 ||
                !new Rect(client.X, client.Y, client.Width, client.Height).IntersectsWith(bounds))
                throw new Document.Problem("The Calculator display is not visible.");
            string number = DisplayNumber(info.Name);
            if (number == null)
                throw new Document.Problem("Use a nonnegative integer on the English or Russian Calculator display. No separators.");
            return new SearchInput(number, source, app, Identity(result), Array.Empty<int>());
        }

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
        static extern int GetPackageFamilyName(IntPtr process, ref uint length, StringBuilder family);

        static bool Calculator(VisionWindowSource app)
        {
            using var process = Process.GetProcessById(app.Pid);
            var family = new StringBuilder(160);
            uint length = (uint)family.Capacity;
            return process.StartTime.ToUniversalTime().ToFileTimeUtc() == app.CreationFileTime &&
                GetPackageFamilyName(process.Handle, ref length, family) == 0 &&
                family.ToString() == "Microsoft.WindowsCalculator_8wekyb3d8bbwe";
        }

        // Accept complete digits only. Never interpret a localized decimal,
        // grouped number, unit conversion or error as an integer prefix.
        internal static string DisplayNumber(string label)
        {
            if (label == null || label.Length > 80) return null;
            string value = label.Trim();
            foreach (string prefix in new[] { "Display is ", "Отображать как ", "На экране показано " })
                if (value.StartsWith(prefix, StringComparison.Ordinal))
                { value = value.Substring(prefix.Length).Trim(); break; }
            return value.Length is >= 1 and <= 16 && value.All(c => c >= '0' && c <= '9') ? value : null;
        }
    }
}
