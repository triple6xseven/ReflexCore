using ReflexCore.Vision;
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text.RegularExpressions;
using System.Threading;
using System.Windows;
using System.Windows.Automation;

namespace ReflexCore.Studio;

// Access only explicit UIA button providers in the selected process. Neither
// runtime IDs nor screen positions leave Studio. All provider calls run off UI.
internal sealed class ControlButton
{
    internal readonly string Name;
    readonly string automationId;
    readonly int[] identity;
    readonly AutomationElement element;

    ControlButton(AutomationElement button, string name, string automation, int[] runtime)
    {
        Name = name;
        automationId = automation;
        identity = runtime;
        element = button;
    }

    [StructLayout(LayoutKind.Sequential)] struct Point { internal int X, Y; }
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point point);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr handle, uint mode);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr window, ref Point point);

    internal static bool ProviderFailure(Exception ex) => StudioWindow.BrowserCheckError(ex) ||
        ex is ElementNotAvailableException or ElementNotEnabledException or COMException or TimeoutException;

    static bool Inside(VisionWindowSource source, Rect box, bool exposed)
    {
        if (box.IsEmpty || box.Width < 2 || box.Height < 2 ||
            !ObservationWindows.Measure(source.Window, source.Pid, out var size)) return false;
        var origin = new Point();
        if (!ClientToScreen(source.Window, ref origin)) return false;
        var center = new Point { X = (int)(box.Left + box.Width / 2), Y = (int)(box.Top + box.Height / 2) };
        return center.X >= origin.X && center.X < origin.X + size.Width &&
            center.Y >= origin.Y && center.Y < origin.Y + size.Height &&
            (!exposed || GetAncestor(WindowFromPoint(center), 2) == source.Window);
    }

    static bool Belongs(VisionWindowSource source, AutomationElement button, bool exposed)
    {
        var info = button.Current;
        if (info.ProcessId != source.Pid || info.ControlType != ControlType.Button || !info.IsEnabled ||
            info.IsOffscreen || info.IsPassword || !Inside(source, info.BoundingRectangle, exposed)) return false;
        return true;
    }

    internal static ControlButton[] Discover(VisionWindowSource source, CancellationToken stop)
    {
        using var self = Process.GetCurrentProcess();
        if (source == null || source.Pid == self.Id || !ControlWindow.Current(source)) return Array.Empty<ControlButton>();
        var root = AutomationElement.FromHandle(source.Window);
        if (root == null || root.Current.ProcessId != source.Pid) return Array.Empty<ControlButton>();
        var eligible = new AndCondition(new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Button),
            new PropertyCondition(AutomationElement.IsInvokePatternAvailableProperty, true),
            new PropertyCondition(AutomationElement.IsEnabledProperty, true));
        var buttons = new List<ControlButton>();
        int budget = 64;
        foreach (AutomationElement b in root.FindAll(TreeScope.Descendants, eligible))
        {
            stop.ThrowIfCancellationRequested();
            if (--budget < 0) break;
            try
            {
                if (!Belongs(source, b, false)) continue;
                string name = b.Current.Name;
                if (string.IsNullOrWhiteSpace(name) || !Regex.IsMatch(name, @"\A[\p{L}\p{M}0-9 _()…+!?.-]{1,36}\z")) continue;
                var id = b.GetRuntimeId();
                if (id?.Length > 0) buttons.Add(new ControlButton(b, name, b.Current.AutomationId, id));
            }
            catch (Exception ex) when (ProviderFailure(ex)) { }
        }
        // Identical captions need a local choice that this UI cannot express.
        return buttons.Where(b => buttons.Count(o => o.Name == b.Name) == 1).Take(32).ToArray();
    }

    bool Same(VisionWindowSource source, bool exposed) =>
        Belongs(source, element, exposed) && identity.SequenceEqual(element.GetRuntimeId()) &&
        element.Current.AutomationId == automationId && element.Current.Name == Name;

    internal string Press(VisionWindowSource source, uint mark, CancellationToken stop)
    {
        stop.ThrowIfCancellationRequested();
        if (!ControlWindow.Current(source) || !Same(source, true) ||
            !element.TryGetCurrentPattern(InvokePattern.Pattern, out object pattern) ||
            pattern is not InvokePattern invoke) return "blocked";
        // Require the point to still belong to this button, including content
        // nested within the button. A modal or a covered control is ineligible.
        var box = element.Current.BoundingRectangle;
        if (box.IsEmpty) return "blocked";
        var hit = AutomationElement.FromPoint(new System.Windows.Point(box.Left + box.Width / 2, box.Top + box.Height / 2));
        for (int n = 0; hit != null && !Automation.Compare(element, hit); n++)
        {
            if (n >= 5 || hit.Current.ProcessId != source.Pid) return "blocked";
            hit = TreeWalker.ControlViewWalker.GetParent(hit);
        }
        if (hit == null || !Same(source, true) || !ControlWindow.Current(source) || !ControlWindow.Foreground(source) ||
            ControlWindow.Escape || ControlWindow.InputMark() != mark || stop.IsCancellationRequested) return "blocked";
        // One invocation. Provider exceptions/timeouts cannot prove non-delivery.
        try { invoke.Invoke(); }
        catch (Exception ex) when (ProviderFailure(ex)) { return "uncertain"; }
        if (!stop.WaitHandle.WaitOne(180))
        {
            try { if (!Same(source, false)) return "button_changed"; }
            catch (Exception ex) when (ProviderFailure(ex)) { }
        }
        return "effect_unknown";
    }
}
