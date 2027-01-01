using ReflexCore.Vision;
using System;
using System.Threading;
using System.Windows.Automation.Text;

namespace ReflexCore.Studio;

internal sealed partial class ReplayAppSurface
{
    // The handoff can outlive the lesson preview. Pass on the readers and
    // the tabs they checked, never the examples or an approved selection.
    internal sealed class NumberSites
    {
        internal readonly ReplayTextRequest.Input Kind;
        internal readonly SearchSite Input, Answer;

        internal NumberSites(ReplayTextRequest.Input kind, SearchSite input, SearchSite answer)
        { Kind = kind; Input = input; Answer = answer; }

        internal RepeatSearch Next(ReplayCalculation saved, ReplayAppMemory memory, ReplayMatchChoice choice)
        {
            if (choice == null || !ReplayTarget.IsEditor(Answer.Window) || Input.In(Answer.Window)) return null;
            var request = ReplayTextRequest.Calculate(Kind, saved).Bind(Input.Window);
            var plan = request.Compose(memory)?.WithChoice(choice);
            return plan == null ? null : new RepeatSearch(plan, this);
        }
    }

    internal sealed partial class SearchInput
    {
        // Check the adjacent characters, including the digit beyond a decimal
        // point or grouping space. Never read the rest of the source document.
        static bool CompleteSelection(TextPatternRange range, string selected, string value, bool code)
        {
            if (value == null || code && !ReplayReference.MixedCode(value)) return false;
            var left = range.Clone();
            left.MoveEndpointByRange(TextPatternRangeEndpoint.End, range, TextPatternRangeEndpoint.Start);
            left.MoveEndpointByUnit(TextPatternRangeEndpoint.Start, TextUnit.Character, -2);
            var right = range.Clone();
            right.MoveEndpointByRange(TextPatternRangeEndpoint.Start, range, TextPatternRangeEndpoint.End);
            right.MoveEndpointByUnit(TextPatternRangeEndpoint.End, TextUnit.Character, 2);
            var prefix = left.GetText(9);
            var suffix = right.GetText(9);
            if (prefix.Length > 8 || suffix.Length > 8 || range.GetText(selected.Length + 1) != selected) return false;
            // Check the boundary in the original range, including any newline.
            string context = prefix + selected + suffix;
            int end = prefix.Length + value.Length;
            return code ? ReplayReference.Bounded(context, prefix.Length, end) :
                ReplayCalculation.Standalone(context, prefix.Length, end);
        }

        internal sealed class NumberPair
        {
            readonly SearchInput input, answer;
            internal readonly NumberSites Sites;
            internal VisionWindowSource Window => input.Source.Window;
            internal int Options => ReplayCalculation.Candidates(input.Value, answer.Value).Length;

            static ReplayTextRequest Number(VisionWindowSource window)
            {
                var kind = ReplayTarget.ExplorerCandidate(window) ? ReplayTextRequest.Input.ExplorerNumber :
                    ReplayTarget.IsEditor(window) ? ReplayTextRequest.Input.Selection : ReplayTextRequest.Input.Calculator;
                return ReplayTextRequest.LiveLink(kind, false).Bind(window);
            }

            internal NumberPair(VisionWindowSource source, VisionWindowSource result, NumberPair previous,
                CancellationToken stop)
            {
                using var pixels = new ReplayTarget.Physical();
                var request = Number(source);
                input = ReadSource(request, result, previous?.input.Source, true);
                stop.ThrowIfCancellationRequested();
                answer = ReadSource(Number(result), source, previous?.answer.Source, true);
                Sites = new NumberSites(request.From, input.Source, answer.Source);
            }

            internal bool Same(NumberPair other) => input.Same(other.input) && answer.Same(other.answer);
            internal bool Repeated(NumberPair next) => input.Value == next.input.Value;
            internal ReplayCalculation Learn(NumberPair next) =>
                ReplayCalculation.Infer(input.Value, answer.Value, next.input.Value, next.answer.Value);
        }
    }
}
