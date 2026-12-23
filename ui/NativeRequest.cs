using System;
using System.Diagnostics;
using System.IO;
using System.Text;
using System.Threading;
using System.Threading.Tasks;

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
        using var child = Process.Start(start);
        if (child == null) return null;
        var input = child.StandardInput.BaseStream;
        void CloseInput()
        {
            try { input.Close(); }
            catch (IOException) { }
            catch (ObjectDisposedException) { }
        }
        try
        {
            var output = WorkerReplyText.Drain(child.StandardOutput, route == Route.Replan ? 512 * 1024 : 16384);
            var errors = WorkerReplyText.Drain(child.StandardError, 4096, progress);
            // Non-model routes, including 16 KiB folder previews, can fill a
            // pipe before the worker reads. One deadline covers feed and reply;
            // the UI cancellation callback must not wait behind a stalled write.
            // Model routes retain their EOF lease and settlement grace.
            using var registration = model ? token.Register(CloseInput) : default;
            token.ThrowIfCancellationRequested();
            var timer = Stopwatch.StartNew();
            if (!model)
            {
                var feed = Task.Run(() =>
                {
                    try { input.Write(bytes, 0, bytes.Length); input.Flush(); return true; }
                    catch (Exception ex) when (ex is IOException or ObjectDisposedException) { return false; }
                });
                while (!feed.Wait(50))
                    if (token.IsCancellationRequested || timer.ElapsedMilliseconds >= timeout)
                    {
                        if (!child.HasExited) { try { child.Kill(); } catch (InvalidOperationException) when (child.HasExited) { } }
                        return null;
                    }
                if (!feed.Result) return null;
            }
            else
            {
                input.Write(bytes, 0, bytes.Length);
                input.Flush();
                timer.Restart();
            }
            while (!child.WaitForExit(100))
                if ((!model && token.IsCancellationRequested) || timer.ElapsedMilliseconds >= timeout) return null;
            int drainMs = model ? 1000 : (int)Math.Max(0, Math.Min(1000L, timeout - timer.ElapsedMilliseconds));
            if (!Task.WaitAll(new Task[] { output, errors }, drainMs) || token.IsCancellationRequested ||
                (!model && timer.ElapsedMilliseconds >= timeout)) return null;
            if (child.ExitCode != 0 || errors.Result == null)
            {
                error = errors.Result?.Trim();
                return null;
            }
            return output.Result;
        }
        catch (Exception ex) when (token.IsCancellationRequested &&
            ex is OperationCanceledException or IOException or ObjectDisposedException) { return null; }
        catch (AggregateException) { return null; }
        finally
        {
            CloseInput();
            if (!child.HasExited && !child.WaitForExit(3000))
            {
                try { child.Kill(); }
                catch (InvalidOperationException) when (child.HasExited) { }
                child.WaitForExit(1000);
            }
        }
    }
}
