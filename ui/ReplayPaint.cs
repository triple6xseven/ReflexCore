using ReflexCore.Vision;
using System;
using System.Drawing;
using System.Globalization;
using System.Linq;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Windows.Automation;
using Problem = ReflexCore.Studio.ReplayAppSurface.Document.Problem;

namespace ReflexCore.Studio;

internal sealed partial class ReplayAppSurface
{
    // One live canvas, never persisted. The operation can travel between apps.
    // The target, its UI elements and the one-use approval cannot.
    internal sealed class PaintScale
    {
        static readonly Regex Dimensions = new(
            @"\A([1-9][0-9]{0,4})[ \u00a0]*×[ \u00a0]*([1-9][0-9]{0,4})[ \u00a0]*(?:px|пикс\.)\z",
            RegexOptions.CultureInvariant);
        // Text supplied by the user has its own grammar. Never accept these
        // less specific forms as evidence from Paint's status bar.
        static readonly Regex SizeText = new(
            @"\A([1-9][0-9]{0,3})[ \u00a0]*[×xXхХ][ \u00a0]*([1-9][0-9]{0,3})(?:[ \u00a0]*(?:px|пикс\.))?\z",
            RegexOptions.CultureInvariant | RegexOptions.IgnoreCase);

        internal static Size Parse(string label)
        {
            if (label == null || label.Length > 30) return default;
            return ReadAxes(Dimensions.Match(label));
        }

        static Size ReadAxes(Match m) =>
            m.Success ? new Size(int.Parse(m.Groups[1].Value, CultureInfo.InvariantCulture),
                int.Parse(m.Groups[2].Value, CultureInfo.InvariantCulture)) : default;

        internal static Size Requested(string selected)
        {
            if (selected == null || selected.Length > 32) return default;
            var size = ReadAxes(SizeText.Match(ReplayCalculation.SelectedLine(selected)));
            return WithinBudget(size) ? size : default;
        }

        internal const int SizeContext = 8;
        internal static bool WholeSize(string text, int start, int end)
        {
            if (!ReplayCalculation.Standalone(text, start, end)) return false;
            // A bare size must end the line. Do not silently interpret a
            // partial selection before " cm", " dpi" or a third axis as px.
            if (char.IsDigit(text[end - 1]) && end < text.Length && text[end] is not ('\r' or '\n')) return false;
            // A spaced x can be an axis on either side of the selection.
            // Stop at a row or column boundary. Keep labels like "Box".
            bool ExtraAxis(int i, int step)
            {
                for (int n = 0; n < SizeContext; n++, i += step)
                {
                    if (i < 0 || i >= text.Length) return false;
                    char c = text[i];
                    if (char.GetUnicodeCategory(c) == UnicodeCategory.SpaceSeparator) continue;
                    if (c is '×' or '*') return true;
                    if (c is not ('x' or 'X' or 'х' or 'Х')) return false;
                    int next = i + step;
                    return next < 0 || next >= text.Length || !char.IsLetter(text[next]);
                }
                return true; // No visible boundary within the bounded reading.
            }
            return !ExtraAxis(start - 1, -1) && !ExtraAxis(end, 1);
        }

        internal static ReplayCalculation Fit(Size original, Size requested)
        {
            if (!WithinBudget(original) || !WithinBudget(requested)) return null;
            var rule = ReplayCalculation.FromPercent(100 * requested.Width / original.Width);
            return Scale(original, rule) == requested ? rule : null;
        }

        internal static Size Scale(Size original, ReplayCalculation rule)
        {
            if (rule == null || rule.ScalePercent == 0 || !WithinBudget(original)) return default;
            int Axis(int n) => int.TryParse(rule.Apply(n.ToString(CultureInfo.InvariantCulture)), out int value) ? value : 0;
            var result = new Size(Axis(original.Width), Axis(original.Height));
            return WithinBudget(result) ? result : default;
        }

        static bool WithinBudget(Size s) => s.Width is > 0 and <= 8192 && s.Height is > 0 and <= 8192 &&
            s.Width * s.Height <= 16000000;

        internal readonly ReplayCalculation Rule, Basis;
        readonly SizeSource.Reading request;
        internal RepeatSearch Correction => request?.Order;
        internal bool FromSelection => request != null;
        internal string Steps => request == null ? "Resize and skew → linked percentages → check canvas size" :
            request.Description + " → resize → check canvas size";
        readonly Size original, result;
        readonly int[] root, canvas, command;
        readonly byte[] caption;
        readonly Rectangle client;
        readonly uint dpi;
        readonly IntPtr window;
        internal string Goal => $"{result.Width} × {result.Height} px";
        internal string Summary => $"{original.Width} × {original.Height} → {Goal}  ·  {Rule.ScalePercent}%";

        PaintScale(View view, ReplayCalculation basis, SizeSource.Reading requested = null, ReplayCalculation fitted = null)
        {
            Basis = basis;
            original = view.Size;
            request = requested;
            Rule = request == null ? basis : fitted;
            result = Scale(original, Rule);
            if (result.IsEmpty) throw new Problem("Use an exact scale with whole pixels. Each side must fit 8,192 px and both images must fit 16 MP.");
            root = Identity(view.Root);
            canvas = Identity(view.Canvas);
            command = view.Resize == null ? null : Identity(view.Resize);
            caption = view.Caption();
            dpi = view.Dpi;
            client = view.Client;
            window = view.Source.Window;
        }

        void Check(View view, bool beforeInput = false)
        {
            if (view.Source.Window != window || view.Client != client || view.Dpi != dpi ||
                !root.SequenceEqual(Identity(view.Root)) || !canvas.SequenceEqual(Identity(view.Canvas)) ||
                beforeInput && !caption.SequenceEqual(view.Caption()))
                throw new Problem("The Paint canvas changed. Check it again.");
        }

        // All UIA references are local to one worker pass. Never keep a
        // provider alive between the preview, approval and readback.
        sealed class MissingPart : Exception
        {
            internal MissingPart(string hint) : base(hint) { }
        }

        sealed class View
        {
            internal readonly VisionWindowSource Source;
            internal readonly Rectangle Client;
            internal readonly uint Dpi;
            internal readonly AutomationElement Root, Canvas, Resize, Dialog;
            internal readonly Size Size;

            // A document switch can reuse the same HWND, controls and size.
            // Keep only an in-memory change detector for this preview.
            internal byte[] Caption()
            {
                using var sha = SHA256.Create();
                return sha.ComputeHash(Encoding.Unicode.GetBytes(Root.Current.Name));
            }

            internal View(VisionWindowSource source)
            {
                Source = source;
                Client = Geometry(source, out Dpi);
                if (!SearchInput.InPackage(source, "Microsoft.Paint_8wekyb3d8bbwe"))
                    throw new Problem("Choose the Windows Paint app.");
                Root = AutomationElement.FromHandle(source.Window);
                if (Root.Current.ProcessId != source.Pid) throw new Problem("Paint changed. Choose it again.");
                Canvas = Part(Root, "CanvasSizeTextBlock", ControlType.Text);
                Size = Parse(Canvas.Current.Name);
                if (Size.IsEmpty) throw new Problem("Show the canvas dimensions in pixels in the Paint status bar.");
                var popups = Root.FindAll(TreeScope.Children, new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Window));
                if (popups.Count > 1) throw new Problem("Close other Paint dialogs first.");
                if (popups.Count == 1)
                {
                    Dialog = popups[0];
                    if (Dialog.Current.ProcessId != source.Pid || !Dialog.Current.IsEnabled || Dialog.Current.IsOffscreen)
                        throw new Problem("Show the Resize and Skew dialog in Paint.");
                }
                else
                {
                    if (!Root.Current.IsEnabled) throw new Problem("Close other Paint dialogs first.");
                    if (Part(Root, "CropButton", ControlType.Button).Current.IsEnabled)
                        throw new Problem("Deselect the region in Paint. Resize applies to the whole canvas.");
                    Resize = Named(Root, ControlType.Button, "Resize and skew", "Изменить размер и наклон");
                }
            }

            internal AutomationElement Part(AutomationElement parent, string id, ControlType role) =>
                One(parent, new PropertyCondition(AutomationElement.AutomationIdProperty, id), role,
                    id == "CanvasSizeTextBlock" ? "Show the Paint status bar with canvas dimensions." :
                    id == "CropButton" ? "Expand the Image tools in Paint." : "Check the Resize and Skew fields in Paint.");

            internal AutomationElement Named(AutomationElement parent, ControlType role, params string[] labels) =>
                One(parent, new AndCondition(new PropertyCondition(AutomationElement.ControlTypeProperty, role),
                    new OrCondition(labels.Select(label => (Condition)new PropertyCondition(AutomationElement.NameProperty,
                        label, PropertyConditionFlags.IgnoreCase)).ToArray())), role,
                    role == ControlType.Button ? "Expand the Paint ribbon so Resize and skew is visible." :
                    "Use Percentage in the English or Russian Resize and Skew dialog.");

            AutomationElement One(AutomationElement parent, Condition condition, ControlType role, string hint)
            {
                var parts = parent.FindAll(TreeScope.Descendants, condition);
                if (parts.Count == 0) throw new MissingPart(hint);
                if (parts.Count != 1) throw new Problem(hint);
                var part = parts[0];
                var info = part.Current;
                var area = info.BoundingRectangle;
                if (info.ProcessId != Source.Pid || info.IsPassword || info.ControlType != role) throw new Problem(hint);
                if (info.IsOffscreen || area.IsEmpty || area.Width <= 0 || area.Height <= 0 ||
                    !new System.Windows.Rect(Client.X, Client.Y, Client.Width, Client.Height).IntersectsWith(area))
                    throw new MissingPart(hint);
                return part;
            }

            internal void CheckPoint(AutomationElement element, IntPtr front)
            {
                var rect = element.Current.BoundingRectangle;
                var point = new Point((int)(rect.Left + rect.Width / 2), (int)(rect.Top + rect.Height / 2));
                if (!element.Current.IsEnabled || ReplayTarget.SurfaceAt(front, Source.Pid, point) == 0)
                    throw new Problem("Keep the Paint control visible and unobstructed.");
                // The WinUI island may expose its host at the centre of a
                // button. No pointer click is sent. Check the exact native
                // surface, then require a single semantic target on it.
                var scope = Dialog ?? Root;
                var cache = new CacheRequest();
                cache.Add(AutomationElement.BoundingRectangleProperty);
                cache.Add(AutomationElement.IsOffscreenProperty);
                using var cached = cache.Activate();
                var others = scope.FindAll(TreeScope.Descendants, Roles(ControlType.Button, ControlType.Edit));
                bool found = false;
                foreach (AutomationElement part in others)
                {
                    if (part.Cached.IsOffscreen || !part.Cached.BoundingRectangle.Contains(point.X, point.Y)) continue;
                    if (part.Current.ProcessId != Source.Pid || !Automation.Compare(part, element) || found)
                        throw new Problem("Two Paint controls share the target. Expand the window and check again.");
                    found = true;
                }
                if (!found) throw new Problem("The Paint control moved. Preview the resize again.");
            }
        }

        // A linked resize needs only one value change. Never guess the mode
        // from two equal fields. A square in pixels could also read 100, 100.
        sealed class Fields
        {
            internal readonly AutomationElement Edit, OK;
            internal readonly int Percent;
            internal readonly IntPtr Handle;
            internal readonly int[] Id;
            internal readonly ValuePattern Horizontal;

            internal Fields(View view)
            {
                var dialog = view.Dialog ?? throw new Problem("In Paint, open Resize and skew, enter a percentage and leave the dialog open.");
                Handle = new IntPtr(dialog.Current.NativeWindowHandle);
                Id = Identity(dialog);
                var units = view.Named(dialog, ControlType.RadioButton, "Percentage", "Проценты", "В процентах");
                if (!units.Current.IsEnabled || !units.TryGetCurrentPattern(SelectionItemPattern.Pattern, out var item) ||
                    !((SelectionItemPattern)item).Current.IsSelected)
                    throw new Problem("Select Percentage in Paint. Pixel mode is a different operation.");
                Edit = view.Part(dialog, "HorizontalResizeTextBox", ControlType.Edit);
                var vertical = view.Part(dialog, "VerticalResizeTextBox", ControlType.Edit);
                Horizontal = (ValuePattern)Edit.GetCurrentPattern(ValuePattern.Pattern);
                var x = Horizontal.Current;
                var y = ((ValuePattern)vertical.GetCurrentPattern(ValuePattern.Pattern)).Current;
                if (!Edit.Current.IsEnabled || !vertical.Current.IsEnabled || x.IsReadOnly || y.IsReadOnly ||
                    x.Value != y.Value || !int.TryParse(x.Value, NumberStyles.None, CultureInfo.InvariantCulture, out Percent) ||
                    x.Value != Percent.ToString(CultureInfo.InvariantCulture))
                    throw new Problem("Keep the aspect ratio linked. Both percentages must match.");
                foreach (string axis in new[] { "Horizontal", "Vertical" })
                {
                    var skew = view.Part(dialog, axis + "SkewNumberBox", ControlType.Spinner);
                    if (((RangeValuePattern)skew.GetCurrentPattern(RangeValuePattern.Pattern)).Current.Value != 0 ||
                        ((ValuePattern)view.Part(skew, "InputBox", ControlType.Edit)
                            .GetCurrentPattern(ValuePattern.Pattern)).Current.Value is not ("0°" or "0"))
                        throw new Problem("Use zero skew on both axes.");
                }
                OK = view.Part(dialog, "PrimaryButton", ControlType.Button);
                if (!OK.Current.IsEnabled || OK.Current.Name is not ("OK" or "ОК"))
                    throw new Problem("Check the Resize and Skew dialog in Paint.");
            }

            internal bool Same(Fields other) => Handle == other.Handle && Id.SequenceEqual(other.Id);
        }

        [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr handle, uint relation);
        [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr handle, out uint pid);

        internal static bool Owned(VisionWindowSource source, IntPtr candidate) =>
            candidate != IntPtr.Zero && GetWindow(candidate, 4 /* GW_OWNER */) == source.Window &&
            GetWindowThreadProcessId(candidate, out uint pid) != 0 && pid == source.Pid;

        // A read-only lesson requires both an explicit ratio and an observed
        // outcome. A changed size alone could mean a crop, rotation or paste.
        // After Stop, retain only the original observation site and the two
        // sizes. No editor, file, formula, approval or UIA provider survives.
        internal sealed class ResultCheck
        {
            readonly System.Diagnostics.Stopwatch age = System.Diagnostics.Stopwatch.StartNew();
            readonly IntPtr window;
            readonly int[] root, canvas;
            readonly byte[] caption;
            readonly Size original, goal;

            internal ResultCheck(PaintScale plan)
            {
                window = plan.window;
                root = plan.root;
                canvas = plan.canvas;
                caption = plan.caption;
                original = plan.original;
                goal = plan.result;
            }

            internal bool Fits(VisionWindowSource source) =>
                source?.Window == window && age.ElapsedMilliseconds < 60000;

            internal Size? Read(VisionWindowSource source)
            {
                if (!Fits(source)) throw new Problem("Canvas check expired. Inspect Paint.");
                var view = new View(source);
                if (!root.SequenceEqual(Identity(view.Root)) || !canvas.SequenceEqual(Identity(view.Canvas)) ||
                    !caption.SequenceEqual(view.Caption()))
                    throw new Problem("The original Paint document is no longer identifiable. Nothing sent.");
                return view.Dialog == null ? view.Size : null;
            }

            internal string Describe(Size actual) => Describe(actual, original, goal);

            internal static string Describe(Size actual, Size original, Size goal)
            {
                string state = actual == goal ? "Matches the requested size" :
                    actual == original ? "Still at the original size" : "Different size";
                return $"{state} · {actual.Width} × {actual.Height} px. Read only. History unchanged.";
            }
        }

        internal sealed class Session
        {
            readonly ResultCheck check;
            Size firstRead;
            readonly ReplayCalculation saved;
            readonly PaintScale approved;
            readonly SizeSource request;
            readonly string folder;
            PaintScale plan;
            int[] dialog;
            IntPtr modal;
            readonly ReplayChange change = new();
            bool closing;
            internal string Status { get; private set; }
            internal bool Watching => check == null && approved == null && saved == null;
            internal bool ReadingResult => closing || change.State != ReplayChange.Result.Initial;
            internal int ReadDelay => change.Delay;
            internal bool Applying => approved != null;
            internal PaintScale Preview { get; private set; }
            internal bool Verified { get; private set; }
            internal ResultCheck PendingCheck { get; private set; }

            internal SizeSource VerifiedSource => Verified ? plan.request?.Route : null;
            internal SizeSource Request => request;
            internal RepeatSearch PendingOrder { get; private set; }

            internal Session(ReplayCalculation saved, PaintScale approved, SizeSource request, string folder)
            { this.saved = saved; this.approved = approved; this.request = request; this.folder = folder; }

            internal Session(ResultCheck check) => this.check = check ?? throw new ArgumentNullException(nameof(check));

            internal bool Read(VisionWindowSource source, CancellationToken stop, int now)
            {
                using var pixels = new ReplayTarget.Physical();
                try { return Observe(source, stop, now); }
                catch (Exception ex) when (plan != null && (Watching || Applying) &&
                    change.State != ReplayChange.Result.Checking && !closing &&
                    ex is ElementNotAvailableException or COMException or MissingPart)
                {
                    // A worker can be partway through reading the dialog
                    // when Paint tears it down. Discard this entire sample.
                    // Only a closed dialog and two fresh matching canvas
                    // reads can resolve it. Never replay any of the input.
                    closing = true;
                    Status = "Checking the resulting canvas dimensions in Paint…";
                    return false;
                }
                catch (MissingPart ex) { throw new Problem(ex.Message); }
            }

            bool Observe(VisionWindowSource source, CancellationToken stop, int now)
            {
                if (check != null)
                {
                    if (check.Read(source) is not Size size)
                    {
                        // Keep the original deadline. Only the operator can
                        // resolve an open dialog after the attempt stops.
                        PendingCheck = check;
                        Status = "Paint has an open dialog. Resolve it in Paint, then use Check size. Nothing sent.";
                        return true;
                    }
                    if (firstRead.IsEmpty)
                    {
                        firstRead = size;
                        Status = "Reading the Paint dimensions again…";
                        return false;
                    }
                    if (firstRead != size) throw new Problem("Canvas size changed during readback. Inspect Paint. Nothing sent.");
                    Status = check.Describe(size);
                    return true;
                }
                var view = new View(source);
                if (plan == null)
                {
                    if (Watching)
                    {
                        var fields = new Fields(view);
                        var rule = ReplayCalculation.FromPercent(fields.Percent) ??
                            throw new Problem("Use a whole percentage from 10% to 800% other than 100%. Leave the Paint dialog open.");
                        plan = new PaintScale(view, rule);
                        dialog = fields.Id;
                        modal = fields.Handle;
                        Status = $"Ready · Click OK in Paint for {plan.Summary}.";
                    }
                    else
                    {
                        if (view.Dialog != null) throw new Problem("Close the Paint dialog first, then preview the whole canvas.");
                        var selected = request == null ? null : new SizeSource.Reading(request, source, folder, stop);
                        ReplayCalculation fitted = null;
                        if (selected?.CheckSize(view.Size, out fitted) is string issue)
                        {
                            PendingOrder = selected.Order ?? throw new Problem(issue, canCorrectInput: true);
                            Status = PendingOrder.Plan.Choice?.CodeLast != null ?
                                $"{selected.Description}. {issue} Use Correct code order to show the other row." : issue;
                            return true;
                        }
                        plan = new PaintScale(view, saved, selected, fitted);
                        Status = "Checking the canvas dimensions again…";
                    }
                    return false;
                }
                plan.Check(view, !Applying && !Watching);
                if (!Applying && !Watching)
                {
                    if (view.Dialog != null || view.Size != plan.original || !plan.command.SequenceEqual(Identity(view.Resize)))
                        throw new Problem("The canvas or command changed. Preview the resize again.");
                    plan.request?.Check(source, folder, stop);
                    Status = (request?.ByFile == true ? "Size by file · " : plan.FromSelection ? "Selected size · " : "Preview · ") + plan.Summary +
                        ". This changes the open canvas once. No file is saved.";
                }
                else
                {
                    if (view.Dialog != null)
                    {
                        if (ReadingResult || new IntPtr(view.Dialog.Current.NativeWindowHandle) != modal ||
                            !dialog.SequenceEqual(Identity(view.Dialog)))
                            throw new Problem("The resize dialog changed. Check Paint.");
                        var fields = new Fields(view);
                        if (view.Size != plan.original || fields.Percent != plan.Rule.ScalePercent)
                            throw new Problem("The resize changed. Check Paint. Nothing learned.");
                        return false;
                    }
                    if (view.Size != plan.original && view.Size != plan.result)
                        throw new Problem("Unexpected canvas dimensions. Check Paint.");
                    switch (change.Observe(now, view.Size == plan.original))
                    {
                        case ReplayChange.Result.Waiting:
                            Status = "Waiting for Paint to report a new canvas size…";
                            return false;
                        case ReplayChange.Result.Checking:
                            Status = $"Paint shows {plan.Goal}. Checking again…";
                            return false;
                        case ReplayChange.Result.Confirmed:
                            break;
                        case ReplayChange.Result.Unchanged:
                            throw new Problem(Watching ? "Resize cancelled or unchanged. No operation learned." :
                                "New size not confirmed in time. Check Paint. No retry.");
                        default:
                            throw new Problem("The new canvas size did not hold. Check Paint.");
                    }
                    if (Applying)
                    {
                        try { plan.request?.Check(source, folder, stop); }
                        catch (Problem)
                        {
                            throw new Problem($"Paint reached {plan.Goal}, but the size request could not be confirmed. Check the canvas. No scale offered.");
                        }
                        Verified = true;
                        Status = "Verified · " + plan.Summary + ". Canvas size checked twice. File not saved.";
                        if (plan.FromSelection && plan.Rule.ScalePercent != plan.Basis.ScalePercent)
                        {
                            Preview = plan;
                            Status += " Save " + plan.Rule.Label + " to reuse this scale.";
                        }
                        return true;
                    }
                    Status = $"Size checked · {plan.Summary}. Save {plan.Rule.Label} for other apps.";
                }
                Preview = plan;
                return true;
            }

            // Only Paint may hand foreground to its owned modal. Bind the
            // actual dialog, check both percentages, and dispatch OK once.
            internal void Apply(VisionWindowSource source, uint mark, CancellationToken token,
                Func<bool> fresh, Action attempt)
            {
                using var pixels = new ReplayTarget.Physical();
                void Guard(View view, AutomationElement control, IntPtr front)
                {
                    approved.request?.Check(source, folder, token);
                    approved.Check(view, true);
                    if (view.Size != approved.original || front != source.Window && !Owned(source, front))
                        throw new Problem("The canvas or dialog changed. Review the resize again.");
                    view.CheckPoint(control, front);
                    if (!fresh() || !approved.Basis.Same(new ReplayCalculationStore(folder).Load()) ||
                        Geometry(source, out uint dpi) != approved.client || dpi != approved.dpi ||
                        ReplayTarget.Front != front ||
                        ControlWindow.Escape || mark == 0 || mark != ControlWindow.InputMark())
                        throw new Problem("Focus, input or the saved operation changed. Check Paint.");
                    token.ThrowIfCancellationRequested();
                }
                var initial = new View(source);
                if (initial.Dialog != null || !approved.command.SequenceEqual(Identity(initial.Resize)))
                    throw new Problem("Preview the Paint command again.");
                var open = (InvokePattern)initial.Resize.GetCurrentPattern(InvokePattern.Pattern);
                Guard(initial, initial.Resize, source.Window);
                attempt();
                open.Invoke();
                // Wait for this app to expose a dialog. No command is retried.
                for (int i = 0; i < 15 && !Owned(source, ReplayTarget.Front); ++i)
                    if (token.WaitHandle.WaitOne(50)) token.ThrowIfCancellationRequested();
                var start = new View(source);
                var fields = new Fields(start);
                if (fields.Percent != 100 || fields.Handle == IntPtr.Zero)
                    throw new Problem("Paint did not open a fresh 100% resize. Check the dialog.");
                Guard(start, fields.Edit, fields.Handle);
                fields.Horizontal.SetValue(approved.Rule.ScalePercent.ToString(CultureInfo.InvariantCulture));

                var review = new View(source);
                var updated = new Fields(review);
                if (!fields.Same(updated) || updated.Percent != approved.Rule.ScalePercent ||
                    !Automation.Compare(fields.Edit, updated.Edit) || !Automation.Compare(fields.OK, updated.OK))
                    throw new Problem("Paint did not link both axes. Check the dialog manually.");
                var ok = (InvokePattern)updated.OK.GetCurrentPattern(InvokePattern.Pattern);
                Guard(review, updated.OK, updated.Handle);
                ok.Invoke();
                plan = approved;
                dialog = updated.Id;
                modal = updated.Handle;
                Status = "Checking the new canvas size in Paint…";
            }
        }
    }
}
