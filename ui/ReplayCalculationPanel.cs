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
            Button readCalculation, readScale, previewScale, sizeFromText, paintTask, teachNumbers;
            readonly TextBlock teachHint = Detail("");
            const string GeneralTeaching = "Wait for Ready. Click a search option, switch tabs or scroll to an edge. For two steps, start with a search option or open Settings.";
            bool PaintSelected => SelectedApp?.Label.StartsWith("mspaint ", StringComparison.OrdinalIgnoreCase) == true;

            void ShowScales(bool selected)
            {
                teachHint.Text = PaintSelected ?
                    "Select a size in an editor, then choose Size from text. To teach a percentage, leave Resize and skew open, click Read scale, wait for Ready and click OK in Paint within 90 seconds." :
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

            void PickSizeSource()
            {
                var paint = SelectedApp;
                if (!desk.CanSwitch || !InApps || !PaintSelected || calculation == null) return;
                var choices = ObservationWindows.Choices().Select(ReplayTarget.AppChoice).ToArray();
                WindowMenu(sizeFromText, choices, "Select a size such as 320 × 180 px in a separate Notepad window.",
                    (editor, label) => ReplayTarget.IsEditor(editor) && !paint.SameWindow(editor) ? WindowItem(label, () =>
                    {
                        if (paint.SameWindow(SelectedApp)) RunApp(ReplayAppMode.PreviewScale, inputWindow: editor);
                    }) : null);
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
                    try { calculation = calculationStore.Replace(calculation, null); }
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
                bool active = calculation?.Saved == true;
                calculationHint.Text = active ? $"Apply {calculation.Label} to" : "";
                paintTask.Visibility = calculation?.ScalePercent > 0 ? Visibility.Visible : Visibility.Collapsed;
                calculationSources.Visibility = active ? Visibility.Visible : Visibility.Collapsed;
            }
        }
    }
}
