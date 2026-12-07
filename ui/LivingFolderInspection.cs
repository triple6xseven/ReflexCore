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

public static class FolderInspectionResult
{
    sealed class Receipt
    {
        public string schema { get; set; }
        public string model { get; set; }
        public int files_witnessed { get; set; }
        public int elapsed_ms { get; set; }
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
            receipt.files_witnessed is < 1 or > 16 || receipt.elapsed_ms < 0 ||
            receipt.results == null || receipt.results.Length is < 1 or > 3) return null;

        var lines = new List<string>
        {
            FormattableString.Invariant($"{receipt.model} · Verified {receipt.files_witnessed} files in {receipt.elapsed_ms / 1000.0:0.00} s")
        };
        if (receipt.replanned) lines.Add("The folder changed before execution. Reflex checked the updated contents.");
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
        var cancel = LivingButton("Cancel inspection", () => { });
        cancel.Margin = new Thickness(8, 0, 0, 0);
        cancel.IsEnabled = false;
        AutomationProperties.SetLiveSetting(result, AutomationLiveSetting.Polite);
        Button run = null;
        CancellationTokenSource active = null;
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
            result.Text = "Inspecting the selected folder…";
            try
            {
                var response = await Task.Run(() => actions.InspectFolder(folder, brief, operation.Token));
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
        cancel.Click += (_, _) => active?.Cancel();
        Closed += (_, _) => active?.Cancel();
        controls.Children.Add(run);
        controls.Children.Add(cancel);
        Space(content, Detail("Ask about empty files, exact duplicates or the largest files."), 4);
        Space(content, controls, 4);
        Space(content, result, 4);
    }
}

