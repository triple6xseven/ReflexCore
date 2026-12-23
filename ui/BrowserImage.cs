using System;
using System.Collections.Generic;
using System.IO;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using static ReflexCore.Studio.MediaWorkerTransport;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    const int MediaPixelLimit = 3840 * 2160;
    const int LegacyMediaPixels = 8_000_000;
    const int BatchOutputBudget = 2 * MediaPixelLimit * 4 + 256 * 1024;
    static bool MediaDimensions(long width, long height, bool uhd = true) =>
        width is >= 1 and <= 8192 && height is >= 1 and <= 8192 &&
        width * height <= (uhd ? MediaPixelLimit : LegacyMediaPixels);

    sealed class BrowserImage
    {
        public readonly string Url;
        public readonly int Width, Height;
        readonly DateTimeOffset sampled;
        public BrowserImage(string url, int width, int height, DateTimeOffset sampled)
        {
            if (!MediaDimensions(width, height)) throw new InvalidDataException();
            Url = url;
            Width = width;
            Height = height;
            this.sampled = sampled;
        }
        public bool Fresh => (BrowserUtcNow() - sampled).TotalSeconds is >= 0 and <= 60;
    }

    // The suffix describes the expected format. Rust checks the response and
    // decodes the original bytes before publication. No conversion is offered.
    static (string name, string suffix) MediaFormat(string path) => Path.GetExtension(path).ToLowerInvariant() switch
    {
        ".png" => ("PNG", ".png"),
        ".jpg" or ".jpeg" => ("JPEG", ".jpg"),
        ".webp" => ("WebP", ".webp"),
        _ => throw new MediaCommandException("Keep the original image format. Use PNG, JPEG or WebP.")
    };

    static Microsoft.Win32.SaveFileDialog ImageDialog(string url, bool background)
    {
        var (format, suffix) = MediaFormat(url);
        string pattern = suffix == ".jpg" ? "*.jpg;*.jpeg" : "*" + suffix;
        return new Microsoft.Win32.SaveFileDialog
        {
            Title = background ? "Queue a background download without replacing existing files"
                : $"Save a new {format} without replacing existing files",
            Filter = $"{format} image ({pattern})|{pattern}", FileName = "Chrome image" + suffix, DefaultExt = suffix,
            AddExtension = true, OverwritePrompt = false, CheckPathExists = true
        };
    }

    // Only the operator's reviewed image and chosen output travel over stdin.
    static byte[] ImageRequest(string url, string output, int width, int height)
    {
        if (!MediaDimensions(width, height))
            throw new MediaCommandException("Choose an image up to 4K UHD (8,294,400 pixels), with up to 8,192 per side.");
        var json = new JavaScriptSerializer { MaxJsonLength = 32768, RecursionLimit = 3 };
        byte[] line = Encoding.UTF8.GetBytes(json.Serialize(new { url, output, width, height }) + "\n");
        if (line.Length > 8192) throw new MediaCommandException("Choose a shorter file path.");
        return line;
    }

    static Task<string> SaveBrowserImage(string root, string url, string output, int width,
        int height, CancellationToken token) => SaveReviewedImage(root, url, output, width, height, token, null);

    static async Task<string> SaveReviewedImage(string root, string url, string output, int width,
        int height, CancellationToken token, Action<OperationalEvent> record)
    {
        const string uncertain = "Save unconfirmed. Use Check interrupted in Media Hunter queue before retrying.";
        string format = MediaFormat(url).name;
        var request = ImageRequest(url, output, width, height);
        string receipt = await MediaReply(root, "save-png", request, 1024, 45000, token);
        var json = new JavaScriptSerializer { MaxJsonLength = 1024, RecursionLimit = 3 };
        var result = json.Deserialize<Dictionary<string, object>>(receipt);
        string Failed(string detail) { record?.Invoke(OperationalEvent.MediaFailed); return detail; }
        if (result == null || result.Count != 4 ||
            !result.TryGetValue("status", out var state) || state is not string status ||
            !result.TryGetValue("reason", out var detail) || detail is not string reason ||
            !result.TryGetValue("bytes", out var length) || length is not int bytes ||
            !result.TryGetValue("sha256", out var digest) || digest is not string hash)
            return Failed(uncertain);
        if (status == "cancelled") return Failed("Save cancelled before publication.");
        if (status == "failed") return Failed("Save failed. " + reason);
        if (bytes is < 1 or > 8388608 || !Regex.IsMatch(hash, @"\A[a-f0-9]{64}\z")) return Failed(uncertain);
        string label = status switch { "verified" => $"Verified {format}", "duplicate" => $"Matching {format} already exists", _ => "" };
        if (label == "") return Failed(uncertain);
        record?.Invoke(status == "verified" ? OperationalEvent.MediaSaved : OperationalEvent.MediaDuplicate);
        return $"{label} · {bytes:N0} bytes · SHA-256 {hash}\n{output}";
    }
}
