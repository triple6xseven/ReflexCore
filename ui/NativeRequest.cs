using System;
using System.Diagnostics;
using System.IO;
using System.Text;
using System.Threading;

namespace ReflexCore.Studio;

// A single Studio request owns a child through its stdin pipe. Model clients
// withdraw on EOF, but the child can still settle an already sent generation.
internal static class NativeRequest
{
    internal enum Route { Checklist, InspectFolder, PreviewSelection, CheckFolder, ReviewedFields, Study, Replan }

    internal static string Run(string root, Route route, string json, CancellationToken token,
        Func<string, bool> progress, out string error)
    {
        error = null;
        if (token.IsCancellationRequested || string.IsNullOrEmpty(json) ||
            json.IndexOfAny(new[] { '\r', '\n' }) >= 0) return null;
        var (command, timeout, model) = route switch
        {
            Route.Checklist => ("handoff --suggest-checklist", 65000, true),
            Route.InspectFolder => ("handoff --inspect-folder", 65000, true),
            Route.PreviewSelection => ("handoff --preview-selection", 5000, false),
            Route.CheckFolder => ("handoff --check-folder", 15000, false),
            Route.Study => ("world study-routes", 5000, false),
            Route.Replan => ("world review-scan", 8000, false),
            Route.ReviewedFields => ("cognitive focused --reviewed-fields", 55000, true),
            _ => throw new ArgumentOutOfRangeException(nameof(route))
        };
        int limit = route switch { Route.ReviewedFields => 4097, Route.Replan => 192 * 1024, _ => 16384 };
        if (Encoding.UTF8.GetByteCount(json) + 1 > limit) return null;
        var bytes = Encoding.UTF8.GetBytes(json + "\n");
        var start = new ProcessStartInfo(Path.Combine(root, "target", "release", "reflexcore.exe"), command)
        {
            WorkingDirectory = root, UseShellExecute = false, CreateNoWindow = true,
            RedirectStandardInput = true, RedirectStandardOutput = true, RedirectStandardError = true,
            StandardOutputEncoding = Encoding.UTF8, StandardErrorEncoding = Encoding.UTF8
        };
        try
        {
            var result = OwnedRequestPipe.Exchange(start, bytes, route == Route.Replan ? 512 * 1024 : 16384,
                4096, timeout, token, closeAfterSend: false, settleOnCancel: model, cleanupGrace: 3000,
                killWait: 1000, progress: progress);
            if (token.IsCancellationRequested) return null;
            if (result.Code == 0 && result.Error != null) return result.Output;
            error = result.Error?.Trim();
            return null;
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested) { return null; }
        catch (TimeoutException) { return null; }
        catch (IOException e) when (e is not OwnedRequestPipe.ExitUnconfirmed &&
            (token.IsCancellationRequested || route == Route.Replan)) { return null; }
    }
}
