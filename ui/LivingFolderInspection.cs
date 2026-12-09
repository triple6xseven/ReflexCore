using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using Forms = System.Windows.Forms;

namespace ReflexCore.Studio;

public enum FolderInspectionStage
{
    Planning,
    Verifying,
    Replanning
}

public static class FolderInspectionResult
{
    sealed class Receipt
    {
        public string schema { get; set; }
        public string status { get; set; }
        public string objective { get; set; }
        public string decision_source { get; set; }
        public string verification { get; set; }
        public string model { get; set; }
        public int files_witnessed { get; set; }
        public int elapsed_ms { get; set; }
        public int decision_count { get; set; }
        public bool replanned { get; set; }
        public Result[] results { get; set; }
    }

    sealed class Result
    {
        public string tool { get; set; }
        public string[][] groups { get; set; }
    }

    static readonly Dictionary<string, string> Labels = new()
    {
        ["find_empty"] = "Empty files",
        ["find_duplicate_content"] = "Files with identical contents",
        ["find_largest"] = "Largest files"
    };

    static bool ValidName(string name) =>
        !String.IsNullOrWhiteSpace(name) && name != "." && name != ".." && name.Length <= 80 &&
        name.IndexOfAny(Path.GetInvalidFileNameChars()) < 0 && !name.Any(c => Char.IsControl(c) ||
            Char.GetUnicodeCategory(c) == UnicodeCategory.Format);

    public static string Display(string output, string model)
    {
        var receipt = new JavaScriptSerializer { MaxJsonLength = 16384, RecursionLimit = 12 }.Deserialize<Receipt>(output);
        if (receipt?.schema != "reflexcore.folder.inspection.v1" || receipt.model != model ||
            receipt.status != "completed" || receipt.decision_source != "local_model" ||
            receipt.verification != "pinned_inventory" ||
            String.IsNullOrWhiteSpace(receipt.objective) || receipt.objective.Length > 240 ||
            receipt.objective.Any(c => Char.IsControl(c) || Char.GetUnicodeCategory(c) == UnicodeCategory.Format) ||
            receipt.files_witnessed is < 1 or > 16 || receipt.elapsed_ms < 0 ||
            receipt.decision_count is < 1 or > 5 ||
            receipt.results == null || receipt.results.Length is < 1 or > 3) return null;

        var lines = new List<string>
        {
            $"Objective — {receipt.objective}",
            $"Skill decisions — Local model ({receipt.model})",
            FormattableString.Invariant($"Verified against the folder inventory for {receipt.files_witnessed} files in {receipt.elapsed_ms / 1000.0:0.00} s")
        };
        if (receipt.decision_count > 1)
            lines.Add($"Model decisions — {receipt.decision_count}");
        if (receipt.replanned) lines.Add("The folder inventory changed. Reflex requested a new decision using the updated inventory.");
        lines.Add("Executed skills and results");
        var seen = new HashSet<string>();
        foreach (var result in receipt.results)
        {
            if (result?.tool == null || !Labels.TryGetValue(result.tool, out var label) || !seen.Add(result.tool) ||
                result.groups == null || result.groups.Length > receipt.files_witnessed) return null;
            var files = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            foreach (var group in result.groups)
            {
                if (group == null || group.Length > receipt.files_witnessed ||
                    (result.tool == "find_duplicate_content" ? group.Length < 2 : group.Length != 1) ||
                    group.Any(name => !ValidName(name) || !files.Add(name))) return null;
            }
            if (files.Count > receipt.files_witnessed ||
                (result.tool == "find_largest" && files.Count == 0)) return null;
            lines.Add(label);
            if (result.groups.Length == 0) lines.Add("  None");
            else lines.AddRange(result.groups.Select(group => "  " + String.Join(" · ", group)));
        }
        return String.Join(Environment.NewLine, lines);
    }
}

public sealed partial class StudioWindow
{
    void AddFolderInspection(StackPanel content, TextBox input)
    {
        if (actions?.InspectFolder == null) return;
        var controls = new WrapPanel();
        var result = Detail("");
        CancellationTokenSource active = null;
        var cancel = LivingButton("Cancel inspection", () =>
        {
            active?.Cancel();
            result.Text = "Cancelling inspection…";
        });
        cancel.Margin = new Thickness(8, 0, 0, 0);
        cancel.IsEnabled = false;
        AutomationProperties.SetLiveSetting(result, AutomationLiveSetting.Polite);
        Button run = null;
        void EnableRun() => run.IsEnabled = active == null && !String.IsNullOrWhiteSpace(input.Text);
        run = LivingButton("Inspect a folder with the local model", async () =>
        {
            var brief = input.Text.Trim();
            if (active != null || brief.Length == 0) return;
            using var picker = new Forms.FolderBrowserDialog
            {
                Description = "Select a folder for read-only inspection.",
                ShowNewFolderButton = false
            };
            if (Encoding.UTF8.GetByteCount(brief) > 768)
            {
                result.Text = "Describe what to inspect in a shorter request.";
                return;
            }
            var owner = new StudioDialogOwner(new System.Windows.Interop.WindowInteropHelper(this).Handle);
            if (picker.ShowDialog(owner) != Forms.DialogResult.OK) return;
            var folder = picker.SelectedPath;
            using var operation = new CancellationTokenSource();
            active = operation;
            EnableRun();
            cancel.IsEnabled = true;
            result.Text = "Checking the inspection request and selected folder…";
            var progress = new Progress<FolderInspectionStage>(stage =>
            {
                if (active != operation || operation.IsCancellationRequested) return;
                result.Text = stage switch
                {
                    FolderInspectionStage.Planning => "Waiting for the local model to select a skill…",
                    FolderInspectionStage.Verifying => "Running the selected inspection and verifying its result…",
                    FolderInspectionStage.Replanning => "Updating the decision from verified folder evidence…",
                    _ => result.Text
                };
            });
            try
            {
                var response = await Task.Run(() => actions.InspectFolder(folder, brief, operation.Token, progress));
                result.Text = operation.IsCancellationRequested ? "Inspection cancelled." :
                    response ?? "Inspection unavailable. Check your local model and folder access.";
            }
            finally
            {
                active = null;
                cancel.IsEnabled = false;
                EnableRun();
            }
        });
        EnableRun();
        input.TextChanged += (_, _) => EnableRun();
        Closed += (_, _) => active?.Cancel();
        controls.Children.Add(run);
        controls.Children.Add(cancel);
        Space(content, Detail("Try “Find empty files” or “Find exact duplicates. If none are found, show the largest files.”"), 4);
        Space(content, controls, 4);
        Space(content, result, 4);
    }
}

