using ReflexCore.Vision;
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Automation;

namespace ReflexCore.Studio;

// Worker-only UIA access. A snapshot holds neither a live provider nor any
// text from the app. A new target always needs its own observation.
internal sealed partial class ReplayAppSurface
{
    internal readonly ReplayAppAction Action;
    internal readonly bool Checked, Enabled;
    internal readonly double Percent;
    readonly VisionWindowSource source;
    readonly Rectangle client, area;
    readonly uint dpi;
    readonly int[] rootId, controlId;
    readonly ControlType role;
    readonly TabBinding tab;
    TabBinding settingsHost;
    internal bool IsTab => tab != null;
    internal bool OnSettingsPage => settingsHost != null;

    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr window, ref Point point);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr window, uint mode);

    ReplayAppSurface(VisionWindowSource source, Rectangle client, uint dpi, int[] rootId,
        int[] controlId, ControlType role, Rectangle area, ReplayAppAction action, bool value, double percent, TabBinding tab,
        bool enabled)
    {
        this.source = source;
        this.client = client;
        this.dpi = dpi;
        this.rootId = rootId;
        this.controlId = controlId;
        this.role = role;
        this.area = area;
        this.tab = tab;
        Action = action;
        Enabled = enabled;
        Checked = value;
        Percent = percent;
    }

    internal bool Hit(int x, int y) => Enabled && area.Contains(x, y);

    internal bool UnderNotice(System.Windows.Rect popup) => Enabled && Action != ReplayAppAction.Scroll &&
        popup.IntersectsWith(new System.Windows.Rect(client.Left + area.Left, client.Top + area.Top, area.Width, area.Height));

    internal bool Same(ReplayAppSurface other) => other != null && Action == other.Action && Enabled == other.Enabled &&
        (settingsHost == null ? !other.OnSettingsPage : settingsHost.SameSelection(other.settingsHost)) &&
        source.SameWindow(other.source) && role == other.role && dpi == other.dpi &&
        client == other.client && rootId.SequenceEqual(other.rootId) && controlId.SequenceEqual(other.controlId) &&
        // The selected header can expand on selection. Its pre-dispatch bounds
        // are checked separately, while readback follows the same tab identity.
        (tab == null ? area == other.area : tab.InGroup(other.tab) && tab.Header == other.tab.Header);

    static readonly (string Caption, ReplayAppAction Action)[] Headers =
    {
        ("Preview", ReplayAppAction.PreviewTab), ("Предпросмотр", ReplayAppAction.PreviewTab),
        ("Предварительный просмотр", ReplayAppAction.PreviewTab),
        ("Settings", ReplayAppAction.SettingsTab), ("Настройки", ReplayAppAction.SettingsTab),
        ("Параметры", ReplayAppAction.SettingsTab), ("History", ReplayAppAction.HistoryTab),
        ("История", ReplayAppAction.HistoryTab)
    };

    // Keep only an index into the closed vocabulary and short-lived provider
    // identities. The old selection can be an unrelated, unnamed page.
    sealed class TabBinding
    {
        internal readonly int Header;
        readonly int[] group, selected;
        internal readonly TabOrder Order;
        internal bool InGroup(TabBinding other) => other != null && group.SequenceEqual(other.group) &&
            (Order == null ? other.Order == null : Order.Same(other.Order));
        internal bool SameSelection(TabBinding other) => InGroup(other) && selected.SequenceEqual(other.selected);

        // WPF nests content under the selected TabItem. Native tab controls
        // can expose a visible page pane directly under the Tab instead.
        internal bool Hosts(AutomationElement item, int pid)
        {
            bool selectedItem = false, page = false;
            for (int depth = 0; depth < 10; depth++)
            {
                item = TreeWalker.ControlViewWalker.GetParent(item);
                if (item == null || item.Current.ProcessId != pid) return false;
                var role = item.Current.ControlType;
                if (role == ControlType.Window || item.Current.IsOffscreen) return false;
                if (role == ControlType.Tab) return (selectedItem || page) && group.SequenceEqual(Identity(item));
                if (role == ControlType.TabItem)
                {
                    if (selectedItem || !selected.SequenceEqual(Identity(item))) return false;
                    selectedItem = true;
                }
                page = role == ControlType.Pane;
            }
            return false;
        }

        static bool InContainer(AutomationElement item, AutomationElement container, int pid)
        {
            for (int depth = 0; depth < 8; depth++)
            {
                item = TreeWalker.ControlViewWalker.GetParent(item);
                if (item == null || item.Current.ProcessId != pid) return false;
                if (item.Current.ControlType == ControlType.Tab) return Automation.Compare(item, container);
                if (item.Current.ControlType == ControlType.Window) return false;
            }
            return false;
        }

        internal TabBinding(AutomationElement item, SelectionItemPattern selection, int pid, bool active, TabOrder order)
        {
            Order = order;
            if (order == null)
            {
                string name = item.Current.Name;
                Header = Array.FindIndex(Headers, h => string.Equals(name, h.Caption, StringComparison.OrdinalIgnoreCase));
                if (Header < 0) throw new InvalidOperationException("The tab label changed.");
            }
            var container = selection.Current.SelectionContainer;
            if (container == null || container.Current.ProcessId != pid ||
                container.Current.ControlType != ControlType.Tab || !container.Current.IsEnabled ||
                container.Current.IsOffscreen || container.Current.IsPassword || !InContainer(item, container, pid))
                throw new InvalidOperationException("The tab group changed or is unavailable.");
            group = Identity(container);
            var state = ((SelectionPattern)container.GetCurrentPattern(SelectionPattern.Pattern)).Current;
            if (state.CanSelectMultiple) throw new InvalidOperationException("Choose a single-selection tab group.");
            var chosen = state.GetSelection();
            if (chosen?.Length != 1 || chosen[0] == null || chosen[0].Current.ProcessId != pid ||
                chosen[0].Current.ControlType != ControlType.TabItem || !InContainer(chosen[0], container, pid) ||
                Automation.Compare(chosen[0], item) != active)
                throw new InvalidOperationException("The selected tab is ambiguous.");
            selected = Identity(chosen[0]);
            if (order != null && !order.Matches(group, selected))
                throw new InvalidOperationException("The tab order or selection changed.");
        }
    }

    // Exact captions only. In particular "Word wrap" changes document layout.
    static ReplayAppAction? Option(string caption) => caption?.Length <= 80 ? caption.Trim().ToUpperInvariant() switch
    {
        "MATCH CASE" or "MATCH CASE (ALT+C)" or "CASE SENSITIVE" or "УЧИТЫВАТЬ РЕГИСТР" or
        "С УЧЕТОМ РЕГИСТРА" or "С УЧЁТОМ РЕГИСТРА" => ReplayAppAction.MatchCase,
        "MATCH WHOLE WORD" or "MATCH WHOLE WORD (ALT+W)" or "MATCH WHOLE WORD ONLY" or
        "MATCH WHOLE WORDS ONLY" or "WHOLE WORD" or "WHOLE WORD ONLY" or "WHOLE WORDS ONLY" or
        "СЛОВО ЦЕЛИКОМ" or "ТОЛЬКО СЛОВО ЦЕЛИКОМ" or "ТОЛЬКО СЛОВА ЦЕЛИКОМ" or
        "ТОЛЬКО ЦЕЛЫЕ СЛОВА" => ReplayAppAction.WholeWord,
        "WRAP AROUND" or "WRAP SEARCH" or "ПОИСК ПО КРУГУ" or "ИСКАТЬ ПО КРУГУ" or
        "ЗАЦИКЛИТЬ ПОИСК" => ReplayAppAction.WrapSearch,
        "REGULAR EXPRESSION" or "USE REGULAR EXPRESSION" or "USE REGULAR EXPRESSIONS" or
        "USE REGULAR EXPRESSION (ALT+R)" or "РЕГУЛЯРНОЕ ВЫРАЖЕНИЕ" or
        "ИСПОЛЬЗОВАТЬ РЕГУЛЯРНОЕ ВЫРАЖЕНИЕ" or "ИСПОЛЬЗОВАТЬ РЕГУЛЯРНЫЕ ВЫРАЖЕНИЯ" => ReplayAppAction.Regex,
        _ => null
    } : null;

    static Rectangle Geometry(VisionWindowSource selected, out uint dpi)
    {
        var origin = new Point();
        if (selected == null || GetAncestor(selected.Window, 2) != selected.Window ||
            !ObservationWindows.Measure(selected.Window, selected.Pid, out var size) ||
            size.Width is < 32 or > 32768 || size.Height is < 32 or > 32768 ||
            !ClientToScreen(selected.Window, ref origin)) throw new InvalidOperationException("Window unavailable.");
        using var owner = Process.GetProcessById(selected.Pid);
        using var self = Process.GetCurrentProcess();
        if (owner.Id == self.Id || owner.SessionId != self.SessionId ||
            owner.StartTime.ToUniversalTime().ToFileTimeUtc() != selected.CreationFileTime)
            throw new InvalidOperationException("Window owner changed.");
        dpi = size.Dpi;
        return new Rectangle(origin.X, origin.Y, size.Width, size.Height);
    }

    static int[] Identity(AutomationElement element)
    {
        var id = element.GetRuntimeId();
        if (id?.Length is not (>= 1 and <= 32)) throw new InvalidOperationException("Missing control identity.");
        return id;
    }

    static Condition Roles(params ControlType[] roles) => new OrCondition(roles.Select(r =>
        (Condition)new PropertyCondition(AutomationElement.ControlTypeProperty, r)).ToArray());

    static ReplayAppSurface Observe(VisionWindowSource selected, Rectangle client, uint dpi, int[] root,
        AutomationElement element, bool cached, out object pattern, TabOrder order = null)
    {
        pattern = null;
        var info = cached ? element.Cached : element.Current;
        int pid = order?.Content?.Pid ?? selected.Pid;
        if (info.ProcessId != pid || info.IsOffscreen || info.IsPassword) return null;
        var role = info.ControlType;
        if (order != null && role != ControlType.TabItem) return null;
        // Keep disabled settings distinct from a genuinely hidden page.
        // They are not candidates and must not hide a change to step one.
        if (!info.IsEnabled && role != ControlType.CheckBox && role != ControlType.Button) return null;
        bool value = false;
        double percent = 0;
        TabBinding tab = null;
        ReplayAppAction action;
        if (role == ControlType.TabItem)
        {
            var selection = (SelectionItemPattern)element.GetCurrentPattern(SelectionItemPattern.Pattern);
            pattern = selection;
            value = selection.Current.IsSelected;
            tab = new TabBinding(element, selection, pid, value, order);
            action = order == null ? Headers[tab.Header].Action : order.Edge(Identity(element));
        }
        else if (role == ControlType.CheckBox || role == ControlType.Button)
        {
            var option = Option(element.Current.Name);
            if (!option.HasValue) return null;
            action = option.Value;
            var toggle = (TogglePattern)element.GetCurrentPattern(TogglePattern.Pattern);
            pattern = toggle;
            value = toggle.Current.ToggleState switch
            {
                ToggleState.On => true,
                ToggleState.Off => false,
                _ => throw new InvalidOperationException("Search option has no definite state.")
            };
        }
        else
        {
            if ((role == ControlType.Custom || role == ControlType.Group) &&
                element.Current.ClassName != "ScrollViewer") return null;
            action = ReplayAppAction.Scroll;
            var scroll = (ScrollPattern)element.GetCurrentPattern(ScrollPattern.Pattern);
            pattern = scroll;
            if (!scroll.Current.VerticallyScrollable) return null;
            percent = scroll.Current.VerticalScrollPercent;
            if (!(percent >= 0 && percent <= 100)) throw new InvalidOperationException("Missing scroll position.");
        }

        var box = info.BoundingRectangle;
        if (box.IsEmpty || !(box.Width >= 2 && box.Height >= 2 && box.Left >= client.Left &&
            box.Top >= client.Top && box.Right <= client.Right && box.Bottom <= client.Bottom))
            throw new InvalidOperationException("A control is outside the client area.");
        var bounds = Rectangle.FromLTRB((int)Math.Ceiling(box.Left) - client.Left, (int)Math.Ceiling(box.Top) - client.Top,
            (int)Math.Floor(box.Right) - client.Left, (int)Math.Floor(box.Bottom) - client.Top);
        return new ReplayAppSurface(selected, client, dpi, root, Identity(element), role, bounds, action, value, percent, tab,
            info.IsEnabled);
    }

    internal static ReplayAppSurface[] Read(VisionWindowSource source, CancellationToken stop)
    {
        using var pixels = new ReplayTarget.Physical();
        return Scan(source, stop, null, out _);
    }

    static ReplayAppSurface[] Scan(VisionWindowSource selected, CancellationToken stop, ReplayAppAction? wanted,
        out AutomationElement candidate, bool byPosition = false)
    {
        candidate = null;
        stop.ThrowIfCancellationRequested();
        var client = Geometry(selected, out var dpi);
        var root = AutomationElement.FromHandle(selected.Window);
        if (root == null || root.Current.ProcessId != selected.Pid ||
            root.Current.NativeWindowHandle != unchecked((int)selected.Window.ToInt64()))
            throw new InvalidOperationException("Window provider changed.");
        var id = Identity(root);
        var result = byPosition ? ReadTabRow(root, selected, client, dpi, id, stop, wanted, out candidate) :
            ReadNamedControls(root, selected, client, dpi, id, stop, wanted, out candidate);
        stop.ThrowIfCancellationRequested();
        if (!id.SequenceEqual(Identity(root)) || Geometry(selected, out var currentDpi) != client || currentDpi != dpi)
            throw new InvalidOperationException("Window changed during observation.");
        return result;
    }

    static ReplayAppSurface[] ReadNamedControls(AutomationElement root, VisionWindowSource selected, Rectangle client,
        uint dpi, int[] id, CancellationToken stop, ReplayAppAction? wanted, out AutomationElement candidate)
    {
        candidate = null;
        var options = new AndCondition(Roles(ControlType.CheckBox, ControlType.Button),
            new PropertyCondition(AutomationElement.IsTogglePatternAvailableProperty, true));
        var scrolling = new AndCondition(Roles(ControlType.List, ControlType.Document, ControlType.Edit, ControlType.Pane,
            ControlType.Tree, ControlType.Table, ControlType.DataGrid, ControlType.Custom, ControlType.Group),
            new PropertyCondition(AutomationElement.IsScrollPatternAvailableProperty, true));
        var tabs = new AndCondition(new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.TabItem),
            new PropertyCondition(AutomationElement.IsSelectionItemPatternAvailableProperty, true),
            new OrCondition(Headers.Select(h => (Condition)new PropertyCondition(
                AutomationElement.NameProperty, h.Caption, PropertyConditionFlags.IgnoreCase)).ToArray()));
        var cache = new CacheRequest();
        foreach (var property in new[] { AutomationElement.ControlTypeProperty, AutomationElement.ProcessIdProperty,
            AutomationElement.IsEnabledProperty, AutomationElement.IsOffscreenProperty, AutomationElement.IsPasswordProperty,
            AutomationElement.BoundingRectangleProperty }) cache.Add(property);
        AutomationElementCollection found;
        using (cache.Activate()) found = root.FindAll(TreeScope.Descendants, new OrCondition(options, scrolling, tabs));
        if (found.Count > 128) throw new InvalidOperationException("Too many candidate controls.");
        var result = new List<ReplayAppSurface>();
        var optionsFound = new List<(ReplayAppSurface Surface, AutomationElement Item)>();
        // Never skip an unreadable candidate or use occlusion to resolve ambiguity.
        foreach (AutomationElement element in found)
        {
            stop.ThrowIfCancellationRequested();
            var surface = Observe(selected, client, dpi, id, element, true, out _);
            if (surface == null) continue;
            if (surface.IsTab && result.Any(other => surface.tab.InGroup(other.tab) &&
                (!surface.tab.SameSelection(other.tab) || surface.controlId.SequenceEqual(other.controlId))))
                throw new InvalidOperationException("The tab group changed or repeated a control identity.");
            result.Add(surface);
            if (ReplayAppLesson.Search(surface.Action)) optionsFound.Add((surface, element));
            if (surface.Action == wanted) candidate = element;
        }
        var pages = result.Where(c => c.Action == ReplayAppAction.SettingsTab).Take(2).ToArray();
        if (pages.Length == 1 && pages[0].Checked)
            foreach (var option in optionsFound)
            {
                stop.ThrowIfCancellationRequested();
                if (pages[0].tab.Hosts(option.Item, selected.Pid)) option.Surface.settingsHost = pages[0].tab;
            }
        return result.ToArray();
    }

    // The effect alone cannot identify a click. Check the demonstrated
    // point against the transient identity of the option or tab.
    internal bool ReceivedClick(ReplayStep click, CancellationToken stop)
    {
        if (click == null || !Hit(click.X, click.Y)) return false;
        using var pixels = new ReplayTarget.Physical();
        return Exposed(null, new Point(client.X + click.X, client.Y + click.Y), stop);
    }

    bool Exposed(AutomationElement candidate, Point center, CancellationToken stop)
    {
        if (!ContentPresent() || ReplayTarget.SurfaceAt(source.Window, source.Pid, center, TabContent) == 0) return false;
        var hit = AutomationElement.FromPoint(new System.Windows.Point(center.X, center.Y));
        for (int depth = 0; hit != null && depth < 32; ++depth)
        {
            stop.ThrowIfCancellationRequested();
            if (hit.Current.ProcessId != (TabContent?.Pid ?? source.Pid)) return false;
            if (candidate == null ? controlId.SequenceEqual(Identity(hit)) : Automation.Compare(hit, candidate)) return true;
            if (hit.Current.NativeWindowHandle == unchecked((int)source.Window.ToInt64())) return false;
            if (Action == ReplayAppAction.Scroll)
            {
                if (hit.GetCurrentPropertyValue(AutomationElement.IsScrollPatternAvailableProperty) is true) return false;
            }
            else if (hit.Current.ControlType != ControlType.Text && hit.Current.ControlType != ControlType.Image) return false;
            hit = TreeWalker.ControlViewWalker.GetParent(hit);
        }
        return false;
    }

    internal bool OtherOptionsStable(ReplayAppSurface[] initial, ReplayAppSurface[] current)
    {
        if (tab != null)
        {
            // Switching the page may legitimately replace every control below
            // it and deselect its sibling. Compare supported headers only.
            bool Peer(ReplayAppSurface s) => tab.InGroup(s.tab) && source.SameWindow(s.source) && rootId.SequenceEqual(s.rootId);
            var before = initial.Where(Peer).ToArray();
            var after = current.Where(Peer).ToArray();
            return before.Length > 0 && before.Length == after.Length &&
                before.All(old => after.Count(old.Same) == 1);
        }
        bool Other(ReplayAppSurface s) => s.tab == null && s.Action != ReplayAppAction.Scroll && s.Action != Action;
        return initial.Count(Other) == current.Count(Other) &&
            initial.Where(Other).All(old => current.Any(item => old.Same(item) && old.Checked == item.Checked));
    }

    internal bool AtGoal(bool desired) => Action == ReplayAppAction.Scroll
        ? (desired ? Percent >= 99.99 : Percent <= 0.01)
        : Checked == desired;

    // A provider can still report the old selection while processing Select.
    // A third tab, or leaving a tab already observed, is a different action.
    internal bool ExpectedSelection(ReplayAppSurface current, bool reached) =>
        tab == null || current.Checked || !reached && tab.SameSelection(current.tab);

    // Two bits per supported control. Titles, app names, UIA identities,
    // values of text fields and exact scroll distances never leave this read.
    internal static int Profile(ReplayAppSurface[] controls)
    {
        int mask = 0;
        foreach (var group in controls.GroupBy(c => c.Action))
        {
            int index = ReplayAppMemory.MaskIndex(group.Key);
            if (index < 0 || group.Count() != 1) return 0;
            var c = group.First();
            if (!c.Enabled) continue;
            int state = c.AtGoal(false) ? 1 : c.AtGoal(true) ? 2 : 3;
            mask |= state << (index * 2);
        }
        return mask;
    }

    bool MatchesState(ReplayAppSurface fresh, bool toggled = false) => Same(fresh) && area == fresh.area &&
        fresh.Checked == (toggled ? !Checked : Checked) && Percent == fresh.Percent &&
        (tab == null || tab.SameSelection(fresh.tab));

    // Between two filters only the first checkbox should have changed.
    // Preserve the original controls, selection and precise scroll position.
    internal static bool SameView(ReplayAppSurface[] initial, ReplayAppSurface[] current,
        ReplayAppSurface toggled = null) => initial.Length == current.Length &&
        initial.All(old => current.Count(item => old.MatchesState(item, old == toggled)) == 1);

    internal bool StillPresent(ReplayAppSurface[] current, bool mayBeHidden = false)
    {
        var matches = current.Where(c => c.Action == Action).Take(2).ToArray();
        return matches.Length == 0 ? mayBeHidden : matches.Length == 1 && MatchesState(matches[0]);
    }

    // The Win32 list-box percentage provider can briefly deactivate its
    // window. Request the edge item directly when the provider exposes it.
    // Virtualized lists and other controls retain their percentage semantics.
    static ScrollItemPattern ListEdge(AutomationElement list, bool bottom)
    {
        if (list.Current.NativeWindowHandle == 0) return null;
        string kind = list.Current.ClassName;
        if (string.IsNullOrEmpty(kind) || !string.Equals(kind, "ListBox", StringComparison.OrdinalIgnoreCase) &&
            !kind.StartsWith("WindowsForms10.LISTBOX.", StringComparison.OrdinalIgnoreCase)) return null;
        var walker = new TreeWalker(new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.ListItem));
        var item = bottom ? walker.GetLastChild(list) : walker.GetFirstChild(list);
        if (item == null || item.Current.ProcessId != list.Current.ProcessId ||
            !Automation.Compare(TreeWalker.ControlViewWalker.GetParent(item), list) ||
            !item.TryGetCurrentPattern(ScrollItemPattern.Pattern, out var pattern)) return null;
        return pattern as ScrollItemPattern;
    }

    internal bool Dispatch(bool desired, uint inputMark, CancellationToken stop, ReplayAppSurface[] initial,
        ReplayAppSurface partner, ReplayAppPreview preview)
    {
        bool Uninterrupted() => !stop.IsCancellationRequested && inputMark != 0 && ReplayTarget.AppFocus(source, ReplayTarget.Front) &&
            !ControlWindow.Escape && ControlWindow.InputMark() == inputMark;
        object pattern;
        try
        {
            if (!Enabled || !Uninterrupted() || (tab != null && !desired) || AtGoal(desired))
                return false;
            using var pixels = new ReplayTarget.Physical();
            var scan = Scan(source, stop, Action, out var candidate, tab?.Order != null);
            // A vote belongs to the reviewed context. A verified first step
            // may legitimately change that context before the second step.
            if ((preview != null && !preview.MatchesView(this, scan)) ||
                (preview?.Plan.Reveal == true && scan.Any(c => c.Action == preview.Plan.SecondAction)) ||
                (preview?.Plan.DirectOption == true && scan.Any(c => c.Action == ReplayAppAction.SettingsTab)) ||
                !StillPresent(scan) || partner?.StillPresent(scan) == false ||
                (partner?.IsTab == true && !partner.OtherOptionsStable(initial, scan)) ||
                !OtherOptionsStable(initial, scan) || !Uninterrupted()) return false;
            var center = new Point(client.X + area.X + area.Width / 2, client.Y + area.Y + area.Height / 2);
            if (!Exposed(candidate, center, stop)) return false;
            var fresh = Observe(source, client, dpi, rootId, candidate, false, out pattern, tab?.Order);
            if (fresh == null) return false;
            // Read the parent chain again after hit testing. A provider can
            // reparent a control without changing its ID or screen position.
            if (OnSettingsPage && settingsHost.Hosts(candidate, source.Pid)) fresh.settingsHost = settingsHost;
            if (!MatchesState(fresh) || !Uninterrupted()) return false;
            if (role == ControlType.List && pattern is ScrollPattern && ListEdge(candidate, desired) is { } edge)
                pattern = edge;
            if (Geometry(source, out var currentDpi) != client || currentDpi != dpi ||
                !ContentPresent() || ReplayTarget.SurfaceAt(source.Window, source.Pid, center, TabContent) == 0 ||
                !Uninterrupted()) return false;
        }
        catch (Exception ex) when (ControlButton.ProviderFailure(ex)) { return false; }

        // After the call starts, the caller must treat any exception as uncertain.
        if (tab != null)
        {
            if (pattern is not SelectionItemPattern selection) return false;
            selection.Select();
        }
        else if (pattern is ScrollItemPattern edge) edge.ScrollIntoView();
        else if (pattern is ScrollPattern scroll) scroll.SetScrollPercent(ScrollPattern.NoScroll, desired ? 100 : 0);
        else if (pattern is TogglePattern toggle) toggle.Toggle();
        else return false;
        return true;
    }
}
