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

    internal static async Task ConfirmMediaExit(Process worker, bool blockedWrite = false)
    {
        if (!worker.HasExited && (blockedWrite || !await Task.Run(() => worker.WaitForExit(2500))))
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
        var clock = Stopwatch.StartNew();
        // A full anonymous pipe can block a write on .NET Framework even
        // after its token fires. Charge feed, exit and both drains together.
        async Task WithinBudget(Task work, CancellationToken stop)
        {
            if (!work.IsCompleted)
            {
                using var lifetime = CancellationTokenSource.CreateLinkedTokenSource(stop);
                var expiry = Task.Delay((int)Math.Max(0, timeout - clock.ElapsedMilliseconds), lifetime.Token);
                if (await Task.WhenAny(work, expiry).ConfigureAwait(false) != work && !work.IsCompleted)
                {
                    _ = work.ContinueWith(t => { _ = t.Exception; }, TaskContinuationOptions.OnlyOnFaulted);
                    stop.ThrowIfCancellationRequested();
                    throw new IOException();
                }
                lifetime.Cancel();
            }
            await work.ConfigureAwait(false);
            if (clock.ElapsedMilliseconds >= timeout) throw new IOException();
        }

        using var worker = Process.Start(start) ?? throw new IOException();
        var input = worker.StandardInput.BaseStream;
        Task feed = Task.CompletedTask;
        bool publishing = operation is "save-png" or "webp-png";
        try
        {
            var exit = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);
            worker.Exited += (_, _) => exit.TrySetResult(true);
            worker.EnableRaisingEvents = true;
            if (worker.HasExited) exit.TrySetResult(true);
            var response = WorkerReplyText.Drain(worker.StandardOutput, limit);
            // Windows ML can write native CPU topology diagnostics. Drain
            // them privately. Rank still requires a successful exit and a
            // complete, identity-checked response on the typed channel.
            bool matching = operation == "media-rank";
            var errors = matching ? null : WorkerReplyText.Drain(worker.StandardError, 4096);
            Task stderr = matching ? worker.StandardError.BaseStream.CopyToAsync(Stream.Null) : errors;
            if (request != null)
            {
                feed = Task.Run(() =>
                {
                    if (clock.ElapsedMilliseconds >= timeout) throw new IOException();
                    input.Write(request, 0, request.Length);
                    input.Flush();
                }, token);
                await WithinBudget(feed, token).ConfigureAwait(false);
            }
            // Withdraw a publication lease on cancellation, but still read
            // the receipt if the worker has already committed the file.
            if (!publishing && !matching) input.Dispose();
            using var registration = publishing || matching ? token.Register(input.Dispose) : default;
            await WithinBudget(Task.WhenAll(exit.Task, response, stderr),
                publishing ? CancellationToken.None : token).ConfigureAwait(false);
            if (!publishing) token.ThrowIfCancellationRequested();
            if (worker.ExitCode != 0 || (errors != null && await errors != String.Empty))
                throw new IOException();
            return await response ?? throw new InvalidDataException();
        }
        finally
        {
            // Closing a pipe while the writer owns it can block the caller.
            // Only interrupt our own stuck reader. Keep publication grace.
            bool blocked = !feed.IsCompleted;
            if (!blocked) input.Dispose();
            try { await ConfirmMediaExit(worker, blocked && !publishing).ConfigureAwait(false); }
            finally { if (blocked) input.Dispose(); }
        }
    }
}
