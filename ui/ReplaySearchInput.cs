using ReflexCore.Vision;
using System;
using System.Diagnostics;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Windows.Automation;
using System.Windows.Automation.Text;
using Rect = System.Windows.Rect;

namespace ReflexCore.Studio;

internal sealed partial class ReplayAppSurface
{
    // A repeat keeps just the UI identities and the learned plan.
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

        internal VisionWindowSource Window => window;
        internal bool In(VisionWindowSource target) => window.SameWindow(target);
        internal bool Same(SearchSite other) => other != null && In(other.window) && content.SameWindow(other.content) &&
            view == other.view && control.SequenceEqual(other.control) && tab.SequenceEqual(other.tab);
        internal bool OnTab(AutomationElement root) => tab.SequenceEqual(Document.ActiveTab(root));
    }

    internal sealed class RepeatSearch
    {
        // A verified guide can teach a pair of roles for this panel. Store
        // just the sites, never the request, input, digest, range or approval.
        internal sealed class GuidePair
        {
            readonly SearchSite log, guide;

            internal GuidePair(RepeatSearch verified)
            {
                log = verified.History;
                guide = verified.Destination;
            }

            internal ReplayTextRequest Bind(ReplayTextRequest request, VisionWindowSource[] windows) =>
                request?.BindPair(log.Window, guide.Window) is ReplayTextRequest bound &&
                windows.Any(log.In) && windows.Any(guide.In) ? bound : null;

            internal RepeatSearch Preview(ReplayTextPlan plan) => plan != null && log.In(plan.History) ?
                new RepeatSearch(null, plan, null, log, guide) : null;

            public override string ToString() =>
                $"Same log + guide  ·  0x{log.Window.Window.ToInt64():X} → 0x{guide.Window.Window.ToInt64():X}";
        }

        readonly Stopwatch age;
        internal readonly ReplayTextPlan Plan;
        internal readonly SearchSite Source, Index, History, Destination, SavedGuide;
        // After choosing a row, return to this canvas for a new preview.
        // It grants no permission to change either application.
        internal readonly VisionWindowSource SizeCanvas;
        internal readonly string Summary, Route;
        internal bool PickingDestination => Destination == null;
        internal bool CanChangeInput => SizeCanvas == null && Source != null && Destination != null &&
            (Plan.Request.Status || Plan.Request.Calculation != null || Index != null && Plan.Request.Trace);
        internal readonly bool CanUseAnswer, OrderPending, CanCompare, FromExamples;
        internal readonly Document.Match Correctable;
        internal readonly string SearchDescription;
        internal readonly int LinkLine;

        internal RepeatSearch(ReplayTextPlan plan, SearchInput input, SearchSite destination, string summary,
            bool found, Stopwatch started = null, SearchSite savedGuide = null, int linkLine = 0,
            Document.Match correctable = null, VisionWindowSource sizeCanvas = null)
        {
            if (plan.Request.Term != null || plan.Request.Source == null || plan.Teaching)
                throw new ArgumentException("Only a live source can be checked again.");
            Plan = plan;
            Source = input.Source;
            Index = input.Index;
            History = input.History;
            Destination = destination;
            SavedGuide = savedGuide;
            OrderPending = input.OrderPending;
            Correctable = correctable;
            SizeCanvas = sizeCanvas;
            SearchDescription = plan.DescribeValue(input.Value);
            CanUseAnswer = sizeCanvas == null && found && plan.CanUseAnswer;
            LinkLine = found ? linkLine : 0;
            CanCompare = sizeCanvas == null && found && !plan.CountOnly && Source != null && Destination != null;
            age = started ?? Stopwatch.StartNew();
            Summary = summary;
            Route = input.Route(plan);
        }

        internal RepeatSearch(ReplayTextPlan plan, NumberSites sites)
        {
            if (plan.Request.Calculation == null || plan.Request.Trace || !sites.Input.In(plan.Request.Source) ||
                sites.Input.In(sites.Answer.Window)) throw new ArgumentException("Expected a numeric lookup.");
            Plan = plan;
            Source = sites.Input;
            Destination = sites.Answer;
            age = Stopwatch.StartNew();
            FromExamples = true;
            Summary = $"Saved {plan.Request.Calculation.Label} · Try another number";
            Route = $"{plan.Request.SourceName} → {plan.Request.Calculation.Label} → same editor";
        }

        // A live demonstration can lead directly to a destination picker.
        // Re-read the current source and journal, without keeping the example.
        internal RepeatSearch(ReplayTextPlan plan, SearchSite source, SearchSite index, Stopwatch started = null)
        {
            if (!plan.Request.Trace || !plan.LearnedLink || !source.In(plan.Request.Source) ||
                !index.In(plan.Request.Through)) throw new ArgumentException("Expected a live link.");
            age = started ?? Stopwatch.StartNew();
            Plan = plan;
            Source = source;
            Index = index;
            Summary = $"Follow the {plan.Choice.Field} key";
            Route = plan.Request.SourceName + " → journal → choose a destination";
        }

        internal bool Fits(VisionWindowSource target) => age.ElapsedMilliseconds < 60000 && (Destination ?? Index ?? History)?.In(target) == true;

        internal bool CanRead(VisionWindowSource target) => !PickingDestination ? Fits(target) :
            age.ElapsedMilliseconds < 60000 && target != null && !Source.In(target) && Index?.In(target) != true &&
            History?.In(target) != true;

        // Keep the original deadline. Only the newly chosen window lacks a
        // bound control and must be resolved afresh by the UIA worker.
        RepeatSearch(RepeatSearch previous, ReplayTextPlan plan, SearchSite source, SearchSite history,
            SearchSite destination, SearchSite savedGuide = null)
        {
            age = previous?.age ?? Stopwatch.StartNew();
            Plan = plan;
            Source = source;
            Index = previous?.Index;
            History = history;
            Destination = destination;
            SavedGuide = savedGuide;
        }

        // Keep only the already bound sites. Never carry the previous line,
        // placement or follow-up actions through an invalid input.
        RepeatSearch(ReplayTextPlan plan, SearchSite input, SearchSite target, RepeatSearch previous, SearchSite log = null)
            : this(previous, plan, input, previous?.History ?? log, target, previous?.SavedGuide)
        {
            Summary = "Check the input";
            if (plan.Request.FileCode || plan.Request.Status) SearchDescription = plan.DescribeValue(null);
            Route = Plan.Request.SourceName + (Plan.Request.Calculation is ReplayCalculation op ? " → " + op.Label : "") +
                (Plan.Request.Status ? History == null ? " → status" : " → status → guide" :
                    History != null ? " → journal → history → guide" : Index != null ? " → journal → editor" : " → editor");
        }

        internal static RepeatSearch RetryInput(ReplayTextPlan plan, SearchSite input, SearchSite target, SearchSite log) =>
            !plan.Teaching && !plan.Request.Trace && input.In(plan.Request.Source) && !input.In(target.Window) &&
            (log == null ? plan.History == null : plan.Request.Status && log.In(plan.History) &&
                !log.In(input.Window) && !log.In(target.Window)) ? new RepeatSearch(plan, input, target, null, log) : null;

        internal RepeatSearch CorrectInput(VisionWindowSource target, SearchSite checkedInput)
        {
            if (SizeCanvas != null) return null;
            // After New source the value may be invalid on the first read.
            // Keep the freshly verified control, never the old source or value.
            var input = Source ?? checkedInput;
            if (input == null || !input.In(Plan.Request.Source) || checkedInput != null && !input.Same(checkedInput) ||
                PickingDestination || !Fits(target)) return null;
            return new RepeatSearch(Plan, input, Destination, this);
        }

        internal RepeatSearch ReviewHistory(VisionWindowSource target) =>
            OrderPending && Fits(target) ? new RepeatSearch(this, Plan.ReviewHistory(), Source, null, History, Destination) : null;

        internal RepeatSearch NextDocument(VisionWindowSource target)
        {
            if (!Fits(target)) return null;
            if (LinkLine > 0 && Plan.TraceCalculation(target) is ReplayTextPlan trace)
                return new RepeatSearch(trace, Source, Destination, age);
            if (!CanUseAnswer) return null;
            var plan = Plan.UseAnswer(target);
            return plan == null ? null : new RepeatSearch(this, plan, Source, Destination, SavedGuide);
        }

        internal RepeatSearch ChangeInput(ReplayTextRequest.Input kind, VisionWindowSource picked,
            VisionWindowSource target)
        {
            if (!CanChangeInput || !Fits(target) || Destination.In(picked) || SavedGuide?.In(picked) == true) return null;
            var plan = Plan.ChangeInput(kind, picked);
            return plan == null ? null : new RepeatSearch(this, plan, null, History, Destination, SavedGuide);
        }
    }

    // One transient, typed input for a document search. The source is read
    // without activating it. Neither its value nor its identity is a lesson.
    internal sealed partial class SearchInput
    {
        internal readonly string Value;
        internal readonly SearchSite Source, Index, History;
        readonly SearchInput origin;
        readonly byte[] fingerprint, historyFingerprint;
        readonly int matches, line, historyLine, historyCount;
        internal int AnswerLine => historyLine;
        internal bool OrderPending => History != null && Value == null;

        internal RepeatSearch SizeOrder(ReplayTextPlan plan, VisionWindowSource canvas) =>
            historyCount > 1 && plan.Request.Status && plan.Request.From == ReplayTextRequest.Input.ExplorerCode ?
                new RepeatSearch(plan.ReviewHistory(), origin, History, "Which size?", false,
                    correctable: new Document.Match(historyFingerprint, origin), sizeCanvas: canvas) : null;

        SearchInput(string value, SearchSite source = null) { Value = value; Source = source; }

        SearchInput(ReplayCalculation rule, SearchInput number) : this(rule.Apply(number.Value) ??
            throw new Document.Problem(rule.FailureHint(number.Value), number.Source),
            number.Source) => origin = number;

        SearchInput(string key, SearchSite index, byte[] digest,
            SearchInput origin, int matches, int line) : this(key, origin.Source)
        {
            Index = index;
            // Preserve the actual file item and label fingerprint through
            // calculation, lookup and projection, even for equal results.
            this.origin = origin.origin ?? origin;
            fingerprint = digest;
            this.matches = matches;
            this.line = line;
        }

        SearchInput(SearchInput record, SearchSite history, string text, string answer, int atLine, int count)
            : this(answer, record.Index, record.fingerprint, record.origin ?? record, record.matches, record.line)
        {
            History = history;
            historyFingerprint = Document.Fingerprint(text);
            historyLine = atLine;
            historyCount = count;
        }

        internal string Route(ReplayTextPlan plan)
        {
            int n = (origin ?? this).Value.Length;
            string start = plan.Request.From switch
            {
                ReplayTextRequest.Input.Calculator or ReplayTextRequest.Input.ExplorerNumber =>
                    $"{plan.Request.SourceName} · {ReplayTake.Count(n, "digit")}",
                ReplayTextRequest.Input.Selection or ReplayTextRequest.Input.ExplorerCode =>
                    $"{plan.Request.SourceName} · {ReplayTake.Count(n, "character")}",
                _ => origin == null ? "Document" : "Query"
            };
            if (plan.Request.Calculation != null)
            {
                start += " → " + plan.Request.Calculation.Label;
                if (!plan.Request.Trace) return $"{start} → {ReplayTake.Count(Value.Length, "digit")} → Editor";
            }
            if (plan.Request.Status) return OrderPending ? start + " → choose status" :
                History == null ? start + " → status" : $"{start} → status · line {historyLine} → guide";
            if (origin == null) return Source == null ? start : start + " → Editor";
            if (OrderPending) return $"{start} → {plan.Choice.Field} · line {line} → choose a history record";
            if (History != null)
                return $"{start} → {plan.Choice.Field} · line {line} → answer · line {historyLine} → guide";
            if (plan.LearnedLink) return $"{start} → learned lookup · line {line} → exact {plan.Choice.Field} key";
            return $"{start} → {(plan.Last ? "last" : "first")} of {matches} · line {line} → exact {plan.Choice.Field} key";
        }

        internal bool Same(SearchInput other) => SameOrigin(other) && Value == other.Value &&
            (origin ?? this).SameValue(other.origin ?? other);

        bool SameValue(SearchInput other) => Value == other.Value && (item == null ? other.item == null :
            other.item != null && item.SequenceEqual(other.item) && fingerprint.SequenceEqual(other.fingerprint));
        internal bool SameOrigin(SearchInput other) => other != null &&
            (Source == null ? other.Source == null : Source.Same(other.Source)) &&
            (Index == null ? other.Index == null : Index.Same(other.Index) && fingerprint.SequenceEqual(other.fingerprint)) &&
            (History == null ? other.History == null : History.Same(other.History) &&
                historyFingerprint.SequenceEqual(other.historyFingerprint));

        internal static SearchInput Read(ReplayTextPlan plan, VisionWindowSource destination, CancellationToken stop,
            SearchSite sourceSite, SearchSite indexSite, SearchSite historySite)
        {
            var request = plan.Request;
            SearchInput ReadOrigin()
            {
                var origin = ReadSource(request, destination, sourceSite);
                return request.Calculation == null ? origin : new SearchInput(request.Calculation, origin);
            }
            SearchInput record;
            if (request.Trace)
            {
                var index = request.Through;
                var field = plan.Choice?.Field ?? ReplayField.None;
                if (field == ReplayField.None) throw new Document.Problem("Use Teach key to show a reference number first.");
                if (index == null || index.SameWindow(destination) || index.SameWindow(request.Source))
                    throw new Document.Problem("Choose a separate lookup document and destination.");
                record = ReadRecord(plan, ReadOrigin(), index, field, indexSite, stop);
            }
            else record = ReadOrigin();
            var history = plan.History;
            if (history == null) return record;
            if (history.SameWindow(destination) || history.SameWindow(request.Source) || history.SameWindow(request.Through))
                throw new Document.Problem("Choose a separate editor for the guide.");
            stop.ThrowIfCancellationRequested();
            var (root, edit, provider) = Document.Editor(history, Geometry(history, out _));
            var site = new SearchSite(history, edit, root, historySite);
            var text = Document.ReadText(provider.DocumentRange);
            var (count, at, line) = plan.LocateReference(text, record.Value);
            if (count == 0) throw new Document.Problem(plan.Request.Status ?
                "No matching code in the chosen list. Nothing selected." : "No matching record in the history. Nothing selected.",
                record.Source, site);
            // No value may reach the guide until the user teaches an order.
            if (plan.NeedsOrder(count)) return new SearchInput(record, site, text, null, 0, count);
            var answer = plan.ResultRange(text, record.Value, count, at);
            return new SearchInput(record, site, text, text.Substring(answer.Start, answer.Length), line, count);
        }

        static SearchInput ReadRecord(ReplayTextPlan plan, SearchInput origin, VisionWindowSource index,
            ReplayField field, SearchSite indexSite, CancellationToken stop)
        {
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
            if (count == 0) throw new Document.Problem("No matches in the lookup document. Nothing selected.", canCorrectInput: true);
            string key = ReplayReference.Resolve(text, at, origin.Value.Length, field);
            if (key == null)
                throw new Document.Problem($"No single usable {field} reference on line {line}. Nothing selected.");
            return new SearchInput(key, site, Document.Fingerprint(text), origin, count, line);
        }

        internal static TextPatternRange SelectedRange(VisionWindowSource source, System.Drawing.Rectangle client,
            SearchSite expected, out SearchSite site)
        {
            var (root, edit, provider) = Document.Editor(source, client);
            site = new SearchSite(source, edit, root, expected);
            var selection = provider.GetSelection();
            if (selection.Length != 1 || !selection[0].GetBoundingRectangles().Any(r =>
                !r.IsEmpty && r.Width > 0 && r.Height > 0 && edit.Current.BoundingRectangle.IntersectsWith(r)))
                throw new Document.Problem("Select text in the source editor and keep it in view.", site);
            return selection[0];
        }

        static SearchInput ReadSource(ReplayTextRequest request, VisionWindowSource destination, SearchSite expected,
            bool wholeNumber = false)
        {
            if (request.From == ReplayTextRequest.Input.Literal) return new SearchInput(request.Term);
            var source = request.Source;
            if (source == null || destination.SameWindow(source))
                throw new Document.Problem("Use two different windows. Choose the source first.");
            var client = Geometry(source, out _);
            if (request.ExplorerItem)
                return ExplorerValue(source, client, expected, request.FileCode);
            if (request.From == ReplayTextRequest.Input.Selection)
            {
                var selection = SelectedRange(source, client, expected, out var site);
                bool numeric = wholeNumber || request.Calculation != null;
                string selected = selection.GetText(numeric ? 12 : 97);
                string term = numeric ? ReplayCalculation.SelectedNumber(selected) : selected;
                if (numeric && !CompleteSelection(selection, selected, term, ReplayCalculation.Standalone))
                    throw new Document.Problem("Select one complete number of 1–9 digits without a sign, leading zero, decimals or units.", site);
                if (!ReplayTextRequest.Literal(term))
                    throw new Document.Problem("Select a single phrase of 1–96 characters, without quotes or outer spaces.", site);
                if (request.Status && (!ReplayReference.MixedCode(term) ||
                    !CompleteSelection(selection, selected, term, ReplayReference.Bounded)))
                    throw new Document.Problem("Select one complete code with letters and digits, such as B-43.", site);
                return new SearchInput(term, site);
            }

            var display = ReadCalculator(source, client, expected);
            return new SearchInput(display.Number, display.Site);
        }

        static (VisionWindowSource App, AutomationElement Window, SearchSite Site, string Number)
            ReadCalculator(VisionWindowSource source, System.Drawing.Rectangle client, SearchSite expected)
        {
            var app = ReplayTarget.FrameContent(source) ?? source;
            if (!InPackage(app, "Microsoft.WindowsCalculator_8wekyb3d8bbwe"))
                throw new Document.Problem("Choose the standard Windows Calculator as the source.");
            var window = AutomationElement.FromHandle(app.Window);
            var result = CalculatorPart(window, app, client, "CalculatorResults");
            var screen = new SearchSite(app, result, null, expected, source);
            string number = DisplayNumber(result.Current.Name);
            if (number == null)
                throw new Document.Problem("Use a nonnegative integer on the English or Russian Calculator display. No separators.", screen);
            return (app, window, screen, number);
        }

        static AutomationElement CalculatorPart(AutomationElement window, VisionWindowSource app,
            System.Drawing.Rectangle client, string id)
        {
            var parts = window.FindAll(TreeScope.Descendants, new PropertyCondition(AutomationElement.AutomationIdProperty, id));
            if (window.Current.ProcessId != app.Pid || parts.Count != 1)
                throw new Document.Problem(id == "CalculatorExpression" ?
                    "Finish a calculation with = in Standard mode first." :
                    "Open the standard view of Windows Calculator and leave the display visible.");
            var info = parts[0].Current;
            var bounds = info.BoundingRectangle;
            if (info.ProcessId != app.Pid || info.IsOffscreen || info.IsPassword || bounds.IsEmpty ||
                bounds.Width <= 0 || bounds.Height <= 0 ||
                !new Rect(client.X, client.Y, client.Width, client.Height).IntersectsWith(bounds))
                throw new Document.Problem("The Calculator display is not visible.");
            return parts[0];
        }

        // Two independent reads must agree on both controls, the program
        // instance and the example. Only the rule survives the preview.
        internal sealed class CalculationExample
        {
            internal readonly ReplayCalculation Rule;
            readonly SearchSite output, expression;
            readonly string answer;

            internal CalculationExample(VisionWindowSource source)
            {
                using var pixels = new ReplayTarget.Physical();
                var client = Geometry(source, out _);
                var display = ReadCalculator(source, client, null);
                output = display.Site;
                answer = display.Number;
                var line = CalculatorPart(display.Window, display.App, client, "CalculatorExpression");
                expression = new SearchSite(display.App, line, null, null, source);
                Rule = ReplayCalculation.Read(line.Current.Name, answer) ??
                    throw new Document.Problem("Finish one whole-number operation such as 7 × 4 = 28. Use a second number from 1 to 999.");
            }

            internal bool Same(CalculationExample other) => other != null && Rule.Same(other.Rule) &&
                answer == other.answer && output.Same(other.output) && expression.Same(other.expression);
        }

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
        static extern int GetPackageFamilyName(IntPtr process, ref uint length, StringBuilder family);

        internal static bool InPackage(VisionWindowSource app, string name)
        {
            using var process = Process.GetProcessById(app.Pid);
            var family = new StringBuilder(160);
            uint length = (uint)family.Capacity;
            return process.StartTime.ToUniversalTime().ToFileTimeUtc() == app.CreationFileTime &&
                GetPackageFamilyName(process.Handle, ref length, family) == 0 &&
                family.ToString() == name;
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
