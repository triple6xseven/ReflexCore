using System;
using System.IO;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using Forms = System.Windows.Forms;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    Action stopFolderCheck;

    Action AddDirectFolderCheck(StackPanel content, TextBox input)
    {
        if (actions?.Preview == null) return null;
        var panel = new StackPanel { Visibility = Visibility.Collapsed };
        var description = Detail("");
        var status = Detail("");
        AutomationProperties.SetName(status, "Folder check result");
        AutomationProperties.SetLiveSetting(status, AutomationLiveSetting.Polite);
        var path = new TextBox { MaxLength = 1024, MinWidth = 100, MinHeight = 32 };
        AutomationProperties.SetName(path, "Folder to inspect");
        path.SetResourceReference(StyleProperty, "LivingInput");
        var location = new DockPanel();
        var controls = new WrapPanel();
        CancellationTokenSource active = null;
        FolderInspectionResult.Preview preview = null;
        var browse = LivingButton("Browse…", () =>
        {
            using var picker = new Forms.FolderBrowserDialog {
                Description = "Select the folder to check. Subfolders are excluded.", ShowNewFolderButton = false
            };
            if (picker.ShowDialog() == Forms.DialogResult.OK) path.Text = picker.SelectedPath;
        });
        DockPanel.SetDock(browse, Dock.Right);
        browse.Margin = new Thickness(8, 0, 0, 0);
        location.Children.Add(browse);
        location.Children.Add(path);
        var cancel = LivingButton("Cancel folder check", () => stopFolderCheck?.Invoke());
        var shelf = LivingButton("Open Shelf", ShowShelfWidget);
        Button run = null;
        run = LivingButton("Check folder", () => Start(false), true);
        cancel.Margin = new Thickness(8, 0, 0, 0);
        controls.Children.Add(run);
        controls.Children.Add(shelf);
        controls.Children.Add(cancel);
        panel.Children.Add(description);
        Space(panel, location, 5);
        Space(panel, controls, 5);
        Space(panel, status, 5);
        Space(content, panel, 5);

        void Refresh()
        {
            bool bound = preview != null && !preview.ShelfPng;
            shelf.Visibility = preview?.ShelfPng == true ? Visibility.Visible : Visibility.Collapsed;
            string stopLabel = bound ? "Cancel folder check" : "Cancel preview";
            cancel.Content = stopLabel;
            AutomationProperties.SetName(cancel, stopLabel);
            location.Visibility = run.Visibility = bound ? Visibility.Visible : Visibility.Collapsed;
            path.IsEnabled = browse.IsEnabled = active == null;
            run.IsEnabled = bound && active == null && !String.IsNullOrWhiteSpace(path.Text);
            cancel.Visibility = active == null ? Visibility.Collapsed : Visibility.Visible;
        }
        void Clear()
        {
            var pending = active;
            active = null;
            pending?.Cancel();
            if (preview?.ShelfPng == true) revokeAgentPng?.Invoke();
            preview = null;
            path.Clear();
            description.Text = status.Text = "";
            panel.Visibility = Visibility.Collapsed;
        }
        stopFolderCheck = () =>
        {
            if (active == null) return;
            active.Cancel();
            status.Text = preview == null ? "Cancelling preview…" : "Cancelling folder check…";
        };
        input.TextChanged += (_, _) => Clear();
        path.TextChanged += (_, _) => { status.Text = ""; Refresh(); };
        input.IsVisibleChanged += (_, _) => { if (!input.IsVisible) Clear(); };
        Closed += (_, _) => Clear();

        async void Start(bool resolving)
        {
            var brief = input.Text;
            string selected = path.Text;
            var contract = preview;
            if (active != null || String.IsNullOrWhiteSpace(brief) || (!resolving && (contract == null || contract.ShelfPng))) return;
            long selection = batchRevision;
            using var operation = new CancellationTokenSource();
            active = operation;
            panel.Visibility = Visibility.Visible;
            status.Text = resolving ? "Checking available skills…" : "Checking direct files and verifying the result…";
            Refresh();
            bool Current() => active == operation && brief == input.Text && input.IsVisible &&
                (resolving || (path.Text == selected && preview == contract));
            try
            {
                var response = await Task.Run(() =>
                {
                    var json = new JavaScriptSerializer { MaxJsonLength = 16384, RecursionLimit = 12 };
                    var body = resolving ? json.Serialize(new { brief }) :
                        json.Serialize(new { brief, folder = selected, contract.skill, contract.version, contract.verifier });
                    var output = FolderWorker.Request(projectRoot, resolving ? "handoff --preview-selection" :
                        "handoff --check-folder", body, operation.Token, null, out var error);
                    return (output, error);
                }, operation.Token);
                if (!Current() || operation.IsCancellationRequested) return;
                if (response.output == null)
                {
                    status.Text = FolderInspectionResult.Failure(response.error, resolving);
                    return;
                }
                if (resolving)
                {
                    preview = FolderInspectionResult.ReadPreview(response.output);
                    if (preview == null)
                    {
                        Clear();
                        Dispatch(() => actions?.Preview?.Invoke(brief.Trim()));
                        return;
                    }
                    description.Text = preview.Summary;
                    status.Text = preview.ShelfPng
                        ? previewAgentPng?.Invoke(selection) ?? "Open Reflex Batch to check the selected image."
                        : "Select a folder or paste its full local path.";
                }
                else status.Text = FolderInspectionResult.Display(response.output, null, contract) ??
                    "This result could not be verified against the preview. Preview the task again.";
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException or InvalidOperationException
                or ArgumentException or System.ComponentModel.Win32Exception or AggregateException or OperationCanceledException)
            {
                if (Current()) status.Text = "Could not verify the request. Preview the task again.";
            }
            finally
            {
                if (active == operation)
                {
                    if (operation.IsCancellationRequested)
                        status.Text = resolving ? "Preview cancelled." : "Folder check cancelled.";
                    active = null;
                    Refresh();
                }
            }
        }

        return () =>
        {
            if (active != null) return;
            Clear();
            Start(true);
        };
    }
}
