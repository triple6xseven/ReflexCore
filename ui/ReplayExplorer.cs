using ReflexCore.Vision;
using System;
using System.Diagnostics;
using System.IO;
using System.Text.RegularExpressions;
using System.Windows.Automation;
using Rect = System.Windows.Rect;

namespace ReflexCore.Studio;

internal sealed partial class ReplayTarget
{
    // Narrow the picker without reading any folder, tab or item.
    // ExplorerView checks the executable and lifetime on the worker.
    internal static bool ExplorerCandidate(VisionWindowSource source)
    {
        if (!source.Label.StartsWith("explorer ", StringComparison.OrdinalIgnoreCase)) return false;
        try { return ClassName(source.Window) == "CabinetWClass"; }
        catch (System.ComponentModel.Win32Exception) { return false; }
    }

    // Hidden Explorer tabs can still expose a UIA list and a selection.
    // Resolve only the visible folder view of the explicitly chosen window.
    internal static IntPtr ExplorerView(VisionWindowSource source)
    {
        using var owner = Process.GetProcessById(source.Pid);
        if (!WindowPresent(source) || ClassName(source.Window) != "CabinetWClass" ||
            owner.StartTime.ToUniversalTime().ToFileTimeUtc() != source.CreationFileTime ||
            !string.Equals(owner.MainModule.FileName, Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Windows),
                "explorer.exe"), StringComparison.OrdinalIgnoreCase))
            throw new ReplayAppSurface.Document.Problem("Choose a Windows File Explorer folder window.");
        // Peek also resolves the active tab at the shell's top level.
        // Descendant folder views can remain visible in inactive tabs.
        IntPtr Child(string name) => FindWindowEx(source.Window, IntPtr.Zero, name, null);
        var view = Child("ShellTabWindowClass");
        if (view == IntPtr.Zero) view = Child("TabWindowClass");
        if (view == IntPtr.Zero) view = Child("SHELLDLL_DefView");
        if (view == IntPtr.Zero || GetAncestor(view, 2) != source.Window || !IsWindowVisible(view))
            throw new ReplayAppSurface.Document.Problem("Open a folder in the active Explorer tab.");
        if (GetWindowThreadProcessId(view, out uint pid) == 0 || pid != source.Pid)
            throw new ReplayAppSurface.Document.Problem("The folder and the Explorer window have different owners.");
        return view;
    }
}

internal sealed partial class ReplayAppSurface
{
    internal sealed partial class SearchInput
    {
        // The row and name digest invalidate an old approval even when the
        // new item contains the same key. Repeats keep only the view.
        readonly int[] item;
        internal byte[] CorrectionKey() => item == null ? Document.Fingerprint(Value) :
            Document.Fingerprint(string.Join(",", item) + ":" + Convert.ToBase64String(fingerprint));
        SearchInput(string key, SearchSite list, int[] row, string label) : this(key, list)
        {
            item = row;
            fingerprint = Document.Fingerprint(label);
        }

        static readonly Regex NumberInName = new(@"\A(?:\p{L}+[ _-])*(?:[#№] ?)?([0-9]{1,16})(?:\.[a-zA-Z]{1,10})?\z",
            RegexOptions.CultureInvariant, TimeSpan.FromMilliseconds(50));

        internal static string ItemNumber(string label)
        {
            if (label == null || label.Length is < 1 or > 128) return null;
            var match = NumberInName.Match(label);
            return match.Success ? match.Groups[1].Value : null;
        }

        // A space separates optional words from the code. Splitting at a
        // hyphen instead would silently turn RX-913 into a different key.
        static readonly Regex CodeInName = new(@"\A(?:\p{L}+ )*([A-Za-z0-9_-]{2,32})(?:\.[a-zA-Z]{1,10})?\z",
            RegexOptions.CultureInvariant, TimeSpan.FromMilliseconds(50));

        internal static string ItemCode(string label)
        {
            if (label == null || label.Length is < 2 or > 128) return null;
            var code = CodeInName.Match(label).Groups[1].Value;
            return ReplayReference.MixedCode(code) ? code : null;
        }

        static SearchInput ExplorerValue(VisionWindowSource source, System.Drawing.Rectangle client, SearchSite expected, bool code)
        {
            var view = ReplayTarget.ExplorerView(source);
            var root = AutomationElement.FromHandle(view);
            var list = root.FindFirst(TreeScope.Descendants, new AndCondition(
                new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.List),
                new PropertyCondition(AutomationElement.ClassNameProperty, "UIItemsView")));
            if (list == null || list.Current.ProcessId != source.Pid || list.Current.IsOffscreen)
                throw new Document.Problem("Open a folder in File Explorer and show its items.");
            if (!list.TryGetCurrentPattern(SelectionPattern.Pattern, out object pattern))
                throw new Document.Problem("This folder view does not expose a selection. Try Details view.");
            var site = new SearchSite(source, list, null, expected, view: view);
            var selected = ((SelectionPattern)pattern).Current.GetSelection();
            if (selected?.Length != 1 || selected[0] == null)
                throw new Document.Problem("Select just one item in File Explorer.", site);
            var row = selected[0];
            var info = row.Current;
            var bounds = info.BoundingRectangle;
            if (info.ProcessId != source.Pid || info.ControlType != ControlType.ListItem || info.IsOffscreen ||
                info.IsPassword || !info.IsEnabled || bounds.IsEmpty || bounds.Width <= 0 || bounds.Height <= 0 ||
                !bounds.IntersectsWith(list.Current.BoundingRectangle) ||
                !bounds.IntersectsWith(new Rect(client.X, client.Y, client.Width, client.Height)) ||
                !row.TryGetCurrentPattern(SelectionItemPattern.Pattern, out object p) ||
                p is not SelectionItemPattern selection || !selection.Current.IsSelected ||
                selection.Current.SelectionContainer is not AutomationElement container || !Automation.Compare(container, list))
                throw new Document.Problem("Keep the selected item visible in the chosen folder.");
            string label = info.Name;
            string value = code ? ItemCode(label) : ItemNumber(label);
            if (ReplayTarget.ExplorerView(source) != view)
                throw new Document.Problem("The Explorer tab changed. Choose it again.");
            if (value == null) throw new Document.Problem(code ?
                "Choose one name ending in a code, such as Batch B-43.txt." :
                "Choose a name with one number, such as Invoice 36.txt.", site);
            return new SearchInput(value, site, Identity(row), label);
        }
    }
}
