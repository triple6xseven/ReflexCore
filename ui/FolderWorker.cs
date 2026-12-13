using System;
using System.Diagnostics;
using System.IO;
using System.Text;
using System.Threading;
using System.Threading.Tasks;

namespace ReflexCore.Studio;

// The model and deterministic inspection share the same one-request worker.
// Only the model routes supply model settings. An open stdin is the ownership lease.
public static class FolderWorker
{
    static async Task<string> ReadErrors(StreamReader reader, IProgress<FolderInspectionStage> progress)
    {
        var errors = new StringBuilder();
        string line;
        while ((line = await reader.ReadLineAsync().ConfigureAwait(false)) != null)
        {
            switch (line)
            {
                case "reflexcore-inspection-progress:planning":
                    progress?.Report(FolderInspectionStage.Planning);
                    break;
                case "reflexcore-inspection-progress:verifying":
                    progress?.Report(FolderInspectionStage.Verifying);
                    break;
                case "reflexcore-inspection-progress:replanning":
                    progress?.Report(FolderInspectionStage.Replanning);
                    break;
                default:
                    if (line.Length < 4096 - errors.Length)
                        errors.AppendLine(line);
                    break;
            }
        }
        return errors.ToString();
    }

    public static string Request(string root, string command, string json, CancellationToken token,
        IProgress<FolderInspectionStage> progress, out string error)
    {
        error = null;
        if (token.IsCancellationRequested || command is not ("handoff --suggest-checklist" or
            "handoff --inspect-folder" or "handoff --preview-inspection" or "handoff --check-folder")) return null;
        var bytes = Encoding.UTF8.GetBytes(json + "\n");
        if (bytes.Length > 16384) return null;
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
        }
        try
        {
            var output = child.StandardOutput.ReadToEndAsync();
            var errors = ReadErrors(child.StandardError, progress);
            using var registration = token.Register(CloseInput);
            token.ThrowIfCancellationRequested();
            input.Write(bytes, 0, bytes.Length);
            input.Flush();
            int timeout = command switch
            {
                "handoff --preview-inspection" => 5000,
                "handoff --check-folder" => 15000,
                _ => 65000
            };
            var timer = Stopwatch.StartNew();
            while (!child.WaitForExit(100))
                if (token.IsCancellationRequested || timer.ElapsedMilliseconds >= timeout) return null;
            if (token.IsCancellationRequested || !Task.WaitAll(new Task[] { output, errors }, 1000)) return null;
            if (child.ExitCode != 0)
            {
                error = errors.Result.Trim();
                return null;
            }
            return output.Result.Length <= 16384 ? output.Result : null;
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested) { return null; }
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
