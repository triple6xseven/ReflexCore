using ReflexCore.Vision;
using System;
using System.Drawing;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Windows.Automation;
using System.Windows.Automation.Text;
using Rect = System.Windows.Rect;

namespace ReflexCore.Studio;

internal sealed partial class ReplayAppSurface
{
    // Providers and document text live on the existing UIA worker for one
    // observation only. Retain the identity and digest just for this preview.
    internal sealed class Document
    {
        const int Limit = 128 * 1024;
        readonly int[] root;
        readonly SearchSite destination, savedGuide;
        readonly uint dpi;
        readonly Rectangle client;
        readonly Rect bounds;
        readonly byte[] digest;
        readonly int count, offset, line, length, selectionStart = -1, selectionLength;
        readonly string guideIssue;
        readonly SearchInput input;
        internal readonly ReplayTextPlan Plan;
        internal readonly bool Selected, Visible;
        internal readonly bool? Direction;
        internal readonly bool TeachingCode;
        internal string SearchDescription => Plan.DescribeValue(input.Value);
        internal readonly ReplayField Field;
        internal readonly ReplayLinkRule Rules;
        internal readonly ReplayAnswer Answer;
        readonly Rect selectionBox;
        internal bool NeedsOrder => Plan.NeedsOrder(count);
        internal bool CanShow => count > 0 && !Plan.CountOnly && !NeedsOrder && !(Selected && Visible);
        internal readonly bool CanTeachAnswer;
        // A completed lookup keeps no input text or approved UIA range.
        // The two digests are only for a correction during the repeat offer.
        internal sealed class Match
        {
            readonly byte[] document, term;
            internal Match(byte[] digest, SearchInput input) { document = digest; term = input.CorrectionKey(); }
            internal bool Same(Match other) => other != null &&
                document.SequenceEqual(other.document) && term.SequenceEqual(other.term);
        }
        internal readonly Match Correctable;
        internal readonly int LinkLine;
        internal string RevealLabel => Plan.History != null ? "Show explanation" :
            Plan.Request.Status ? "Show status" : Plan.Answer == ReplayAnswer.None ? "Show match" : "Show answer";
        internal string Summary => input.OrderPending ? Plan.Request.Status ? "Which status?" : "Which history record?" :
            guideIssue != null ? "Check the guide" : Plan.History != null ?
            (count == 0 ? "No guide entry" : $"Explanation · line {line}") :
            NeedsOrder ? $"{count} records · which answer?" :
            count == 0 ? "No matches" : Plan.CountOnly ? (count == 1 ? "1 match" : $"{count} matches") :
            (Plan.Request.Status ? "Status · " : Plan.Answer == ReplayAnswer.None ? "" : "Answer · ") +
            $"{((Plan.ExactOrder(input.Value) ?? Plan.DestinationLast) ? "Last" : "First")} of {count} · line {line}";
        internal string CorrectionHint => Plan.Request.Status ?
            "Ready · Drag over the full status beside the first or last copy of the code." : Plan.CanCorrectCode(input.Value) ?
            "Ready · Drag over the first or last complete code you wanted." :
            $"Ready · Drag over the {(Plan.Last ? "first" : "last")} copy of this result.";
        internal string Route => input.Route(Plan);
        internal RepeatSearch Repeat(System.Diagnostics.Stopwatch started = null) => Plan.Request.Source == null ? null :
            new RepeatSearch(Plan, input, destination, Summary, count > 0 && !NeedsOrder, started, savedGuide, LinkLine, Correctable);
        internal RepeatSearch Follow(VisionWindowSource journal, ReplayMatchChoice saved) =>
            input.Source == null ? null : new RepeatSearch(Plan.Follow(journal, saved), input.Source, destination);
        internal RepeatSearch RecheckLesson(ReplayMatchChoice saved, VisionWindowSource sizeCanvas) =>
            input.Source == null ? null : new RepeatSearch(Plan.WithChoice(saved), input, destination,
                Plan.Request.Trace ? "Answer learned" : TeachingCode ? saved.CodeDescription : saved.Description, true,
                savedGuide: savedGuide, sizeCanvas: sizeCanvas);
        internal string PreviewText => guideIssue != null ?
            guideIssue + " Nothing selected. Correct the guide or change the input, then use Check again." : input.OrderPending ?
            Plan.Request.Status ? "Several statuses. Choose Review status to teach the order and return to this guide. Nothing selected." :
                "Several records. Choose Review history to teach the order and return to this guide. Nothing selected." :
            NeedsOrder && Plan.Request.Status ?
            "Multiple records. Choose Teach code order and show the first or last status. Nothing selected." : NeedsOrder ?
            "Your example had one record. Choose Teach order to show the answer beside the first or last key. Nothing selected." :
            (Plan.Request.Trace || Plan.History != null ? Route + ". " : "") + $"{Summary}. {SearchDescription}. " +
            (CanShow ? $"{RevealLabel} selects text without editing." : !Plan.CountOnly && count != 0 ? "Already selected." : "Read only.");

        internal sealed class Problem : InvalidOperationException
        {
            internal readonly bool CanCorrectInput;
            internal readonly SearchSite InputSite, LogSite;
            internal RepeatSearch Retry;
            internal Problem(string hint, bool canCorrectInput = false) : base(hint) => CanCorrectInput = canCorrectInput;
            internal Problem(string hint, SearchSite input, SearchSite log = null) : this(hint, true)
            { InputSite = input; LogSite = log; }
        }

        static bool TextEditor(string name) =>
            name == "RichTextBox" || name.StartsWith("RichEdit", StringComparison.OrdinalIgnoreCase) ||
            name.StartsWith("WindowsForms10.RichEdit", StringComparison.OrdinalIgnoreCase);

        internal static string ReadText(TextPatternRange range)
        {
            var value = range.GetText(Limit + 1);
            if (value == null || value.Length > Limit) throw new Problem("Choose a text document up to 131,072 characters.");
            return value;
        }

        internal static byte[] Fingerprint(string value)
        {
            using var hash = SHA256.Create();
            return hash.ComputeHash(Encoding.Unicode.GetBytes(value));
        }

        // A provider's character units can differ from UTF-16 offsets, e.g.
        // for CRLF and combining marks. Verify both the prefix and selection.
        static int Offset(TextPatternRange full, TextPatternRange range, string value)
        {
            var prefix = full.Clone();
            prefix.MoveEndpointByRange(TextPatternRangeEndpoint.End, range, TextPatternRangeEndpoint.Start);
            var prior = ReadText(prefix);
            if (!value.StartsWith(prior, StringComparison.Ordinal)) throw new Problem("The text changed. Preview again.");
            return prior.Length;
        }

        static bool IsMatch(TextPatternRange full, TextPatternRange range, string value, int at, int length) =>
            Offset(full, range, value) == at && range.GetText(length + 1) == value.Substring(at, length);

        TextPatternRange Resolve(TextPatternRange full, string value, CancellationToken stop)
        {
            string literal = value.Substring(offset, length);
            var hit = full.FindText(literal, Plan.DestinationLast, false);
            if (hit != null && IsMatch(full, hit, value, offset, length)) return hit;
            // A whole word may be behind thousands of rejected fragments.
            // Seek to the measured offset rather than walking every fragment.
            // Correct for character units that span multiple UTF-16 code units.
            var suffix = full.Clone();
            int position = 0;
            for (int i = 0; i < 8; ++i)
            {
                stop.ThrowIfCancellationRequested();
                if (position == offset)
                {
                    hit = suffix.FindText(literal, false, false);
                    if (hit != null && IsMatch(full, hit, value, offset, length)) return hit;
                    break;
                }
                if (suffix.MoveEndpointByUnit(TextPatternRangeEndpoint.Start, TextUnit.Character, offset - position) == 0) break;
                position = Offset(full, suffix, value);
            }
            throw new Problem("Windows could not locate the exact text range. No selection sent.");
        }

        Document(ReplayTextPlan plan, SearchInput input, int[] rootId, SearchSite site, Rectangle client, uint dpi, Rect bounds,
                 string value, TextPattern provider, TextPatternRange full, bool teachingAnswer, SearchSite savedGuide,
                 Match correction, bool sizeOrder)
        {
            Plan = plan;
            this.input = input;
            root = rootId;
            destination = site;
            this.savedGuide = savedGuide;
            this.client = client;
            this.dpi = dpi;
            this.bounds = bounds;
            digest = Fingerprint(value);
            if (input.OrderPending) return;
            if (plan.History != null)
            {
                (offset, length, line, guideIssue) = plan.Definition(value, input.Value);
                if (length == 0) return;
                count = 1;
            }
            else if (!plan.Teaching)
            {
                (count, offset, line) = plan.Request.Trace ? plan.LocateReference(value, input.Value) :
                    plan.LocateValue(value, input.Value);
                if (count > 1 && input.Source != null &&
                    (plan.Request.Destination == ReplayTextRequest.Target.Preferred || plan.Request.Status))
                    Correctable = new Match(digest, input);
                if (correction != null && !correction.Same(Correctable))
                    throw new Problem("The input or document changed. Nothing learned.", canCorrectInput: true);
                if (count == 0 || plan.CountOnly) return;
                LinkLine = plan.CalculationLinkLine(value, input.Value);
                bool offered = plan.OffersAnswer(value, input.Value, count, offset);
                CanTeachAnswer = !teachingAnswer && offered;
                // A tie can only produce a demonstration. Keep the document
                // identity and caret evidence, but do not construct a range.
                if (!NeedsOrder || !offered && !plan.Request.Status)
                    (offset, length) = plan.ResultRange(value, input.Value, count, offset);
            }
            if (provider.SupportedTextSelection == SupportedTextSelection.None)
                throw new Problem("The editor does not support selecting a match. Try Count instead.");
            var selection = provider.GetSelection();
            if (selection.Length > 1) throw new Problem("Leave just one selection in the editor.");
            if (selection.Length == 0) return;
            selectionStart = Offset(full, selection[0], value);
            string selected = ReadText(selection[0]);
            selectionLength = selected.Length;
            if (selectionLength > value.Length - selectionStart ||
                string.CompareOrdinal(value, selectionStart, selected, 0, selectionLength) != 0)
                throw new Problem("The selection changed. Preview again.");
            if (plan.Teaching || teachingAnswer || correction != null)
            {
                if (correction != null)
                {
                    Direction = plan.CorrectionOf(value, input.Value, selectionStart, selectionLength);
                    if (Direction == null)
                    {
                        Direction = sizeOrder ? plan.SizeCorrection(value, input.Value, selectionStart, selectionLength) :
                            plan.CodeCorrection(value, input.Value, selectionStart, selectionLength);
                        TeachingCode = Direction.HasValue;
                    }
                }
                else if (teachingAnswer) Answer = plan.AnswerOf(value, input.Value, selectionStart, selectionLength);
                else if (plan.TeachingField)
                {
                    Field = ReplayReference.Infer(value, selectionStart, selectionLength);
                    if (plan.Request.TeachLink) Rules = plan.Explain(value, input.Value, selectionStart, selectionLength, Field);
                }
                else Direction = plan.DirectionOf(value, selectionStart, selectionLength);
                if (Direction.HasValue || Field != ReplayField.None || Answer != ReplayAnswer.None)
                {
                    var boxes = selection[0].GetBoundingRectangles().Where(r => !r.IsEmpty && r.Width > 0 &&
                        r.Height > 0 && bounds.Contains(r)).Take(2).ToArray();
                    if (boxes.Length == 1) selectionBox = boxes[0];
                }
                return;
            }
            Selected = !NeedsOrder && selectionStart == offset && selectionLength == length;
            Visible = Selected && selection[0].GetBoundingRectangles().Any(r => !r.IsEmpty && r.Width > 0 && r.Height > 0 &&
                bounds.IntersectsWith(r));
        }

        internal bool Same(Document other) => SameTarget(other) && input.Same(other.input);
        bool SameTarget(Document other, Point shift = default)
        {
            if (other == null || Plan != other.Plan || dpi != other.dpi) return false;
            var area = client;
            var editor = bounds;
            area.Offset(shift);
            editor.Offset(shift.X, shift.Y);
            return area == other.client && editor == other.bounds && root.SequenceEqual(other.root) &&
                destination.Same(other.destination) && digest.SequenceEqual(other.digest);
        }

        // Only a verified placement may translate the document and its editor.
        // Changing the tab, text, source, scale or selection still invalidates it.
        internal bool StillShowing(Document other, Point shift = default) =>
            SameTarget(other, shift) && input.Same(other.input) && SameSelection(other) && other.Selected && other.Visible;

        internal bool SameSelection(Document other) => other != null && selectionStart == other.selectionStart &&
            selectionLength == other.selectionLength;

        internal bool Inside(ReplayStep step) => step != null && bounds.Contains(client.X + step.X, client.Y + step.Y);

        internal bool Demonstrated(ReplayStep start, ReplayStep end)
        {
            if (selectionBox.Width <= 0 || !Inside(start) || !Inside(end)) return false;
            double left = client.X + Math.Min(start.X, end.X), right = client.X + Math.Max(start.X, end.X);
            double tolerance = Math.Min(16, 8 * dpi / 96d);
            bool OnLine(int y) => client.Y + y >= selectionBox.Top - tolerance && client.Y + y <= selectionBox.Bottom + tolerance;
            return right - left > 3 && OnLine(start.Y) && OnLine(end.Y) &&
                Math.Abs(left - selectionBox.Left) <= tolerance && Math.Abs(right - selectionBox.Right) <= tolerance;
        }

        internal static int[] ActiveTab(AutomationElement root)
        {
            var tabs = root.FindAll(TreeScope.Descendants, new AndCondition(
                new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.TabItem),
                new PropertyCondition(SelectionItemPattern.IsSelectedProperty, true)));
            if (tabs.Count > 1) throw new Problem("Choose an editor with one active tab.");
            return tabs.Count == 0 ? Array.Empty<int>() : Identity(tabs[0]);
        }

        internal static (AutomationElement Root, AutomationElement Edit, TextPattern Provider) Editor(
            VisionWindowSource source, Rectangle client)
        {
            var root = AutomationElement.FromHandle(source.Window);
            if (root.Current.ProcessId != source.Pid ||
                root.Current.NativeWindowHandle != unchecked((int)source.Window.ToInt64()))
                throw new Problem("The chosen window changed. Choose it again.");
            var controls = root.FindAll(TreeScope.Descendants,
                new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Document));
            var candidates = controls.Cast<AutomationElement>().Where(c => !c.Current.IsOffscreen).Take(2).ToArray();
            if (candidates.Length != 1) throw new Problem("Show one text document in the selected window.");
            var edit = candidates[0];
            var info = edit.Current;
            var bounds = info.BoundingRectangle;
            if (info.ProcessId != source.Pid || !info.IsEnabled || info.IsPassword || !TextEditor(info.ClassName) ||
                bounds.IsEmpty || bounds.Width < 8 || bounds.Height < 8 ||
                !new Rect(client.X, client.Y, client.Width, client.Height).Contains(bounds) ||
                !edit.TryGetCurrentPattern(TextPattern.Pattern, out object pattern))
                throw new Problem("Choose a visible local text editor with Windows text support.");
            return (root, edit, (TextPattern)pattern);
        }

        internal static Document Read(VisionWindowSource source, ReplayTextPlan plan, CancellationToken stop,
                                      Document approved = null, uint mark = 0, Action dispatching = null, RepeatSearch repeat = null,
                                      Document answerExample = null, bool correcting = false)
        {
            using var pixels = new ReplayTarget.Physical();
            if (answerExample != null && (approved != null || !answerExample.CanTeachAnswer || answerExample.Plan != plan))
                throw new Problem("Preview a linked record first.");
            var expected = approved ?? answerExample;
            if (repeat != null && (!repeat.CanRead(source) || repeat.Plan != plan || expected != null))
                throw new Problem("The previous search expired. Choose the windows again.");
            if (correcting && repeat?.Correctable == null) throw new Problem("Check the matches again.");
            SearchInput input;
            try
            {
                input = SearchInput.Read(plan, source, stop, repeat?.Source ?? expected?.input.Source,
                    repeat?.Index ?? expected?.input.Index, repeat?.History ?? expected?.input.History);
            }
            catch (Problem error) when (error.InputSite != null && repeat == null && expected == null &&
                plan.Request.Source != null && !plan.Teaching && !plan.Request.Trace)
            {
                // Bind even on the first invalid input. Keep tab/control IDs,
                // without reading the unused log or guide text.
                SearchSite Bind(VisionWindowSource window)
                {
                    if (window == null) return null;
                    stop.ThrowIfCancellationRequested();
                    var (frame, control, _) = Editor(window, Geometry(window, out _));
                    return new SearchSite(window, control, frame, null);
                }
                error.Retry = RepeatSearch.RetryInput(plan, error.InputSite, Bind(source), error.LogSite ?? Bind(plan.History));
                throw;
            }
            if (expected != null && !expected.input.SameOrigin(input))
                throw new Problem("The source window, control or tab changed. Choose it again.");
            stop.ThrowIfCancellationRequested();
            var client = Geometry(source, out uint dpi);
            var (root, edit, provider) = Editor(source, client);
            var site = new SearchSite(source, edit, root, repeat?.Destination ?? expected?.destination);
            var bounds = edit.Current.BoundingRectangle;
            stop.ThrowIfCancellationRequested();
            var full = provider.DocumentRange;
            var value = input.OrderPending ? "" : ReadText(full);
            var current = new Document(plan, input, Identity(root), site, client, dpi, bounds, value, provider, full,
                answerExample != null, repeat?.SavedGuide ?? expected?.savedGuide, correcting ? repeat.Correctable : null,
                repeat?.SizeCanvas != null);
            if (answerExample != null && !answerExample.Same(current))
                throw new Problem("The source, journal or result changed. Nothing learned.");
            if (approved == null) return current;
            if (dispatching == null || !approved.CanShow || !approved.SameTarget(current)) return null;
            // A new value in the same source can only become a new preview.
            // Never reuse approval, even when both hits have the same location.
            if (!approved.input.Same(input)) return current;
            if (!approved.SameSelection(current) || !current.CanShow) return null;
            var range = current.Resolve(full, value, stop);
            var point = new Point((int)(bounds.Left + bounds.Width / 2), (int)(bounds.Top + bounds.Height / 2));
            bool Ready() => !stop.IsCancellationRequested && mark != 0 && !ControlWindow.Escape &&
                ControlWindow.InputMark() == mark && ReplayTarget.AppFocus(source, ReplayTarget.Front) &&
                ReplayTarget.SurfaceAt(source.Window, source.Pid, point) != 0;
            // The upstream windows may take longer to read than the target.
            // Validate the final tab and range after that work, just before selection.
            if (!Ready() || !input.Same(SearchInput.Read(plan, source, stop, input.Source, input.Index, input.History)) ||
                !Ready() || edit.Current.IsPassword || edit.Current.IsOffscreen || edit.Current.BoundingRectangle != bounds ||
                Geometry(source, out uint now) != client || dpi != now || !site.OnTab(root) ||
                ReadText(provider.DocumentRange) != value ||
                !IsMatch(provider.DocumentRange, range, value, current.offset, current.length) || !Ready()) return null;

            // Both calls affect selection or view only. Never type, replace,
            // copy or paste. A changed input mark cancels the optional reveal.
            dispatching();
            if (!current.Selected) range.Select();
            if (Ready() && !range.GetBoundingRectangles().Any(r => !r.IsEmpty && r.IntersectsWith(bounds)))
            {
                var selected = provider.GetSelection();
                if (selected.Length == 1 && range.Compare(selected[0]) &&
                    ReadText(provider.DocumentRange) == value && Ready()) range.ScrollIntoView(true);
            }
            return current;
        }
    }
}
