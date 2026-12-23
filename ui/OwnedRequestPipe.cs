using System;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Text;
using System.Threading;
using System.Threading.Tasks;

namespace ReflexCore.Studio;

// A single fixed-route child; this class does not choose a program, grant
// authority, retry a request, or accept a receipt on behalf of its caller.
internal static class OwnedRequestPipe
{
    internal sealed class ExitUnconfirmed : IOException
    {
        internal ExitUnconfirmed(Exception cause = null) : base("Could not confirm request worker exit.", cause) { }
    }

    // Negative limit: privately drain diagnostics, never retain them. Overflow:
    // keep the pipe moving, but reject the entire reply. A worker writing its
    // last buffer must not deadlock behind the very guard that rejected it.
    static async Task<string> Drain(StreamReader reader, int limit, Func<string, bool> progress)
    {
        var buffer = new char[4096];
        var text = new StringBuilder();
        bool overflow = false;
        int n;
        while ((n = await reader.ReadAsync(buffer, 0, buffer.Length).ConfigureAwait(false)) != 0)
        {
            if (limit < 0 || overflow) continue;
            if (progress == null)
            {
                if (n > limit - text.Length) { overflow = true; continue; }
                text.Append(buffer, 0, n);
                continue;
            }
            // Account for complete progress lines before charging the terminal
            // diagnostic. Framing must not depend on host pipe chunk sizes.
            for (int i = 0; i < n; ++i)
            {
                if (text.Length == limit) { overflow = true; break; }
                char c = buffer[i];
                text.Append(c);
                if (c != '\n') continue;
                if (progress(text.ToString(0, text.Length - 1).TrimEnd('\r'))) text.Clear();
                else progress = null; // Unrecognised stderr is diagnostic text.
            }
        }
        return overflow ? null : text.ToString();
    }

    internal static void Retire(Process child, int graceMs, int killWaitMs)
    {
        if (child.HasExited || (graceMs > 0 && child.WaitForExit(graceMs))) return;
        try { child.Kill(); } // Only the child this invocation started.
        catch (Exception ex) when (ex is InvalidOperationException or Win32Exception)
        {
            if (!child.HasExited) throw new ExitUnconfirmed(ex);
        }
        if (!child.WaitForExit(killWaitMs)) throw new ExitUnconfirmed();
    }

    static Task<T> Observe<T>(Task<T> task)
    {
        _ = task.ContinueWith(t => { _ = t.Exception; }, CancellationToken.None,
            TaskContinuationOptions.OnlyOnFaulted | TaskContinuationOptions.ExecuteSynchronously, TaskScheduler.Default);
        return task;
    }

    internal static (int Code, string Output, string Error) Exchange(ProcessStartInfo start,
        byte[] request, int outputLimit, int errorLimit, int timeout, CancellationToken token,
        bool closeAfterSend, bool settleOnCancel, int cleanupGrace, int killWait,
        Func<string, bool> progress = null)
    {
        token.ThrowIfCancellationRequested();
        using var child = Process.Start(start) ?? throw new IOException("Request worker did not start.");
        var clock = Stopwatch.StartNew();
        var input = child.StandardInput.BaseStream;
        using var stdout = child.StandardOutput;
        using var stderr = child.StandardError;
        bool closed = false;
        void CloseInput()
        {
            if (closed) return;
            closed = true;
            try { input.Dispose(); } catch (IOException) { }
        }
        Task<bool> sent = null;
        try
        {
            var output = Observe(Drain(stdout, outputLimit, null));
            var errors = Observe(Drain(stderr, errorLimit, progress));
            sent = request == null ? Task.FromResult(true) : Observe(Task.Run(() =>
            {
                token.ThrowIfCancellationRequested();
                input.Write(request, 0, request.Length);
                input.Flush();
                return true;
            }));
            while (true)
            {
                bool cancelled = token.IsCancellationRequested;
                if (cancelled && (!sent.IsCompleted || !settleOnCancel))
                    throw new OperationCanceledException(token);
                if (clock.ElapsedMilliseconds >= timeout) throw new TimeoutException();
                if (sent.IsCompleted)
                {
                    sent.GetAwaiter().GetResult();
                    if (cancelled || closeAfterSend) CloseInput();
                    if (child.HasExited && output.IsCompleted && errors.IsCompleted)
                        return (child.ExitCode, output.GetAwaiter().GetResult(), errors.GetAwaiter().GetResult());
                }
                // Yield CPU while pipe tasks finish. After exit, a pipe can
                // still be open. It shares the same deadline, not a new wait.
                if (child.HasExited) Thread.Sleep(20);
                else child.WaitForExit(20);
            }
        }
        finally
        {
            // Do not race Dispose against a synchronous write to a full pipe.
            // Retiring the owned reader first releases the pending write.
            if (sent != null && !sent.IsCompleted) Retire(child, 0, killWait);
            CloseInput();
            Retire(child, cleanupGrace, killWait);
        }
    }
}
