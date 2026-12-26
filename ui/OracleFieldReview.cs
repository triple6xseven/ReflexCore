using ReflexCore.Vision;
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Web.Script.Serialization;

namespace ReflexCore.Studio;

// The model receives no pixels, numbers, window identity or open-ended commands.
// Only the view can relate the proposed ordinal back to a live, corroborated box.
internal sealed class OracleFieldReview
{
    internal static readonly string[] Goals = { "Time remaining", "Progress", "Available resources", "Attempts remaining" };
    static readonly string[] GoalIds = { "time", "progress", "resources", "attempts" };
    static JavaScriptSerializer Json() => new() { MaxJsonLength = 16384, RecursionLimit = 12 };

    internal sealed class Pair
    {
        internal string Text, Unit;
        internal WindowTextReader.Word Value;
        internal string Identity;
    }

    // A stable word rectangle does not establish that a competing label did
    // not appear elsewhere. Keep a presentation witness only for one review,
    // with an independent OCR floor after any unclassified visual change.
    internal sealed class PresentationGate
    {
        WindowTextReader owner;
        VisionFrameInfo evidence, displayed;
        object capture;
        long generation, newest, changedThrough;
        bool matched;

        internal void Reset()
        {
            owner = null;
            evidence = displayed = null;
            capture = null;
            generation = newest = changedThrough = 0;
            matched = false;
        }

        static bool Compatible(WindowTextReader reader, VisionFrameInfo support, VisionFrameInfo live) =>
            reader != null && support != null && live != null && reader.Evidence == support &&
            support.Capture != null && support.Capture == live.Capture &&
            support.Generation == live.Generation && support.Sequence <= live.Sequence &&
            support.Captured100ns <= live.Captured100ns &&
            support.Width == live.Width && support.Height == live.Height &&
            live.Width > 0 && live.Width <= VisionFrameInfo.MaxWidth &&
            live.Height > 0 && live.Height <= VisionFrameInfo.MaxHeight &&
            support.Stride == live.Stride && live.Stride == live.Width * 4 &&
            support.IsFresh(650) && live.IsFresh(650);

        bool Bound(WindowTextReader reader, VisionFrameInfo support, VisionFrameInfo live) =>
            Compatible(reader, support, live) && (owner == null ||
                owner == reader && capture == support.Capture && generation == support.Generation &&
                live.Sequence >= newest);

        internal bool Current(WindowTextReader reader, VisionFrameInfo support, VisionFrameInfo live) =>
            Bound(reader, support, live) && support.Sequence >= changedThrough &&
            (support == live || owner == reader && evidence == support && displayed == live && matched);

        // Borrow only the pixels already being presented. Do not retain another
        // image, perform extra capture, or extend the reader's original TTL.
        internal bool Observe(WindowTextReader reader, VisionFrameInfo support, VisionFrameInfo live, byte[] pixels)
        {
            if (!Bound(reader, support, live))
            {
                evidence = displayed = null;
                matched = false;
                return false;
            }
            if (owner == null)
            {
                owner = reader;
                capture = support.Capture;
                generation = support.Generation;
            }
            if (evidence == support && displayed == live) return Current(reader, support, live);
            newest = live.Sequence;
            evidence = support;
            displayed = live;
            matched = support == live ||
                pixels?.Length == live.Stride * live.Height &&
                reader.Unchanged(new WindowTextReader.Word { right = live.Width, bottom = live.Height }, live, pixels);
            if (!matched) changedThrough = Math.Max(changedThrough, live.Sequence);
            return Current(reader, support, live);
        }
    }

    internal static Pair[] Collect(WindowTextReader.Reading reading, IList<WindowTextReader.Word> shown)
    {
        var groups = reading?.spatial?.fields;
        if (groups == null || groups.Length == 0 || groups.Length > 6) return Array.Empty<Pair>();
        var words = reading.labels;
        var anchors = reading.spatial.anchors;
        var result = new Pair[groups.Length];
        var names = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        for (int i = 0; i < groups.Length; ++i)
        {
            var group = groups[i];
            var parts = group.words.Select(n => n - 1).ToArray();
            int value = group.value - 1;
            // Do not silently drop a changed field and renumber the list.
            if (!shown.Contains(words[value]) || parts.Any(n => !shown.Contains(words[n]))) return Array.Empty<Pair>();
            string text = string.Join(" ", parts.Select(n => words[n].text));
            string unit = UnitFor(words[value].text);
            // The local model cannot recheck the value or unit against the image.
            // Withhold the entire list instead of silently renumbering an invalid field.
            if (!ValidFieldLabel(text) || !names.Add(text) || unit == null || unit != group.unit)
                return Array.Empty<Pair>();
            result[i] = new Pair {
                Text = text, Unit = unit, Value = words[value],
                Identity = string.Join("/", parts.Concat(new[] { value }).Select(n =>
                    $"{anchors[n].first}.{anchors[n].ordinal}.{words[n].text}"))
            };
        }
        return result;
    }

    static bool ValidFieldLabel(string text)
    {
        if (string.IsNullOrEmpty(text) || text.Length > 40) return false;
        var words = text.Split(' ');
        return words.Length <= 3 && words.All(word => word.Length > 0 &&
            word.All(c => c is >= 'A' and <= 'Z' or >= 'a' and <= 'z'));
    }

    // Same grammar as the native ordinary OCR field reader, not the stricter
    // Small counters filter. A grammatical number is still not a verified value.
    static string UnitFor(string text)
    {
        if (string.IsNullOrEmpty(text)) return null;
        int first = 0, end = text.Length;
        string unit = "number";
        if (text[end - 1] == '%') { unit = "percent"; end--; }
        else if (text[0] is 'x' or 'X' or '×') { unit = "quantity"; first++; }
        if (first == end) return null;
        for (int i = first; i < end; i++)
            if (text[i] is < '0' or > '9') return null;
        return unit;
    }

    internal static string LocalModel(string root)
    {
        string path = Path.Combine(root, "data", "settings", "ollama-local.json");
        if (!File.Exists(path)) return "qwen3-vl:2b-instruct";
        if (new FileInfo(path).Length > 16384) return null;
        var settings = Json().Deserialize<Dictionary<string, object>>(File.ReadAllText(path));
        if (settings == null || !settings.TryGetValue("model", out var name) || name is not string model ||
            !Regex.IsMatch(model, @"\A[A-Za-z0-9][A-Za-z0-9_.:-]{0,63}\z") ||
            model.IndexOf("cloud", StringComparison.OrdinalIgnoreCase) >= 0) return null;
        return model;
    }

    internal readonly Pair[] Items;
    internal readonly string Model;
    internal readonly int Goal;
    readonly Guid source;
    readonly VisionFrameInfo frame;
    readonly WindowTextReader owner;
    string binding;
    internal long Submitted { get; private set; }

    internal OracleFieldReview(Guid session, WindowTextReader reader, VisionFrameInfo evidence,
        int goal, Pair[] items, string model)
    {
        source = session;
        owner = reader;
        frame = evidence;
        Goal = goal;
        Items = items;
        Model = model;
    }

    internal bool Same(Guid session, WindowTextReader reader, VisionFrameInfo live, int goal, Pair[] items) =>
        session == source && reader == owner && goal == Goal && live?.Capture == frame.Capture &&
        live != null && live.Generation == frame.Generation && live.Width == frame.Width &&
        live.Height == frame.Height && live.Sequence >= frame.Sequence &&
        Items.Select(v => (v.Identity, v.Text, v.Unit)).SequenceEqual(
            items.Select(v => (v.Identity, v.Text, v.Unit)));

    internal string Request(VisionFrameInfo current)
    {
        if (binding != null || !current.IsFresh(650)) throw new InvalidOperationException();
        Submitted = current.Sequence;
        string line = Json().Serialize(new {
            request = Guid.NewGuid().ToString("N"), source = source.ToString("N"), generation = current.Generation,
            sequence = current.Sequence, captured = current.Captured100ns, model = Model, goal = GoalIds[Goal],
            fields = Items.Select(i => new { label = i.Text, unit = i.Unit }).ToArray()
        });
        using var sha = SHA256.Create();
        binding = BitConverter.ToString(sha.ComputeHash(Encoding.UTF8.GetBytes(line))).Replace("-", "").ToLowerInvariant();
        return line;
    }

    sealed class Costs
    {
        public string generation_submission { get; set; }
        public string model_digest { get; set; }
        public bool? generation_requested { get; set; }
        public int? reported_input_tokens { get; set; }
        public int? reported_output_tokens { get; set; }
    }

    sealed class Reply
    {
        public string schema { get; set; }
        public string binding { get; set; }
        public string model { get; set; }
        public string status { get; set; }
        public int? field { get; set; }
        public long? elapsed_us { get; set; }
        public Costs provider { get; set; }
    }

    static bool CompletedChoice(Costs provider) =>
        provider.generation_requested == true && provider.generation_submission == "completion_reported" &&
        Regex.IsMatch(provider.model_digest ?? "", @"\A[0-9a-f]{64}\z") &&
        provider.reported_input_tokens is > 0 and <= 896 && provider.reported_output_tokens is > 0 and <= 32;

    internal int Read(string output, out string message)
    {
        message = "Unverified response. No field selected.";
        string expected = binding;
        binding = null;
        if (string.IsNullOrEmpty(output) || output.Length > 16384 || expected == null) return -1;
        var response = Json().Deserialize<Reply>(output);
        if (response?.schema != "reflexcore.cognitive.reviewed-fields.v1" ||
            response.binding != expected || response.model != Model || response.elapsed_us is null or < 0 ||
            response.provider is not Costs provider || (response.status == "proposed") != response.field.HasValue) return -1;
        if (response.status != "proposed")
        {
            // No match is a completed model choice too, not a transport refusal.
            if (response.status == "refused" && !CompletedChoice(provider)) return -1;
            message = response.status switch
            {
                "refused" => "The model found no clear match.",
                "memory_pressure" => "Not sent. Free more memory before asking the local model.",
                "evidence_expired" => "Reading expired before submission. Review fresh fields.",
                "model_not_local" => "Local model unavailable. Check the selected model in Models.",
                "unavailable" => "Local inference unavailable. Check Models and the local provider.",
                "settlement_unknown" => "Completion unknown. Check the provider before another request.",
                "cancelled" => "Request cancelled.",
                "budget_exhausted" or "timeout" => "Model budget reached. No field selected.",
                _ => message
            };
            return -1;
        }
        int index = response.field.Value - 1;
        if (index < 0 || index >= Items.Length || !CompletedChoice(provider)) return -1;
        message = $"{Model} chose {Items[index].Text} · {response.elapsed_us.Value / 1000000d:0.00} s\n" +
            $"{provider.reported_input_tokens} in · {provider.reported_output_tokens} out · suggestion only";
        return index;
    }
}
