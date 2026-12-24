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
        public string skill { get; set; }
        public int version { get; set; }
        public string verifier { get; set; }
        public long? largest_bytes { get; set; }
        public object[] model_requests { get; set; }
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

    internal sealed class Preview
    {
        public string schema { get; set; }
        public string status { get; set; }
        public string skill { get; set; }
        public int version { get; set; }
        public string tool { get; set; }
        public string verifier { get; set; }

        public bool ShelfPng => tool == "preview_shelf_png";
        public string Summary => ShelfPng ?
            "WebP → PNG · Preview only · No model\nReview the destination in Reflex Batch. Only Convert to PNG writes an image." :
            Labels[tool] + " · Read only · No model\n" +
            "Up to 16 files in one local folder. Subfolders are excluded. " +
            (tool == "find_duplicate_content"
                ? "Compares bytes of nonempty files with matching sizes, up to 1 MiB per file."
                : tool == "find_largest" ? "Checks file sizes and shows every tie." : "Checks file sizes only.");
    }

    internal static Preview ReadPreview(string output)
    {
        // Count fields only after refusing duplicate decoded names: the Framework
        // dictionary silently overwrites earlier members before exposing its Keys.
        if (!ValidJsonMembers(output, 4096, 4, StringComparer.Ordinal))
            throw new InvalidDataException("Unexpected skill preview.");
        // Only an unsupported object with two exact parsed fields may enter the legacy
        // fallback; typed DTO conversion alone discards unexpected properties.
        var wire = new JavaScriptSerializer { MaxJsonLength = 4096, RecursionLimit = 4 }
            .DeserializeObject(output) as Dictionary<string, object>;
        bool Has(string key) => wire != null && wire.Keys.Contains(key, StringComparer.Ordinal);
        if (Has("schema") && Has("status") &&
            wire["schema"] is string schema && schema == "reflexcore.selection.preview.v1" &&
            wire["status"] is string status)
        {
            if (status == "unsupported" && wire.Count == 2) return null;
            if (status == "selection_required" && wire.Count == 6 &&
                Has("skill") && Has("version") && Has("tool") && Has("verifier") &&
                wire["skill"] is string skill && wire["version"] is int version && version == 1 &&
                wire["tool"] is string tool && wire["verifier"] is string verifier &&
                (skill, tool, verifier) is
                    ("folder.find_empty", "find_empty", "pinned_file_length_v1") or
                    ("folder.find_largest", "find_largest", "pinned_file_size_maximum_v1") or
                    ("folder.find_duplicate_content", "find_duplicate_content", "bounded_pinned_byte_equality_v1") or
                    ("shelf.preview_webp_png", "preview_shelf_png", "shelf_webp_png_destination_v1"))
                return new Preview { schema = schema, status = status, skill = skill, version = version,
                    tool = tool, verifier = verifier };
        }
        throw new InvalidDataException("Unexpected skill preview.");
    }

    internal static string Failure(string error, bool resolving)
    {
        if (resolving) return "Could not check the skill registry. Preview the task again.";
        if (error?.Contains("no files to suggest") == true)
            return "No direct files to check. Choose a folder with at least one file.";
        if (error?.Contains("one MiB") == true)
            return "Some same-size files exceed 1 MiB. No complete comparison is available.";
        if (error?.Contains("multiple hard links") == true)
            return "A file has multiple hard links. Select a folder without linked files.";
        if (error?.Contains("smaller handoff folder") == true || error?.Contains("sixteen files") == true)
            return "Choose up to 16 direct files with short names in a folder with at most 128 entries.";
        if (error?.Contains("changed") == true || error?.Contains("no longer matches") == true)
            return "The selection changed. Review the folder and preview the request again.";
        if (error?.Contains("stopped") == true) return "Folder check stopped.";
        return "Unable to verify this folder. Use a full local path with accessible files and no links or placeholders.";
    }

    static readonly UTF8Encoding StrictUtf8 = new(false, true);

    // Keep the native filename for identity checks; only the display form is
    // escaped/quoted. Windows leaf names cannot contain the escape delimiters.
    static string DisplayName(string name)
    {
        if (String.IsNullOrEmpty(name) || name.Length > 80 ||
            name.EndsWith(" ", StringComparison.Ordinal) || name.EndsWith(".", StringComparison.Ordinal) ||
            name.IndexOfAny(new[] { '<', '>', ':', '"', '/', '\\', '|', '?', '*' }) >= 0) return null;
        try { if (StrictUtf8.GetByteCount(name) > 80) return null; }
        catch (EncoderFallbackException) { return null; }
        var stem = new string(name.Split('.')[0].TrimEnd().Select(c =>
            c is >= 'a' and <= 'z' ? (char)(c - 'a' + 'A') : c).ToArray());
        if (stem is "CON" or "PRN" or "AUX" or "NUL" or "CONIN$" or "CONOUT$" or "CLOCK$" ||
            stem.Length == 4 && (stem.StartsWith("COM", StringComparison.Ordinal) ||
                stem.StartsWith("LPT", StringComparison.Ordinal)) &&
                stem[3] is >= '0' and <= '9' or '¹' or '²' or '³') return null;

        var shown = new StringBuilder().Append('"');
        for (int i = 0; i < name.Length;)
        {
            int codepoint = Char.ConvertToUtf32(name, i);
            int width = codepoint > 0xffff ? 2 : 1;
            var category = CharUnicodeInfo.GetUnicodeCategory(name, i);
            if (category == UnicodeCategory.Control) return null;
            if (category is UnicodeCategory.Format or UnicodeCategory.LineSeparator or UnicodeCategory.ParagraphSeparator ||
                category == UnicodeCategory.SpaceSeparator && codepoint != ' ')
                shown.Append("<U+").Append(codepoint.ToString("X4", CultureInfo.InvariantCulture)).Append('>');
            else shown.Append(name, i, width);
            i += width;
        }
        return shown.Append('"').ToString();
    }

    // JavaScriptSerializer can repair unpaired escaped UTF-16 to U+FFFD.
    // Refuse the malformed wire value before that lossy conversion, without
    // rejecting a genuine replacement character or an escaped literal backslash.
    static bool JsonCodeUnit(string output, int start, out int unit)
    {
        unit = 0;
        if (start + 4 > output.Length) return false;
        for (int i = start; i < start + 4; i++)
        {
            char c = output[i];
            int digit = c is >= '0' and <= '9' ? c - '0' :
                c is >= 'a' and <= 'f' ? c - 'a' + 10 :
                c is >= 'A' and <= 'F' ? c - 'A' + 10 : -1;
            if (digit < 0) return false;
            unit = unit * 16 + digit;
        }
        return true;
    }

    // Read a complete JSON string, preserving the existing surrogate check.
    // Decode escapes here because escaped and literal spellings name the same member.
    static bool JsonString(string output, ref int index, out string decoded)
    {
        decoded = null;
        var value = new StringBuilder();
        for (++index; index < output.Length; index++)
        {
            char c = output[index];
            if (c == '"')
            {
                decoded = value.ToString();
                return true;
            }
            if (c < ' ') return false;
            if (c != '\\') { value.Append(c); continue; }
            if (++index >= output.Length) return false;
            switch (output[index])
            {
                case '"': value.Append('"'); break;
                case '\\': value.Append('\\'); break;
                case '/': value.Append('/'); break;
                case 'b': value.Append('\b'); break;
                case 'f': value.Append('\f'); break;
                case 'n': value.Append('\n'); break;
                case 'r': value.Append('\r'); break;
                case 't': value.Append('\t'); break;
                case 'u':
                    if (!JsonCodeUnit(output, index + 1, out int unit) ||
                        Char.IsLowSurrogate((char)unit)) return false;
                    index += 4;
                    value.Append((char)unit);
                    if (Char.IsHighSurrogate((char)unit))
                    {
                        if (index + 6 >= output.Length || output[index + 1] != '\\' ||
                            output[index + 2] != 'u' ||
                            !JsonCodeUnit(output, index + 3, out int low) ||
                            !Char.IsLowSurrogate((char)low)) return false;
                        value.Append((char)low);
                        index += 6;
                    }
                    break;
                default: return false;
            }
        }
        return false;
    }

    // Reject lossy member-name conversion before JavaScriptSerializer parses the
    // object. Stacks are bounded by the deserializer depth; array slots do not
    // share member sets. Leave other syntax and schema checks to the parser.
    static bool ValidJsonMembers(string output, int maxLength, int maxDepth, StringComparer comparer)
    {
        if (output == null || output.Length > maxLength) return false;
        try { StrictUtf8.GetByteCount(output); }
        catch (EncoderFallbackException) { return false; }
        var containers = new Stack<HashSet<string>>();
        for (int i = 0; i < output.Length; i++)
        {
            char c = output[i];
            if (c is '{' or '[')
            {
                if (containers.Count >= maxDepth) return false;
                containers.Push(c == '{' ? new HashSet<string>(comparer) : null);
            }
            else if (c is '}' or ']')
            {
                if (containers.Count == 0 || (containers.Pop() != null) != (c == '}')) return false;
            }
            else if (c == '"')
            {
                if (!JsonString(output, ref i, out string token)) return false;
                int next = i + 1;
                while (next < output.Length && output[next] is ' ' or '\t' or '\r' or '\n') next++;
                if (next < output.Length && output[next] == ':')
                {
                    if (containers.Count == 0 || containers.Peek() == null ||
                        !containers.Peek().Add(token)) return false;
                    i = next;
                }
            }
            // An unquoted member name (or single-quoted string) must not be
            // accepted merely because the Framework also accepts it.
            else if (c is ':' or '\'' or '\\') return false;
        }
        return containers.Count == 0;
    }

    static string RegisteredObjective(string tool) => tool switch
    {
        "find_empty" => "List files with zero bytes",
        "find_duplicate_content" => "Group byte-identical nonempty files",
        "find_largest" => "List every file tied for largest",
        _ => null
    };

    public static string Display(string output, string model) => Display(output, model, null);

    internal static string Display(string output, string model, Preview approved)
    {
        // Framework DTO binding is case-insensitive, unlike exact preview keys.
        // Refuse conflicting aliases before binding any receipt values.
        if (!ValidJsonMembers(output, 16384, 12, StringComparer.OrdinalIgnoreCase)) return null;
        var receipt = new JavaScriptSerializer { MaxJsonLength = 16384, RecursionLimit = 12 }.Deserialize<Receipt>(output);
        if (receipt?.schema != "reflexcore.folder.inspection.v1" || receipt.model != model ||
            receipt.status != "completed" ||
            receipt.decision_source != (approved == null ? "local_model" : "registered_phrase") ||
            receipt.verification != "pinned_inventory" ||
            String.IsNullOrWhiteSpace(receipt.objective) || receipt.objective.Length > 240 ||
            receipt.objective.Any(c => Char.IsControl(c) || Char.GetUnicodeCategory(c) == UnicodeCategory.Format) ||
            receipt.files_witnessed is < 1 or > 16 || receipt.elapsed_ms < 0 ||
            receipt.decision_count is < 1 or > 5 ||
            receipt.results == null || receipt.results.Length is < 1 or > 3) return null;
        if (approved != null && (receipt.skill != approved.skill || receipt.version != approved.version ||
            receipt.verifier != approved.verifier || receipt.objective != RegisteredObjective(approved.tool) ||
            receipt.results.Length != 1 || receipt.results[0]?.tool != approved.tool ||
            receipt.decision_count != 1 || receipt.replanned || receipt.model != null || receipt.model_requests?.Length != 0 ||
            receipt.largest_bytes.HasValue != (approved.tool == "find_largest") || receipt.largest_bytes < 0)) return null;

        var lines = new List<string>
        {
            $"Objective — {receipt.objective}",
            approved == null ? $"Skill decisions — Local model ({receipt.model})" :
                $"Registered skill · {approved.skill} v{approved.version} · No model",
            FormattableString.Invariant($"Verified against the folder inventory for {receipt.files_witnessed} files in {receipt.elapsed_ms / 1000.0:0.00} s")
        };
        if (receipt.decision_count > 1)
            lines.Add($"Model decisions — {receipt.decision_count}");
        if (receipt.replanned) lines.Add("The folder inventory changed. Reflex requested a new decision using the updated inventory.");
        if (approved == null) lines.Add("Executed skills and results");
        if (receipt.largest_bytes.HasValue) lines.Add($"Largest size · {receipt.largest_bytes.Value:N0} bytes");
        var seen = new HashSet<string>();
        foreach (var result in receipt.results)
        {
            if (result?.tool == null || !Labels.TryGetValue(result.tool, out var label) || !seen.Add(result.tool) ||
                result.groups == null || result.groups.Length > receipt.files_witnessed) return null;
            var files = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            var rendered = new List<string>();
            foreach (var group in result.groups)
            {
                if (group == null || group.Length > receipt.files_witnessed ||
                    (result.tool == "find_duplicate_content" ? group.Length < 2 : group.Length != 1)) return null;
                var names = new string[group.Length];
                for (int i = 0; i < group.Length; i++)
                {
                    names[i] = DisplayName(group[i]);
                    if (names[i] == null || !files.Add(group[i])) return null;
                }
                rendered.Add("  " + String.Join(" · ", names));
            }
            if (files.Count > receipt.files_witnessed ||
                (result.tool == "find_largest" && (files.Count == 0 ||
                    approved != null && receipt.largest_bytes == 0 && files.Count != receipt.files_witnessed))) return null;
            lines.Add(label);
            if (rendered.Count == 0) lines.Add("  None");
            else lines.AddRange(rendered);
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

