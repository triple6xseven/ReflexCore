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

    // Drain both streams even on overflow so the child can report provider
    // completion and retire normally. Never accept a partially read reply.
    static async Task<string> Drain(StreamReader reader, int limit, Func<string, bool> progress = null)
    {
        var result = new StringBuilder();
        var chunk = new char[1024];
        bool overflow = false;
        int n;
        while ((n = await reader.ReadAsync(chunk, 0, chunk.Length).ConfigureAwait(false)) != 0)
        {
            if (overflow) continue;
            if (n > limit - result.Length) { overflow = true; continue; }
            result.Append(chunk, 0, n);
            if (progress == null) continue;
            while (true)
            {
                string buffer = result.ToString();
                int end = buffer.IndexOf('\n');
                if (end < 0 || !progress(buffer.Substring(0, end).TrimEnd('\r'))) break;
                result.Remove(0, end + 1);
            }
        }
        return overflow ? null : result.ToString();
    }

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
            var output = Drain(child.StandardOutput, route == Route.Replan ? 512 * 1024 : 16384);
            var errors = Drain(child.StandardError, 4096, progress);
            // A whole scan can exceed the pipe buffer. Never block the UI's
            // cancellation callback behind a writer to an unresponsive reader.
            using var registration = route == Route.Replan ? default : token.Register(CloseInput);
            token.ThrowIfCancellationRequested();
            var timer = Stopwatch.StartNew();
            if (route == Route.Replan)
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
            if (!Task.WaitAll(new Task[] { output, errors }, 1000) || token.IsCancellationRequested) return null;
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
