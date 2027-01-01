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
    // A repeat keeps just the three UI identities and the learned plan.
    // No original term, document, range or approval can flow into a repeat.
    internal sealed class SearchSite
    {
        readonly VisionWindowSource window, content;
        readonly int[] control, tab;
        readonly IntPtr view;

        internal SearchSite(VisionWindowSource window, AutomationElement edit, AutomationElement root, SearchSite expected,
            VisionWindowSource frame = null, IntPtr view = default)
        {
            // A packaged Calculator is picked by its frame, while its display
            // belongs to the hosted CoreWindow. Recheck both identities.
            this.window = frame ?? window;
            this.view = view;
            content = window;
            control = Identity(edit);
            tab = root == null ? Array.Empty<int>() : Document.ActiveTab(root);
            if (expected != null && !Same(expected))
                throw new Document.Problem("A window, tab or control changed. Choose the windows again.");
        }

        internal bool In(VisionWindowSource target) => window.SameWindow(target);
        internal bool Same(SearchSite other) => other != null && In(other.window) && content.SameWindow(other.content) &&
            view == other.view && control.SequenceEqual(other.control) && tab.SequenceEqual(other.tab);
        internal bool OnTab(AutomationElement root) => tab.SequenceEqual(Document.ActiveTab(root));
    }

    internal sealed class RepeatSearch
    {
        readonly Stopwatch age = Stopwatch.StartNew();
        internal readonly ReplayTextPlan Plan;
        internal readonly SearchSite Source, Index, Destination;
        internal readonly string Summary, Route;
        internal bool PickingDestination => Destination == null;
        internal bool CanChangeInput => Source != null && Index != null && Destination != null && Plan.Request.Trace;

        internal RepeatSearch(ReplayTextPlan plan, SearchInput input, SearchSite destination, string summary)
        {
            if (plan.Request.Term != null || plan.Request.Source == null || plan.Teaching)
                throw new ArgumentException("Only a live source can be checked again.");
            Plan = plan;
            Source = input.Source;
            Index = input.Index;
            Destination = destination;
            Summary = summary;
            Route = input.Route(plan);
        }

        // A live demonstration can lead directly to a destination picker.
        // Re-read the current source and journal, without keeping the example.
        internal RepeatSearch(ReplayTextPlan plan, SearchSite source, SearchSite index)
        {
            if (!plan.Request.Trace || !plan.LearnedLink || !source.In(plan.Request.Source) ||
                !index.In(plan.Request.Through)) throw new ArgumentException("Expected a live link.");
            Plan = plan;
            Source = source;
            Index = index;
            Summary = $"Follow the {plan.Choice.Field} key";
            Route = plan.Request.SourceName + " → journal → choose a destination";
        }

        internal bool Fits(VisionWindowSource target) => age.ElapsedMilliseconds < 60000 && (Destination ?? Index).In(target);

        internal bool CanRead(VisionWindowSource target) => !PickingDestination ? Fits(target) :
            age.ElapsedMilliseconds < 60000 && target != null && !Source.In(target) && !Index.In(target);

        // The new input has no previously observed control. The worker must
        // resolve it afresh, with both document sites and the old deadline.
        RepeatSearch(RepeatSearch previous, ReplayTextPlan plan)
        {
            age = previous.age;
            Plan = plan;
            Index = previous.Index;
            Destination = previous.Destination;
        }

        internal RepeatSearch ChangeInput(ReplayTextRequest.Input kind, VisionWindowSource picked,
            VisionWindowSource target)
        {
            if (!CanChangeInput || !Fits(target) || Destination.In(picked)) return null;
            var plan = Plan.ChangeInput(kind, picked);
            return plan == null ? null : new RepeatSearch(this, plan);
        }
    }

    // One transient, typed input for a document search. The source is read
    // without activating it. Neither its value nor its identity is a lesson.
    internal sealed partial class SearchInput
    {
        internal readonly string Value;
        internal readonly SearchSite Source, Index;
        readonly SearchInput origin;
        readonly byte[] fingerprint;
        readonly int matches, line;

        SearchInput(string value, SearchSite source = null) { Value = value; Source = source; }

        SearchInput(string key, SearchSite index, byte[] digest,
            SearchInput origin, int matches, int line) : this(key, origin.Source)
        {
            Index = index;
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
                ReplayTextRequest.Input.Calculator or ReplayTextRequest.Input.ExplorerNumber =>
                    $"{plan.Request.SourceName} · {ReplayTake.Count(n, "digit")}",
                ReplayTextRequest.Input.Selection => $"Selection · {ReplayTake.Count(n, "character")}",
                _ => origin == null ? "Document" : "Query"
            };
            if (origin == null) return Source == null ? start : start + " → Editor";
            if (plan.LearnedLink) return $"{start} → learned lookup · line {line} → exact {plan.Choice.Field} key";
            return $"{start} → {(plan.Last ? "last" : "first")} of {matches} · line {line} → exact {plan.Choice.Field} key";
        }

        internal bool Same(SearchInput other) => SameOrigin(other) && Value == other.Value &&
            (origin ?? this).SameValue(other.origin ?? other);

        bool SameValue(SearchInput other) => Value == other.Value && (item == null ? other.item == null :
            other.item != null && item.SequenceEqual(other.item) && fingerprint.SequenceEqual(other.fingerprint));
        internal bool SameOrigin(SearchInput other) => other != null &&
            (Source == null ? other.Source == null : Source.Same(other.Source)) &&
            (Index == null ? other.Index == null : Index.Same(other.Index) && fingerprint.SequenceEqual(other.fingerprint));

        internal static SearchInput Read(ReplayTextPlan plan, VisionWindowSource destination, CancellationToken stop,
            SearchSite sourceSite, SearchSite indexSite)
        {
            var request = plan.Request;
            if (!request.Trace) return ReadSource(request, destination, sourceSite);
            var index = request.Through;
            var field = plan.Choice?.Field ?? ReplayField.None;
            if (field == ReplayField.None) throw new Document.Problem("Use Teach key to show a reference number first.");
            if (index == null || index.SameWindow(destination) || index.SameWindow(request.Source))
                throw new Document.Problem("Choose a separate lookup document and destination.");
            var origin = ReadSource(request, destination, sourceSite);
            stop.ThrowIfCancellationRequested();
            var client = Geometry(index, out _);
            var (root, edit, provider) = Document.Editor(index, client);
            var site = new SearchSite(index, edit, root, indexSite);
            var text = Document.ReadText(provider.DocumentRange);
            if (plan.LearnedLink)
            {
                var record = plan.LinkedRecord(text, origin.Value);
                return new SearchInput(record.Key, site, Document.Fingerprint(text), origin, 0, record.Line);
            }
            var (count, at, line) = plan.LocateValue(text, origin.Value);
            if (count == 0) throw new Document.Problem("No matches in the lookup document. Nothing selected.");
            string key = ReplayReference.Resolve(text, at, origin.Value.Length, field);
            if (key == null)
                throw new Document.Problem($"No single usable {field} reference on line {line}. Nothing selected.");
            return new SearchInput(key, site, Document.Fingerprint(text), origin, count, line);
        }

        static SearchInput ReadSource(ReplayTextRequest request, VisionWindowSource destination, SearchSite expected)
        {
            if (request.From == ReplayTextRequest.Input.Literal) return new SearchInput(request.Term);
            var source = request.Source;
            if (source == null || destination.SameWindow(source))
                throw new Document.Problem("Use two different windows. Choose the source first.");
            var client = Geometry(source, out _);
            if (request.From == ReplayTextRequest.Input.ExplorerNumber)
                return ExplorerNumber(source, client, expected);
            if (request.From == ReplayTextRequest.Input.Selection)
            {
                var (root, edit, provider) = Document.Editor(source, client);
                var site = new SearchSite(source, edit, root, expected);
                var selection = provider.GetSelection();
                if (selection.Length != 1 || !selection[0].GetBoundingRectangles().Any(r =>
                    !r.IsEmpty && r.Width > 0 && r.Height > 0 && edit.Current.BoundingRectangle.IntersectsWith(r)))
                    throw new Document.Problem("Select text in the source editor and keep it in view.");
                string term = selection[0].GetText(97);
                if (!ReplayTextRequest.Literal(term))
                    throw new Document.Problem("Select a single phrase of 1–96 characters, without quotes or outer spaces.");
                return new SearchInput(term, site);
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
            var screen = new SearchSite(app, result, null, expected, source);
            string number = DisplayNumber(info.Name);
            if (number == null)
                throw new Document.Problem("Use a nonnegative integer on the English or Russian Calculator display. No separators.");
            return new SearchInput(number, screen);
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
