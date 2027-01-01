using ReflexCore.Vision;
using System;
using System.Threading;
using System.Windows.Automation.Text;

namespace ReflexCore.Studio;

internal sealed partial class ReplayAppSurface
{
    internal sealed partial class SearchInput
    {
        // Check the adjacent characters, including the digit beyond a decimal
        // point or grouping space. Never read the rest of the source document.
        static bool CompleteNumber(TextPatternRange range, string value)
        {
            if (value.Length > 9) return false;
            var left = range.Clone();
            left.MoveEndpointByRange(TextPatternRangeEndpoint.End, range, TextPatternRangeEndpoint.Start);
            left.MoveEndpointByUnit(TextPatternRangeEndpoint.Start, TextUnit.Character, -2);
            var right = range.Clone();
            right.MoveEndpointByRange(TextPatternRangeEndpoint.Start, range, TextPatternRangeEndpoint.End);
            right.MoveEndpointByUnit(TextPatternRangeEndpoint.End, TextUnit.Character, 2);
            var prefix = left.GetText(9);
            var suffix = right.GetText(9);
            return prefix.Length <= 8 && suffix.Length <= 8 && range.GetText(10) == value &&
                ReplayCalculation.Standalone(prefix + value + suffix, prefix.Length, prefix.Length + value.Length);
        }

        internal sealed class NumberPair
        {
            readonly SearchInput input, answer;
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
                input = ReadSource(Number(source), result, previous?.input.Source, true);
                stop.ThrowIfCancellationRequested();
                answer = ReadSource(Number(result), source, previous?.answer.Source, true);
            }

            internal bool Same(NumberPair other) => input.Same(other.input) && answer.Same(other.answer);
            internal bool Repeated(NumberPair next) => input.Value == next.input.Value;
            internal ReplayCalculation Learn(NumberPair next) =>
                ReplayCalculation.Infer(input.Value, answer.Value, next.input.Value, next.answer.Value);
        }
    }
}
