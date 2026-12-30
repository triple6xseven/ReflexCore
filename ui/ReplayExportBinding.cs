using ReflexCore.Vision;
using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Automation;

namespace ReflexCore.Studio;

internal enum ReplayExportState { Ready, Ambiguous, Unknown, Refused }

// An observation belongs to one explicit local binding generation. Only the
// semantic action and its precondition are shared by the two fixture adapters.
internal sealed class ReplayExportObservation
{
    internal readonly ReplayExportState State;
    internal readonly string Reason;
    internal readonly int Generation, Surface;
    internal readonly uint Dpi;
    internal readonly Rectangle Button;
    internal readonly long StartedTicks, CompletedTicks;
    readonly VisionWindowSource source;
    readonly Rectangle client;
    readonly int[] rootId, actionId, stateId;

    internal int X => Button.Left + Button.Width / 2;
    internal int Y => Button.Top + Button.Height / 2;
    internal int Width => client.Width;
    internal int Height => client.Height;
    internal bool IsFor(VisionWindowSource selected) => source != null && source.SameWindow(selected);
    internal bool Fresh => State == ReplayExportState.Ready && CompletedTicks >= StartedTicks &&
        Stopwatch.GetTimestamp() - StartedTicks <= Stopwatch.Frequency * 300L / 1000;

    internal ReplayExportObservation(ReplayExportState state, string reason)
    {
        State = state;
        Reason = reason;
    }

    internal ReplayExportObservation(VisionWindowSource source, int generation, Rectangle client,
        uint dpi, Rectangle button, int surface, int[] rootId, int[] actionId, int[] stateId, long started)
    {
        State = ReplayExportState.Ready;
        Reason = "The Export button and report 042 are ready.";
        this.source = source;
        Generation = generation;
        this.client = client;
        Dpi = dpi;
        Button = button;
        Surface = surface;
        this.rootId = rootId;
        this.actionId = actionId;
        this.stateId = stateId;
        StartedTicks = started;
        CompletedTicks = Stopwatch.GetTimestamp();
    }

    // The operator may inspect the original preview at leisure. Require a
    // distinct, newer, fresh reading before treating its target as current.
    internal bool SameTarget(ReplayExportObservation fresh) =>
        State == ReplayExportState.Ready && fresh?.Fresh == true && !ReferenceEquals(this, fresh) &&
        fresh.StartedTicks > CompletedTicks && Generation == fresh.Generation && source.SameWindow(fresh.source) &&
        client == fresh.client && Dpi == fresh.Dpi && Button == fresh.Button && Surface == fresh.Surface &&
        rootId.SequenceEqual(fresh.rootId) && actionId.SequenceEqual(fresh.actionId) && stateId.SequenceEqual(fresh.stateId);

    // Caller owns the foreground source and associates the observation with
    // this recording in memory. An older library entry is insufficient proof.
    internal bool MatchesDemonstration(ReplayTake take)
    {
        if (State != ReplayExportState.Ready || take?.Steps == null || take.Width != Width || take.Height != Height ||
            take.Steps.Count is < 2 or > ReplayTake.Limit) return false;
        for (int i = 0; i < take.Steps.Count; ++i)
        {
            var step = take.Steps[i];
            var op = i == 0 ? ReplayOp.Press : i == take.Steps.Count - 1 ? ReplayOp.Release : ReplayOp.Move;
            if (step == null || step.Op != op || step.Wheel != 0 || step.Surface != Surface || !Button.Contains(step.X, step.Y))
                return false;
        }
        return true;
    }
}

internal static class ReplayExportBinding
{
    // Pinned, deterministically compiled test apps only. A matching name or
    // accessibility tree alone never admits a process.
    internal const string FormsDigest = "2E16C5A51BC2E6E21C0BBA7D954ED80AD8556248102C40FA65F3702CA378B838";
    internal const string WpfDigest = "F28793B048E75238A00A2AB32F4204B026DE6ECFABAA9C8C0B39B61B05E6BC4B";
    internal const string ReportDigest = "47734EFE4C0FD6556838086E8824A2BDD928693EFC78F1F72E6A8851F7BAB5E4";
    internal static string Digest(string app) => app switch
    {
        "ReplayFormsFixture" => FormsDigest,
        "ReplayWpfFixture" => WpfDigest,
        _ => null
    };
    const string ReadyText = ReplayExportLesson.Before;
    const string WrongReport = "Report 043 ready";
    const string ExportedText = ReplayExportLesson.After;
    static int readerBusy;

    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr window, ref Point point);

    static ReplayExportObservation Unknown(string reason) => new(ReplayExportState.Unknown, reason);
    static ReplayExportObservation Refused(string reason) => new(ReplayExportState.Refused, reason);
    static ReplayExportObservation Ambiguous(string reason) => new(ReplayExportState.Ambiguous, reason);

    // The caller has explicitly adopted the exact build and bound this
    // window. No provider survives the read, and a stuck provider can occupy
    // at most one worker. Late completions cannot send input or change state.
    internal static async Task<ReplayExportObservation> Observe(VisionWindowSource selected, int generation, CancellationToken token, bool resultView = false)
    {
        if (selected == null || generation <= 0) return Refused("Select and bind an owned fixture window.");
        if (token.IsCancellationRequested) return Refused("Observation cancelled.");
        if (Interlocked.CompareExchange(ref readerBusy, 1, 0) != 0) return Unknown("A previous provider read is still pending.");
        using var limit = CancellationTokenSource.CreateLinkedTokenSource(token);
        limit.CancelAfter(1500);
        var stop = limit.Token;
        try
        {
            var reading = Task.Run(() =>
            {
                try { return Read(selected, generation, stop, resultView); }
                catch (Exception ex) when (ControlButton.ProviderFailure(ex))
                { return Unknown("The selected window or its accessibility provider is unavailable."); }
                finally { Interlocked.Exchange(ref readerBusy, 0); }
            });
            await Task.WhenAny(reading, Task.Delay(Timeout.Infinite, stop)).ConfigureAwait(false);
            if (token.IsCancellationRequested) return Refused("Observation cancelled.");
            if (!reading.IsCompleted || stop.IsCancellationRequested) return Unknown("The provider observation timed out.");
            return await reading.ConfigureAwait(false);
        }
        finally { limit.Cancel(); }
    }

    static bool Geometry(VisionWindowSource selected, out Rectangle client, out uint dpi)
    {
        client = default;
        dpi = 0;
        var origin = new Point();
        if (!ObservationWindows.Measure(selected.Window, selected.Pid, out var size) ||
            size.Width is < 32 or > 32768 || size.Height is < 32 or > 32768 ||
            !ClientToScreen(selected.Window, ref origin)) return false;
        client = new Rectangle(origin.X, origin.Y, size.Width, size.Height);
        dpi = size.Dpi;
        return true;
    }

    static Condition Is(AutomationProperty property, object value) => new PropertyCondition(property, value);

    static Condition Candidates(ControlType role, string id, params string[] names)
    {
        var labels = names.Select(n => Is(AutomationElement.NameProperty, n));
        return new AndCondition(Is(AutomationElement.ControlTypeProperty, role),
            new OrCondition(labels.Concat(new[] { Is(AutomationElement.AutomationIdProperty, id) }).ToArray()));
    }

    static CacheRequest Properties()
    {
        var cache = new CacheRequest();
        foreach (var property in new[] {
            AutomationElement.NameProperty, AutomationElement.AutomationIdProperty,
            AutomationElement.ProcessIdProperty, AutomationElement.ControlTypeProperty,
            AutomationElement.IsOffscreenProperty, AutomationElement.IsEnabledProperty,
            AutomationElement.IsPasswordProperty, AutomationElement.BoundingRectangleProperty,
            AutomationElement.IsInvokePatternAvailableProperty, AutomationElement.IsTogglePatternAvailableProperty })
            cache.Add(property);
        return cache;
    }

    static Rectangle AreaInside(System.Windows.Rect bounds, Rectangle client)
    {
        if (bounds.IsEmpty || !(bounds.Width >= 2 && bounds.Height >= 2 && bounds.Left >= client.Left &&
            bounds.Top >= client.Top && bounds.Right <= client.Right && bounds.Bottom <= client.Bottom)) return default;
        return Rectangle.FromLTRB((int)Math.Ceiling(bounds.Left) - client.Left, (int)Math.Ceiling(bounds.Top) - client.Top,
            (int)Math.Floor(bounds.Right) - client.Left, (int)Math.Floor(bounds.Bottom) - client.Top);
    }

    static bool HitButton(AutomationElement button, Point screen, int pid)
    {
        var hit = AutomationElement.FromPoint(new System.Windows.Point(screen.X, screen.Y));
        for (int depth = 0; hit != null && depth < 5; ++depth)
        {
            if (hit.Current.ProcessId != pid) return false;
            if (Automation.Compare(hit, button)) return true;
            // Standard WPF button content can be returned by hit-testing.
            // A nested interactive control would have its own action.
            if (hit.Current.ControlType != ControlType.Text && hit.Current.ControlType != ControlType.Image) return false;
            hit = TreeWalker.ControlViewWalker.GetParent(hit);
        }
        return false;
    }

    static ReplayExportObservation Read(VisionWindowSource selected, int generation, CancellationToken stop, bool resultView)
    {
        stop.ThrowIfCancellationRequested();
        using var process = Process.GetProcessById(selected.Pid);
        var digest = Digest(process.ProcessName);
        if (digest == null) return Refused("Choose a Replay export fixture.");
        if (!ControlWindow.Current(selected)) return Refused("The bound window or process changed.");
        var path = process.MainModule.FileName;
        if (Path.GetFileName(path) != process.ProcessName + ".exe" || !ReplayOutput.Remember(path).MatchesDigest(digest))
            return Refused("Fixture build does not match Studio.");
        var previous = SetThreadDpiAwarenessContext(new IntPtr(-4));
        if (previous == IntPtr.Zero) return Unknown("Physical pixel coordinates are unavailable.");
        try
        {
            var root = AutomationElement.FromHandle(selected.Window);
            if (root == null || root.Current.ProcessId != selected.Pid ||
                root.Current.NativeWindowHandle != unchecked((int)selected.Window.ToInt64()) || root.Current.ControlType != ControlType.Window)
                return Refused("The provider root does not match the bound fixture window.");
            long started = Stopwatch.GetTimestamp();
            if (!Geometry(selected, out var client, out uint dpi)) return Unknown("Window geometry or DPI is unavailable.");
            var buttons = Candidates(ControlType.Button, "ExportAction", ReplayExportLesson.Action);
            var reports = Candidates(ControlType.Text, "ReportState", ReadyText, WrongReport, ExportedText);
            AutomationElementCollection found;
            using (Properties().Activate())
                found = root.FindAll(TreeScope.Descendants, new OrCondition(buttons, reports));
            if (found.Count > 32) return Ambiguous("Too many controls identify the action or report.");
            AutomationElement action = null, state = null;
            foreach (AutomationElement member in found)
            {
                if (member.Cached.ControlType == ControlType.Button)
                {
                    if (action != null) return Ambiguous("Multiple controls identify the Export action.");
                    action = member;
                }
                else
                {
                    if (state != null) return Ambiguous("Multiple elements identify the report state.");
                    state = member;
                }
            }
            if (action == null) return Unknown("The Export button is absent.");
            if (state == null) return Unknown("The report state is unavailable.");
            var button = action.Cached;
            var report = state.Cached;
            if (button.ProcessId != selected.Pid || button.ControlType != ControlType.Button || button.Name != ReplayExportLesson.Action ||
                button.AutomationId != "ExportAction" || !button.IsEnabled || button.IsOffscreen || button.IsPassword ||
                action.GetCachedPropertyValue(AutomationElement.IsInvokePatternAvailableProperty) is not true ||
                action.GetCachedPropertyValue(AutomationElement.IsTogglePatternAvailableProperty) is not false)
                return Refused("Export is not the expected visible, enabled pushbutton.");
            if (report.ProcessId != selected.Pid || report.ControlType != ControlType.Text || report.IsOffscreen ||
                report.IsPassword || report.AutomationId != "ReportState" || AreaInside(report.BoundingRectangle, client).IsEmpty)
                return Unknown("The bound report indicator is unavailable.");
            string wanted = resultView ? ExportedText : ReadyText;
            if (report.Name != wanted)
                return Refused(resultView ? "Show a successful export of report 042." :
                    report.Name == ExportedText ? "Report 042 is already exported." : "Report 042 is not ready.");

            var area = AreaInside(button.BoundingRectangle, client);
            if (area.IsEmpty) return Refused("The Export button is outside the client.");
            var point = new Point(client.X + area.Left + area.Width / 2, client.Y + area.Top + area.Height / 2);
            int surface = ReplayTarget.SurfaceAt(selected.Window, selected.Pid, point);
            if (surface == 0 || !HitButton(action, point, selected.Pid)) return Refused("The proposed point does not hit Export.");
            int[] rootId = root.GetRuntimeId(), actionId = action.GetRuntimeId(), stateId = state.GetRuntimeId();
            if (rootId?.Length is not (>= 1 and <= 32) || actionId?.Length is not (>= 1 and <= 32) ||
                stateId?.Length is not (>= 1 and <= 32)) return Unknown("Provider identity is unavailable.");
            stop.ThrowIfCancellationRequested();
            if (action.Current.Name != ReplayExportLesson.Action || !action.Current.IsEnabled || action.Current.IsOffscreen ||
                AreaInside(action.Current.BoundingRectangle, client) != area || state.Current.Name != wanted ||
                state.Current.IsOffscreen) return Refused("The action or report changed while observing.");
            if (!ControlWindow.Current(selected) || !Geometry(selected, out var current, out uint currentDpi) ||
                current != client || currentDpi != dpi) return Refused("The window, geometry or DPI changed while observing.");
            var result = new ReplayExportObservation(selected, generation, client, dpi, area, surface, rootId, actionId, stateId, started);
            return result.Fresh ? result : Unknown("The semantic observation expired.");
        }
        finally { SetThreadDpiAwarenessContext(previous); }
    }
}
