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
        if (!worker.HasExited && !await Task.Run(() => worker.WaitForExit(2500)))
        {
            try { worker.Kill(); }
            catch (Exception error) when (error is InvalidOperationException or System.ComponentModel.Win32Exception)
            {
                if (!worker.HasExited) throw new MediaExitUnconfirmed(error);
            }
            if (!await Task.Run(() => worker.WaitForExit(2000))) throw new MediaExitUnconfirmed();
        }
    }

    internal static async Task<string> MediaReply(string root, string operation, byte[] request,
        int limit, int timeout, CancellationToken token)
    {
        var start = MediaStart(root, operation);
        start.RedirectStandardInput = start.RedirectStandardOutput = start.RedirectStandardError = true;
        start.StandardOutputEncoding = start.StandardErrorEncoding = Encoding.UTF8;
        token.ThrowIfCancellationRequested();
        using var worker = Process.Start(start) ?? throw new IOException();
        var input = worker.StandardInput.BaseStream;
        try
        {
            var response = WorkerReplyText.Drain(worker.StandardOutput, limit);
            // Windows ML can write native CPU topology diagnostics. Drain
            // them privately. Rank still requires a successful exit and a
            // complete, identity-checked response on the typed channel.
            bool matching = operation == "media-rank";
            var errors = matching ? null : WorkerReplyText.Drain(worker.StandardError, 4096);
            var diagnostics = matching ? worker.StandardError.BaseStream.CopyToAsync(Stream.Null) : Task.CompletedTask;
            if (request != null)
            {
                await input.WriteAsync(request, 0, request.Length, token);
                await input.FlushAsync(token);
            }
            // Foreground saves and conversions keep stdin open as the
            // cancellation lease. Queue control requests close it immediately.
            if (operation is not ("save-png" or "webp-png" or "media-rank")) input.Dispose();
            using var registration = token.Register(() => input.Dispose());
            bool exited = await Task.Run(() =>
            {
                if (operation is not ("shelf-inventory" or "media-thumbnail" or "media-rank")) return worker.WaitForExit(timeout);
                // Poll the owned process while a lookup is cancellable.
                // Matching also keeps its owner pipe open until completion.
                var elapsed = Stopwatch.StartNew();
                while (!worker.WaitForExit(100))
                {
                    token.ThrowIfCancellationRequested();
                    if (elapsed.ElapsedMilliseconds >= timeout) return false;
                }
                return true;
            });
            if (!exited || worker.ExitCode != 0 || (errors != null && await errors != String.Empty))
                throw new IOException();
            await diagnostics;
            return await response ?? throw new InvalidDataException();
        }
        finally
        {
            input.Dispose();
            await ConfirmMediaExit(worker);
        }
    }
}
