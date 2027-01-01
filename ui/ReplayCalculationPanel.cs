using ReflexCore.Vision;
using System;
using System.Linq;
using System.Windows;
using System.Windows.Controls;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed partial class ReplayDesk
    {
        sealed partial class TaskPanel
        {
            ReplayCalculation calculation;
            ReplayCalculationStore calculationStore;
            readonly TextBlock calculationHint = Detail("");
            readonly DockPanel calculationSources;
            Button readCalculation, readScale, previewScale, sizeFromText, paintTask, teachNumbers, nextSize, continueSize;
            // These live only in this panel. No dimensions, labels from the
            // document, formula or approval are carried to the next request.
            VisionWindowSource sizePaint;
            ReplayAppSurface.SizeSource lastSize;
            string SizeHint => lastSize?.ByFile == true ?
                "Select another file in the same folder view. Look up its size in the same list and preview it in Paint." :
                "Read a new size from the last verified editor tab and preview it in the same Paint window.";
            readonly TextBlock teachHint = Detail("");
            const string GeneralTeaching = "Wait for Ready. Click a search option, switch tabs or scroll to an edge. For two steps, start with a search option or open Settings.";
            bool PaintSelected => SelectedApp?.Label.StartsWith("mspaint ", StringComparison.OrdinalIgnoreCase) == true;

            void ShowScales(bool selected)
            {
                teachHint.Text = PaintSelected ?
                    "Use Size from text for a selection or Tasks → Size by file for a list. To teach a scale, leave Resize and skew open, click Read scale, wait for Ready and click OK in Paint within 90 seconds." :
                    GeneralTeaching;
                sizeFromText.Visibility = readScale.Visibility = PaintSelected ? Visibility.Visible : Visibility.Collapsed;
                sizeFromText.IsEnabled = readScale.IsEnabled = selected && calculation != null;
                previewScale.Visibility = PaintSelected && calculation?.ScalePercent > 0 ?
                    Visibility.Visible : Visibility.Collapsed;
                previewScale.Content = "Preview " + calculation?.Label;
                previewScale.IsEnabled = selected && calculation?.ScalePercent > 0;
            }

            void PickNumberInput()
            {
                var answer = SelectedApp;
                if (!desk.CanSwitch || !InApps || answer == null || calculation == null) return;
                var choices = ObservationWindows.Choices().Select(ReplayTarget.AppChoice).ToArray();
                WindowMenu(teachNumbers, choices, "Select an answer here and show the input in a separate Explorer, Notepad or Calculator window.",
                    (window, label) =>
                {
                    if (answer.SameWindow(window)) return null;
                    string kind = ReplayTarget.ExplorerCandidate(window) ? "File number" :
                        ReplayTarget.IsEditor(window) ? "Selection" :
                        window.Label.StartsWith("CalculatorApp ", StringComparison.OrdinalIgnoreCase) ? "Display" : null;
                    return kind == null ? null : WindowItem($"Input · {kind} · {label}", () =>
                    {
                        if (answer.SameWindow(SelectedApp)) RunApp(ReplayAppMode.ReadNumbers, inputWindow: window);
                    });
                });
            }

            void PickSizeSource() => PickSizeEditor(null);

            void PickSizeEditor(VisionWindowSource explorer)
            {
                var paint = SelectedApp;
                if (!desk.CanSwitch || !InApps || !PaintSelected || calculation == null) return;
                var choices = ObservationWindows.Choices().Select(ReplayTarget.AppChoice).ToArray();
                string hint = explorer == null ? "Select a size such as 320 × 180 px in a separate Notepad window." :
                    "Open a size list in Notepad, one code | size per line.";
                WindowMenu(sizeFromText, choices, hint, (editor, label) =>
                    ReplayTarget.IsEditor(editor) && !paint.SameWindow(editor) ?
                    WindowItem(explorer == null ? label : "2/2 · Size list · " + label, () =>
                    {
                        if (paint.SameWindow(SelectedApp))
                            RunApp(ReplayAppMode.PreviewScale, sizeSource: new ReplayAppSurface.SizeSource(editor, explorer));
                    }) : null);
            }

            void ShowSizeOrder(ReplayAppSurface.RepeatSearch lesson)
            {
                bool changing = lesson.Plan.Choice?.CodeLast != null;
                repeatSearch.Content = changing ? "Correct code order" : "Teach code order";
                repeatSearch.ToolTip = changing ?
                    "After Ready, show the other size for this code. This replaces any resize preview and updates File status too." :
                    "Wait for Ready, then drag over the full first or last size in this list.";
            }

            void PreviewTaughtSize(ReplayAppSurface.RepeatSearch lesson)
            {
                if (lesson.SizeCanvas == null || !lesson.Fits(SelectedApp)) return;
                try
                {
                    if (!lesson.Plan.ChoiceCurrent(desk.choiceFolder))
                    { appStatus.Text = "Code order changed. Request Size by file again."; return; }
                }
                catch (Exception) { appStatus.Text = "Could not read the code order. Request Size by file again."; return; }
                SelectBoundWindow(lesson.SizeCanvas);
                RunApp(ReplayAppMode.PreviewScale, sizeSource: new ReplayAppSurface.SizeSource(lesson.Destination, lesson.Source));
            }

            internal void OpenSizeRequest(bool repeat, bool byFile = false)
            {
                if (!desk.CanSwitch) return;
                OpenApps();
                if (!appReady || !InApps) return;
                if (calculation == null) { appStatus.Text = "Could not read the saved operation."; return; }
                var windows = appWindow.Items.Cast<VisionWindowSource>().ToArray();
                var canvases = windows.Where(w => w.Label.StartsWith("mspaint ", StringComparison.OrdinalIgnoreCase)).ToArray();
                if (repeat)
                {
                    var paint = sizePaint == null ? null : canvases.FirstOrDefault(w => w.SameWindow(sizePaint));
                    if (paint == null || lastSize == null || !lastSize.Present(windows))
                    {
                        lastSize = null;
                        sizePaint = null;
                        appStatus.Text = "A previous window is missing. Request Size from text or Size by file again.";
                        return;
                    }
                    appWindow.SelectedItem = paint;
                    if (paint.SameWindow(SelectedApp)) RunApp(ReplayAppMode.PreviewScale, sizeSource: lastSize);
                    return;
                }

                void ChooseSource(VisionWindowSource paint)
                {
                    appWindow.SelectedItem = paint;
                    // Finish the previous picker before opening the next one.
                    void AfterPicker(Action show) => sizeFromText.Dispatcher.BeginInvoke(
                        System.Windows.Threading.DispatcherPriority.Input, new Action(() =>
                    {
                        if (desk.panel?.IsActive == true && desk.CanSwitch && InApps && paint.SameWindow(SelectedApp)) show();
                    }));
                    if (!byFile) { AfterPicker(PickSizeSource); return; }
                    AfterPicker(() => WindowMenu(appWindow, windows, "Select one file with a code in Explorer.",
                        (window, label) => ReplayTarget.ExplorerCandidate(window) ?
                        WindowItem("1/2 · File · " + label, () => AfterPicker(() => PickSizeEditor(window))) : null));
                }
                if (canvases.Length == 1) ChooseSource(canvases[0]);
                else WindowMenu(appWindow, canvases, "Open a canvas in Windows Paint and request the size again.",
                    (paint, label) => WindowItem(label, () => ChooseSource(paint)));
            }

            void PickPaint()
            {
                if (!desk.CanSwitch || calculation?.ScalePercent is not > 0) return;
                var previous = calculation;
                OpenApps();
                if (!appReady || !InApps) return;
                if (!previous.Same(calculation)) { appStatus.Text = "The saved operation changed. Check Tasks."; return; }
                WindowMenu(appWindow, appWindow.Items.Cast<ReflexCore.Vision.VisionWindowSource>().ToArray(),
                    "Open an image in Windows Paint, then choose its window and preview the scale.", (source, label) =>
                    source.Label.StartsWith("mspaint ", StringComparison.OrdinalIgnoreCase) ? WindowItem(label, () =>
                    {
                        appWindow.SelectedItem = source;
                        if (source.SameWindow(SelectedApp)) RunApp(ReplayAppMode.PreviewScale);
                    }) : null);
            }

            void LoadCalculation()
            {
                calculationStore = new ReplayCalculationStore(desk.choiceFolder);
                try { calculation = calculationStore.Load(); }
                catch (Exception) { calculation = null; }
            }

            void SaveCalculation()
            {
                if (!desk.CanSwitch || !InApps || appPreview?.Calculation == null) return;
                var preview = appPreview;
                ClearAppPreview();
                if (!preview.Fits(SelectedSkill, SelectedApp) || DropClosedApp())
                { appStatus.Text = "Read the calculation again."; RefreshApps(); return; }
                try { calculation = calculationStore.Replace(calculation, preview.Calculation); }
                catch (Exception)
                {
                    LoadCalculation();
                    appStatus.Text = "The calculation changed or could not be saved. Read it again.";
                    RefreshApps();
                    return;
                }
                if (preview.NumberWindows is { } sites && ReplayTarget.IsEditor(SelectedApp))
                {
                    try
                    {
                        var next = sites.Next(calculation, appStore.Load(), matchChoice);
                        if (next != null && next.Plan.ChoiceCurrent(desk.choiceFolder))
                        {
                            ResumeLookup(next);
                            string hint = sites.Kind switch
                            {
                                ReplayTextRequest.Input.Selection => "Highlight a new number in the source editor.",
                                ReplayTextRequest.Input.ExplorerNumber => "Pick another file in the same folder view.",
                                _ => "Show a new number in Calculator."
                            };
                            appStatus.Text = hint + " Check next previews a match here. Open Tasks to use another app.";
                            RefreshApps();
                            return;
                        }
                    }
                    catch (Exception)
                    {
                        appStatus.Text = "Operation saved. Could not prepare the next search. Open Tasks to start a new one.";
                        RefreshApps();
                        return;
                    }
                }
                Switch(true);
            }

            DockPanel CalculationRow()
            {
                Button Use(string label, ReplayTextRequest.Input input) => desk.Button(label, () =>
                {
                    if (calculation?.Saved == true && desk.CanSwitch)
                        OpenLookup(ReplayTextRequest.Calculate(input, calculation));
                });
                var forget = desk.Button("Forget operation", () =>
                {
                    if (!desk.CanSwitch || calculation?.Saved != true) return;
                    try
                    {
                        calculation = calculationStore.Replace(calculation, null);
                        lastSize = null;
                        sizePaint = null;
                    }
                    catch (Exception) { LoadCalculation(); desk.Say("The operation changed or could not be cleared."); }
                    ShowCalculation();
                });
                paintTask = desk.Button("Paint…", PickPaint);
                paintTask.ToolTip = "Preview the saved scale on an open Paint canvas. No resize until you approve.";
                var row = Row(calculationHint, Use("Selected number", ReplayTextRequest.Input.Selection),
                    Use("File number", ReplayTextRequest.Input.ExplorerNumber), paintTask, forget);
                row.Visibility = Visibility.Collapsed;
                return row;
            }

            void ShowCalculation()
            {
                nextSize.Visibility = lastSize != null ? Visibility.Visible : Visibility.Collapsed;
                nextSize.ToolTip = SizeHint;
                bool active = calculation?.Saved == true;
                calculationHint.Text = active ? $"Apply {calculation.Label} to" : "";
                paintTask.Visibility = calculation?.ScalePercent > 0 ? Visibility.Visible : Visibility.Collapsed;
                calculationSources.Visibility = active ? Visibility.Visible : Visibility.Collapsed;
            }
        }
    }
}
