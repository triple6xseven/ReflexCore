using System;
using System.Diagnostics;
using System.IO;
using System.Text;
using System.Threading;
using System.Threading.Tasks;

namespace ReflexCore.Studio;

// Shared by the foreground save, Shelf, Batch and image matching views.
internal static class MediaWorkerTransport
{
    internal static ProcessStartInfo MediaStart(string root, string operation) => new()
    {
        FileName = Path.Combine(root, "target", "release", "reflexcore.exe"),
        Arguments = operation switch
        {
            "webp-png" => "batch webp-png",
            "shelf-inspect" => "shelf inspect",
            "shelf-inventory" => "shelf inventory",
            _ => "browser " + operation
        },
        WorkingDirectory = root,
        CreateNoWindow = true,
        UseShellExecute = false
    };

    internal sealed class MediaExitUnconfirmed : IOException
    {
        internal MediaExitUnconfirmed(Exception cause = null) : base("Could not confirm media worker exit.", cause) { }
    }

    internal static async Task ConfirmMediaExit(Process worker)
    {
        try { await Task.Run(() => OwnedRequestPipe.Retire(worker, 2500, 2000)).ConfigureAwait(false); }
        catch (OwnedRequestPipe.ExitUnconfirmed e) { throw new MediaExitUnconfirmed(e); }
    }

    internal static async Task<string> MediaReply(string root, string operation, byte[] request,
        int limit, int timeout, CancellationToken token)
    {
        token.ThrowIfCancellationRequested();
        var start = MediaStart(root, operation);
        start.RedirectStandardInput = start.RedirectStandardOutput = start.RedirectStandardError = true;
        start.StandardOutputEncoding = start.StandardErrorEncoding = Encoding.UTF8;
        bool rank = operation == "media-rank";
        bool foregroundSave = operation is "save-png" or "webp-png";
        try
        {
            // A foreground write keeps stdin open until cancellation. Its
            // terminal receipt (including publication) remains authoritative.
            var result = await Task.Run(() => OwnedRequestPipe.Exchange(start, request, limit,
                rank ? -1 : 4096, timeout, token, closeAfterSend: !(rank || foregroundSave),
                settleOnCancel: foregroundSave, cleanupGrace: 2500, killWait: 2000)).ConfigureAwait(false);
            if (!foregroundSave) token.ThrowIfCancellationRequested();
            if (result.Code != 0 || result.Output == null || result.Error != "") throw new IOException();
            return result.Output;
        }
        catch (OwnedRequestPipe.ExitUnconfirmed e) { throw new MediaExitUnconfirmed(e); }
        catch (TimeoutException e) { throw new IOException("Media worker timed out.", e); }
    }
}
