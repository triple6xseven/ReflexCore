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

        SizeSource(SearchSite text, SearchSite folder) : this(text.Window, folder?.Window)
        { editorSite = text; fileSite = folder; }

        internal bool Present(VisionWindowSource[] windows) =>
            windows.Any(editor.SameWindow) && (explorer == null || windows.Any(explorer.SameWindow));
        internal bool ByFile => explorer != null;

        static Size ReadSelection(VisionWindowSource editor, SearchSite expected, out SearchSite site)
        {
            var range = SearchInput.SelectedRange(editor, Geometry(editor, out _), expected, out site);
            string text = range.GetText(33);
            var size = PaintScale.Requested(text);
            if (size.IsEmpty || !SearchInput.CompleteSelection(range, text, ReplayCalculation.SelectedLine(text), PaintScale.WholeSize))
                throw new Problem("Select one complete size such as 320 × 180 px in the editor. Each side must fit 8,192 px and the image must fit 16 MP.");
            return size;
        }

        // The preview owns the transient item and document witnesses. Reuse
        // the status lookup's exact code and two-column answer semantics.
        internal sealed class Reading
        {
            internal readonly SizeSource Route;
            internal readonly Size Value;
            readonly ReplayTextPlan lookup;
            readonly SearchInput item;
            internal string Description => item == null ? "Editor selection" :
                $"Explorer code → {lookup.Answer switch { ReplayAnswer.First => "first", ReplayAnswer.Last => "last", _ => "unique" }} row · line {item.AnswerLine}";

            internal Reading(SizeSource from, VisionWindowSource paint, string folder, CancellationToken stop)
            {
                stop.ThrowIfCancellationRequested();
                if (!from.ByFile)
                {
                    Value = ReadSelection(from.editor, from.editorSite, out var site);
                    Route = new SizeSource(site, null);
                    return;
                }
                lookup = ReplayTextRequest.FileRecord(from.explorer).Compose(null)
                    .WithChoice(new ReplayMatchStore(folder).Load()).UseAnswer(from.editor);
                if (lookup == null) throw new Problem("Choose separate windows for the file and size list.");
                item = SearchInput.Read(lookup, paint, stop, from.fileSite, null, from.editorSite);
                if (item.OrderPending)
                    throw new Problem("Several records for this code. Use File status → Teach code order to choose first or last, then request Size by file again.");
                Value = PaintScale.Requested(item.Value);
                if (Value.IsEmpty)
                    throw new Problem($"Expected a pixel size beside the file code on line {item.AnswerLine}, such as 320 × 180 px.");
                Route = new SizeSource(item.History, item.Source);
            }

            internal void Check(VisionWindowSource paint, string folder, CancellationToken stop)
            {
                stop.ThrowIfCancellationRequested();
                if (lookup == null)
                {
                    if (ReadSelection(Route.editor, Route.editorSite, out _) != Value)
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
