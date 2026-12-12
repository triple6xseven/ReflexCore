using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed class BrowserImage
    {
        public readonly string Url;
        public readonly int Width, Height;
        readonly DateTimeOffset sampled;
        public BrowserImage(string url, int width, int height, DateTimeOffset sampled)
        {
            Url = url;
            Width = width;
            Height = height;
            this.sampled = sampled;
        }
        public bool Fresh => (BrowserUtcNow() - sampled).TotalSeconds is >= 0 and <= 60;
    }

    // The operator has seen the address and selected an output. Browser data
    // stays off the command line. The native worker owns all file operations.
    static async Task<string> SaveBrowserPng(string root, string url, string output, int width,
        int height, CancellationToken token)
    {
        const string uncertain = "Save unconfirmed. Check the destination before trying again.";
        var json = new JavaScriptSerializer { MaxJsonLength = 8192, RecursionLimit = 3 };
        byte[] line = Encoding.UTF8.GetBytes(json.Serialize(new { url, output, width, height }) + "\n");
        if (line.Length > 8192) return "Choose a shorter file path.";
        var start = new ProcessStartInfo
        {
            FileName = Path.Combine(root, "target", "release", "reflexcore.exe"),
            Arguments = "browser save-png",
            WorkingDirectory = root,
            CreateNoWindow = true,
            UseShellExecute = false,
            RedirectStandardInput = true,
            RedirectStandardOutput = true,
            RedirectStandardError = true,
            StandardOutputEncoding = Encoding.UTF8,
            StandardErrorEncoding = Encoding.UTF8
        };
        token.ThrowIfCancellationRequested();
        using var worker = Process.Start(start);
        var input = worker.StandardInput.BaseStream;
        try
        {
            var response = worker.StandardOutput.ReadLineAsync();
            var errors = worker.StandardError.ReadToEndAsync();
            await input.WriteAsync(line, 0, line.Length, token);
            await input.FlushAsync(token);
            // EOF requests cooperative cancellation. A completed publication can still win the race.
            using var registration = token.Register(() => input.Dispose());
            bool exited = await Task.Run(() => worker.WaitForExit(45000));
            if (!exited || worker.ExitCode != 0 || !String.IsNullOrEmpty(await errors))
                return uncertain;
            string receipt = await response;
            if (String.IsNullOrEmpty(receipt) || receipt.Length > 1024) return uncertain;
            var result = json.Deserialize<Dictionary<string, object>>(receipt);
            if (result == null || result.Count != 4 ||
                !result.TryGetValue("status", out var state) || state is not string status ||
                !result.TryGetValue("reason", out var detail) || detail is not string reason ||
                !result.TryGetValue("bytes", out var length) || length is not int bytes ||
                !result.TryGetValue("sha256", out var digest) || digest is not string hash)
                return uncertain;
            if (status == "cancelled") return "Save cancelled before publication.";
            if (status == "failed") return "Save failed. " + reason;
            if (bytes is < 1 or > 8388608 || !Regex.IsMatch(hash, @"\A[a-f0-9]{64}\z")) return uncertain;
            string label = status switch { "verified" => "Verified PNG", "duplicate" => "Matching PNG already exists", _ => "" };
            return label == "" ? uncertain : $"{label} · {bytes:N0} bytes · SHA-256 {hash}\n{output}";
        }
        finally
        {
            input.Dispose();
            if (!worker.HasExited && !await Task.Run(() => worker.WaitForExit(2500)))
            {
                try { worker.Kill(); }
                catch (InvalidOperationException) when (worker.HasExited) { }
                await Task.Run(() => worker.WaitForExit(2000));
            }
        }
    }
}
