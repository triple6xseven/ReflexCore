using ReflexCore.Vision;
using System;
using System.Drawing;
using System.Linq;
using System.Threading;
using System.Windows.Automation;
using Rect = System.Windows.Rect;

namespace ReflexCore.Studio;

internal sealed partial class ReplayAppSurface
{
    // This is a separate, explicit demonstration. Clicking History at the
    // right of one app does not teach that every rightmost tab is History.
    // The ordering and identities below live only for this one preview.
    sealed class TabOrder
    {
        readonly int[] group, selected;
        readonly int[][] row;
        internal readonly int Current;
        internal int Count => row.Length;

        internal TabOrder(int[] group, int[] selected, Rect client, (int[] Id, Rect Box)[] headers)
        {
            this.group = group;
            this.selected = selected;
            if (headers.Length is < 2 or > 16) throw BadRow();
            var ordered = headers.OrderBy(h => h.Box.Left).ToArray();
            row = ordered.Select(h => h.Id).ToArray();
            double commonTop = ordered.Max(h => h.Box.Top), commonBottom = ordered.Min(h => h.Box.Bottom);
            for (int i = 0; i < row.Length; ++i)
            {
                var box = ordered[i].Box;
                // Native tabs can overlap a few pixels when selected. The
                // center of every header must identify a single visible tab.
                if (!client.Contains(box) || box.Width < 8 || box.Height < 8 ||
                    commonBottom - commonTop < box.Height / 2 ||
                    row.Take(i).Any(id => id.SequenceEqual(row[i]))) throw BadRow();
                if (i == 0) continue;
                var previous = ordered[i - 1].Box;
                if (previous.Right - box.Left > Math.Min(previous.Width, box.Width) / 4) throw BadRow();
            }
            Current = Array.FindIndex(row, id => id.SequenceEqual(selected));
            if (Current < 0) throw BadRow();
        }

        internal bool Matches(int[] owner, int[] current) => group.SequenceEqual(owner) && selected.SequenceEqual(current);
        internal bool Same(TabOrder other) => other != null && group.SequenceEqual(other.group) &&
            Count == other.Count && row.Select((id, i) => id.SequenceEqual(other.row[i])).All(match => match);
        internal ReplayAppAction Edge(int[] id) => row[0].SequenceEqual(id) ? ReplayAppAction.LeftmostTab :
            row[Count - 1].SequenceEqual(id) ? ReplayAppAction.RightmostTab : throw BadRow();
    }

    static InvalidOperationException BadRow() => new("Expected one visible row of 2 to 16 tabs.");

    internal static void CheckTabOrder()
    {
        int[] Id(int value) => new[] { 44, value };
        (int[], Rect) Header(int index, int left, int top = 4) => (Id(index), new Rect(left, top, 90, 24));
        TabOrder Read(int current, params (int[], Rect)[] row) =>
            new(Id(12), Id(current), new Rect(-300, 0, 300, 56), row);
        var a = Header(1, -294);
        var b = Header(2, -206);
        var c = Header(3, -114);
        var start = Read(2, b, a, c);
        var reached = Read(3, a, c, b);
        if (start.Current != 1 || !start.Same(reached) || start.Matches(Id(12), Id(3)) ||
            start.Edge(Id(1)) != ReplayAppAction.LeftmostTab || start.Edge(Id(3)) != ReplayAppAction.RightmostTab ||
            start.Same(Read(2, a, Header(3, -206), Header(2, -114))) || start.Same(Read(2, a, b)))
            throw BadRow();
        void Reject(Action read)
        {
            try { read(); }
            catch (InvalidOperationException) { return; }
            throw new InvalidOperationException("Accepted an ambiguous tab row.");
        }
        Reject(() => start.Edge(Id(2)));
        Reject(() => Read(2, b));
        Reject(() => Read(3, a, b));
        Reject(() => Read(1, a, Header(1, -206)));
        Reject(() => Read(1, a, Header(2, -261)));
        Reject(() => Read(1, a, Header(2, -206, 31)));
        Reject(() => Read(1, a, Header(2, -88)));
    }

    internal string TabMove => tab?.Order is { } row
        ? $"Tab {row.Current + 1} → {(Action == ReplayAppAction.LeftmostTab ? 1 : row.Count)} of {row.Count}. "
        : "";

    internal static ReplayAppSurface[] ReadTabEdges(VisionWindowSource source, CancellationToken stop)
    {
        using var pixels = new ReplayTarget.Physical();
        return Scan(source, stop, null, out _, true);
    }

    static ReplayAppSurface[] ReadTabRow(AutomationElement root, VisionWindowSource source, Rectangle client,
        uint dpi, int[] rootId, CancellationToken stop, ReplayAppAction? wanted, out AutomationElement candidate)
    {
        candidate = null;
        var groups = root.FindAll(TreeScope.Descendants,
            new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Tab));
        if (groups.Count != 1) throw BadRow();
        var group = groups[0];
        if (group.Current.ProcessId != source.Pid || !group.Current.IsEnabled || group.Current.IsOffscreen ||
            group.Current.IsPassword || group.TryGetCurrentPattern(ScrollPattern.Pattern, out var scroll) &&
            ((ScrollPattern)scroll).Current.HorizontallyScrollable) throw BadRow();
        var active = ((SelectionPattern)group.GetCurrentPattern(SelectionPattern.Pattern)).Current.GetSelection();
        if (active?.Length != 1 || active[0] == null) throw BadRow();
        stop.ThrowIfCancellationRequested();
        var cache = new CacheRequest();
        foreach (var prop in new[] { AutomationElement.ProcessIdProperty, AutomationElement.IsEnabledProperty,
            AutomationElement.IsOffscreenProperty, AutomationElement.IsPasswordProperty,
            AutomationElement.BoundingRectangleProperty }) cache.Add(prop);
        AutomationElementCollection items;
        using (cache.Activate()) items = group.FindAll(TreeScope.Descendants,
            new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.TabItem));
        if (items.Count is < 2 or > 16) throw BadRow();
        var visible = items.Cast<AutomationElement>().Select(item =>
        {
            stop.ThrowIfCancellationRequested();
            var info = item.Cached;
            if (!info.IsEnabled || info.IsOffscreen || info.IsPassword || info.ProcessId != source.Pid)
                throw BadRow();
            return (Item: item, Id: Identity(item), Box: info.BoundingRectangle);
        }).OrderBy(h => h.Box.Left).ToArray();
        var order = new TabOrder(Identity(group), Identity(active[0]),
            new Rect(client.X, client.Y, client.Width, client.Height), visible.Select(h => (h.Id, h.Box)).ToArray());
        var edges = new ReplayAppSurface[2];
        for (int i = 0; i < 2; ++i)
        {
            stop.ThrowIfCancellationRequested();
            var end = visible[i == 0 ? 0 : visible.Length - 1];
            var edge = Observe(source, client, dpi, rootId, end.Item, false, out _, order);
            if (edge == null || !edge.IsTab || edge.Action != order.Edge(end.Id) ||
                end.Item.Current.BoundingRectangle != end.Box) throw BadRow();
            edges[i] = edge;
            if (edge.Action == wanted) candidate = end.Item;
        }
        return edges;
    }
}
