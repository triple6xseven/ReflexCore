using ReflexCore.Vision;
using System.Drawing;
using System.Linq;
using System.Threading;
using Problem = ReflexCore.Studio.ReplayAppSurface.Document.Problem;

namespace ReflexCore.Studio;

internal sealed partial class ReplayAppSurface
{
    // Next size remembers only which controls supplied the request. A new
    // item, line, preference and scale must all come from a fresh reading.
    internal sealed class SizeSource
    {
        readonly VisionWindowSource editor, explorer;
        readonly SearchSite editorSite, fileSite;

        internal SizeSource(VisionWindowSource editor, VisionWindowSource explorer = null)
        { this.editor = editor; this.explorer = explorer; }

        internal SizeSource(SearchSite text, SearchSite folder) : this(text.Window, folder?.Window)
        { editorSite = text; fileSite = folder; }

        internal bool Present(VisionWindowSource[] windows) =>
            windows.Any(editor.SameWindow) && (explorer == null || windows.Any(explorer.SameWindow));
        internal bool ByFile => explorer != null;

        static Size ReadSelection(VisionWindowSource editor, SearchSite expected, out SearchSite site)
        {
            var range = SearchInput.SelectedRange(editor, Geometry(editor, out _), expected, out site);
            string text = range.GetText(33);
            var size = PaintScale.Requested(text);
            if (size.IsEmpty || !SearchInput.CompleteSelection(range, text, ReplayCalculation.SelectedLine(text),
                PaintScale.WholeSize, PaintScale.SizeContext))
                throw new Problem("Select one complete size such as 320 × 180 px in the editor. Each side must fit 8,192 px and the image must fit 16 MP.", site);
            return size;
        }

        // The preview owns the transient item and document witnesses. Reuse
        // the status lookup's exact code and two-column answer semantics.
        internal sealed class Reading
        {
            internal readonly SizeSource Route;
            internal readonly RepeatSearch Order;
            readonly Size value;
            readonly ReplayTextPlan lookup;
            readonly SearchInput item;
            internal string Description => item == null ? "Editor selection" :
                $"Explorer code → {(Order == null ? "unique" : lookup.Answer == ReplayAnswer.Last ? "last" : "first")} row · line {item.AnswerLine}";

            internal Reading(SizeSource from, VisionWindowSource paint, string folder, CancellationToken stop)
            {
                stop.ThrowIfCancellationRequested();
                if (!from.ByFile)
                {
                    value = ReadSelection(from.editor, from.editorSite, out var site);
                    Route = new SizeSource(site, null);
                    return;
                }
                lookup = ReplayTextRequest.FileRecord(from.explorer).Compose(null)
                    .WithChoice(new ReplayMatchStore(folder).Load()).UseAnswer(from.editor);
                if (lookup == null) throw new Problem("Choose separate windows for the file and size list.");
                item = SearchInput.Read(lookup, paint, stop, from.fileSite, null, from.editorSite);
                Order = item.SizeOrder(lookup, paint);
                if (item.OrderPending) return;
                value = PaintScale.Requested(item.Value);
                Route = new SizeSource(item.History, item.Source);
            }

            // A learned first/last order can be wrong for this list. Keep
            // the exact witnesses for a correction, never try the other row.
            internal string CheckSize(Size canvas, out ReplayCalculation scale)
            {
                scale = null;
                if (item?.OrderPending == true)
                    return "Several sizes for this code. Choose Teach code order and show the first or last size in the list.";
                if (value.IsEmpty)
                    return $"Expected a pixel size beside the file code on line {item.AnswerLine}, such as 320 × 180 px.";
                if (value == canvas) return "Paint already matches the selected size. No resize needed.";
                scale = PaintScale.Fit(canvas, value);
                return scale == null ?
                    "Both sides must use the same whole percentage from 10% to 800%. Check the aspect ratio and pixel sizes." : null;
            }

            internal void Check(VisionWindowSource paint, string folder, CancellationToken stop)
            {
                stop.ThrowIfCancellationRequested();
                if (lookup == null)
                {
                    if (ReadSelection(Route.editor, Route.editorSite, out _) != value)
                        throw new Problem("The selected size changed. Preview the new size first.");
                    return;
                }
                var now = SearchInput.Read(lookup, paint, stop, item.Source, null, item.History);
                if (!item.Same(now) || !lookup.ChoiceCurrent(folder))
                    throw new Problem("The file, size list or code order changed. Preview the size again.");
            }
        }
    }
}
