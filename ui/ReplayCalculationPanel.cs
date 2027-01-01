using System;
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
            Button readCalculation;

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
                Switch(true);
            }

            DockPanel CalculationRow()
            {
                Button Use(string label, ReplayTextRequest.Input input) => desk.Button(label, () =>
                {
                    if (calculation?.Saved == true && desk.CanSwitch)
                        OpenAppList(true, ReplayTextRequest.Calculate(input, calculation));
                });
                var forget = desk.Button("Forget operation", () =>
                {
                    if (!desk.CanSwitch || calculation?.Saved != true) return;
                    try { calculation = calculationStore.Replace(calculation, null); }
                    catch (Exception) { LoadCalculation(); desk.Say("The operation changed or could not be cleared."); }
                    ShowCalculation();
                });
                var row = Row(calculationHint, Use("Selected number", ReplayTextRequest.Input.Selection),
                    Use("File number", ReplayTextRequest.Input.ExplorerNumber), forget);
                row.Visibility = Visibility.Collapsed;
                return row;
            }

            void ShowCalculation()
            {
                bool active = calculation?.Saved == true;
                calculationHint.Text = active ? $"Find result of {calculation.Label} from" : "";
                calculationSources.Visibility = active ? Visibility.Visible : Visibility.Collapsed;
            }
        }
    }
}
