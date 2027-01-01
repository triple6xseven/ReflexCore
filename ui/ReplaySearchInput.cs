using ReflexCore.Vision;
using System;
using System.Diagnostics;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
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
        readonly SearchInput origin;
        readonly byte[] fingerprint;
        readonly int matches, line;

        SearchInput(string value, VisionWindowSource owner = null, VisionWindowSource content = null,
            int[] control = null, int[] tab = null)
        {
            Value = value;
            this.owner = owner;
            this.content = content;
            this.control = control;
            this.tab = tab;
        }

        SearchInput(string key, VisionWindowSource through, int[] control, int[] tab, byte[] digest,
            SearchInput origin, int matches, int line) : this(key, through, through, control, tab)
        {
            this.origin = origin;
            fingerprint = digest;
            this.matches = matches;
            this.line = line;
        }

        internal string Route(ReplayTextPlan plan)
        {
            int n = (origin ?? this).Value.Length;
            string start = plan.Request.From switch
            {
                ReplayTextRequest.Input.Calculator => $"Calculator · {ReplayTake.Count(n, "digit")}",
                ReplayTextRequest.Input.Selection => $"Selection · {ReplayTake.Count(n, "character")}",
                _ => origin == null ? "Document" : "Query"
            };
            if (origin == null) return owner == null ? start : start + " → Editor";
            return $"{start} → {(plan.Last ? "last" : "first")} of {matches} · line {line} → exact {plan.Choice.Field} key";
        }

        internal bool Same(SearchInput other) => SameOrigin(other) && Value == other.Value &&
            (origin == null || origin.Value == other.origin.Value);
        internal bool SameOrigin(SearchInput other) => other != null &&
            (origin == null ? other.origin == null :
                origin.SameOrigin(other.origin) && fingerprint.SequenceEqual(other.fingerprint)) &&
            (owner == null ? other.owner == null : owner.SameWindow(other.owner) && content.SameWindow(other.content) &&
                control.SequenceEqual(other.control) && tab.SequenceEqual(other.tab));

        internal static SearchInput Read(ReplayTextPlan plan, VisionWindowSource destination, CancellationToken stop)
        {
            var request = plan.Request;
            if (!request.Trace) return ReadSource(request, destination);
            var index = request.Through;
            var field = plan.Choice?.Field ?? ReplayField.None;
            if (field == ReplayField.None) throw new Document.Problem("Use Teach key to show a reference number first.");
            if (index == null || index.SameWindow(destination) || index.SameWindow(request.Source))
                throw new Document.Problem("Choose a separate lookup document and destination.");
            var origin = ReadSource(request, destination);
            stop.ThrowIfCancellationRequested();
            var client = Geometry(index, out _);
            var (root, edit, provider) = Document.Editor(index, client);
            var text = Document.ReadText(provider.DocumentRange);
            var (count, at, line) = plan.LocateValue(text, origin.Value);
            if (count == 0) throw new Document.Problem("No matches in the lookup document. Nothing selected.");
            string key = ReplayReference.Resolve(text, at, origin.Value.Length, field);
            if (key == null)
                throw new Document.Problem($"No single usable {field} reference on line {line}. Nothing selected.");
            return new SearchInput(key, index, Identity(edit), Document.ActiveTab(root),
                Document.Fingerprint(text), origin, count, line);
        }

        static SearchInput ReadSource(ReplayTextRequest request, VisionWindowSource destination)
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
