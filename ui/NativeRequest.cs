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
    internal enum Route { Checklist, InspectFolder, PreviewSelection, CheckFolder, ReviewedFields, Study }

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
            Route.ReviewedFields => ("cognitive focused --reviewed-fields", 55000, true),
            _ => throw new ArgumentOutOfRangeException(nameof(route))
        };
        if (Encoding.UTF8.GetByteCount(json) + 1 > (route == Route.ReviewedFields ? 4097 : 16384)) return null;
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
            var output = Drain(child.StandardOutput, 16384);
            var errors = Drain(child.StandardError, 4096, progress);
            using var registration = token.Register(CloseInput);
            token.ThrowIfCancellationRequested();
            input.Write(bytes, 0, bytes.Length);
            input.Flush();
            var timer = Stopwatch.StartNew();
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
