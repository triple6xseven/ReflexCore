using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using Json = System.Collections.Generic.Dictionary<string, object>;

namespace ReflexCore.Studio;

// Manual one-shot read. No profile request, auth files, token handling, thread,
// model invocation, usage history or managed-task tracking. Only the Codex bucket
// can create note rows. A local tag distinguishes accounts with identical names.
internal static class CodexResetReader
{
    const int MaxLine = 65536;
    const string Family = "OpenAI.Codex_2p2nqsd0c76g0";
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
    static extern int GetPackageFamilyName(IntPtr process, ref uint length, StringBuilder value);

    internal sealed class Unavailable : Exception
    {
        internal Unavailable(string reason) : base(reason) { }
    }

    // Only the CLI distributed beside the selected, packaged desktop client.
    // Never use a workspace executable, PATH lookup, script or shell.
    static string ClientPath(Process client)
    {
        var family = new StringBuilder(160);
        uint length = (uint)family.Capacity;
        if (GetPackageFamilyName(client.Handle, ref length, family) != 0 || family.ToString() != Family) return null;
        string image = client.MainModule?.FileName;
        if (image == null || !Regex.IsMatch(Path.GetFileName(image), @"\A(?:ChatGPT|Codex)\.exe\z",
            RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)) return null;
        var app = Directory.GetParent(image);
        if (app == null || !app.Name.Equals("app", StringComparison.OrdinalIgnoreCase) ||
            app.Parent == null || !app.Parent.Name.StartsWith("OpenAI.Codex_", StringComparison.OrdinalIgnoreCase) ||
            !app.Parent.Name.EndsWith("__2p2nqsd0c76g0", StringComparison.OrdinalIgnoreCase)) return null;
        string path = Path.Combine(app.FullName, "resources", "codex.exe");
        return File.Exists(path) ? path : null;
    }

    static object Field(Json obj, string name) =>
        obj != null && obj.TryGetValue(name, out var value) ? value : null;

    static long Integer(object value)
    {
        if (value is int small) return small;
        if (value is long large) return large;
        throw Missing();
    }

    static Unavailable Missing() => new("Codex did not return a usable reset. Try again or switch to the visible menu.");

    internal static CodexLimit[] Decode(Json result, string name, DateTimeOffset seen)
    {
        if (Field(result, "accountId") is not string id ||
            !Regex.IsMatch(id, @"\A[A-Za-z0-9_-]{8,160}\z", RegexOptions.CultureInvariant)) throw Missing();
        var buckets = Field(result, "rateLimitsByLimitId");
        var bucket = (buckets == null ? Field(result, "rateLimits") : Field(buckets as Json, "codex")) as Json;
        if (bucket == null || (Field(bucket, "limitId") is object label ? !Equals(label, "codex") : buckets == null))
            throw Missing();
        using var sha = SHA256.Create();
        byte[] key = sha.ComputeHash(Encoding.UTF8.GetBytes("ReflexCore Codex note v1\n" + id));
        string tag = "Codex #" + BitConverter.ToString(key, 0, 6).Replace("-", "");
        string profile = CodexLimit.ValidName(name) && name.Length <= 38 ? name + " - " + tag : tag;
        var rows = new List<CodexLimit>(2);
        foreach (string field in new[] { "primary", "secondary" })
        {
            var raw = Field(bucket, field);
            if (raw == null) continue;
            if (raw is not Json window) throw Missing();
            long duration = Integer(Field(window, "windowDurationMins"));
            if (duration != 300 && duration != 10080) continue;
            bool weekly = duration == 10080;
            if (rows.Any(r => r.Weekly == weekly)) throw Missing();
            long seconds = Integer(Field(window, "resetsAt"));
            long left = seconds - seen.ToUnixTimeSeconds();
            if (left <= 0 || left > duration * 60) throw Missing();
            var reset = DateTimeOffset.FromUnixTimeSeconds(seconds).ToLocalTime();
            if (CodexLimit.Minute(reset) <= CodexLimit.Minute(seen)) throw Missing();
            int? remaining = null;
            if (Field(window, "usedPercent") is object usage)
            {
                long used = Integer(usage);
                if (used < 0 || used > 100) throw Missing();
                remaining = 100 - (int)used;
            }
            rows.Add(new CodexLimit(profile, weekly, remaining, seen, reset));
        }
        if (rows.Count == 0) throw Missing();
        return rows.OrderBy(r => r.Weekly).ToArray();
    }

    sealed class Replies
    {
        readonly TextReader reader;
        readonly char[] buffer = new char[2048];
        readonly JavaScriptSerializer json = new() { MaxJsonLength = MaxLine, RecursionLimit = 16 };
        int offset, length, messages;
        internal Replies(TextReader reader) => this.reader = reader;

        internal async Task<Json> Receive(int id, CancellationToken token)
        {
            var line = new StringBuilder();
            while (++messages <= 32)
            {
                line.Clear();
                while (true)
                {
                    token.ThrowIfCancellationRequested();
                    if (offset >= length)
                    {
                        length = await reader.ReadAsync(buffer, 0, buffer.Length).ConfigureAwait(false);
                        offset = 0;
                        if (length == 0) throw Missing();
                    }
                    char c = buffer[offset++];
                    if (c == '\n') break;
                    if (line.Length >= MaxLine) throw Missing();
                    line.Append(c);
                }
                var item = json.DeserializeObject(line.ToString()) as Json;
                if (item == null) throw Missing();
                if (Field(item, "method") is string method)
                {
                    if (item.ContainsKey("id") || method == "account/updated") throw Missing();
                    continue;
                }
                if (Integer(Field(item, "id")) != id || Field(item, "error") != null ||
                    Field(item, "result") is not Json result) throw Missing();
                return result;
            }
            throw Missing();
        }
    }

    internal static async Task<Json> ExchangeAsync(TextReader output, TextWriter input, CancellationToken token)
    {
        var replies = new Replies(output);
        token.ThrowIfCancellationRequested();
        input.WriteLine("{\"id\":1,\"method\":\"initialize\",\"params\":{\"clientInfo\":{\"name\":\"reflexcore\",\"version\":\"0.7.1\"}}}");
        input.Flush();
        await replies.Receive(1, token).ConfigureAwait(false);
        token.ThrowIfCancellationRequested();
        input.WriteLine("{\"method\":\"initialized\"}");
        input.WriteLine("{\"id\":2,\"method\":\"account/rateLimits/read\",\"params\":{}}");
        input.Flush();
        return await replies.Receive(2, token).ConfigureAwait(false);
    }

    static int DesktopClient()
    {
        int selected = 0;
        foreach (var process in Process.GetProcessesByName("ChatGPT").Concat(Process.GetProcessesByName("Codex")))
        {
            using (process)
            {
                try
                {
                    if (process.MainWindowHandle == IntPtr.Zero || ClientPath(process) == null) continue;
                    selected = selected == 0 ? process.Id : -1;
                }
                catch (Exception ex) when (ex is InvalidOperationException or System.ComponentModel.Win32Exception) { }
            }
        }
        if (selected <= 0) throw new Unavailable("Open one Codex desktop window and try again.");
        return selected;
    }

    internal static async Task<CodexLimit[]> ReadAsync(IntPtr window, string name, CancellationToken token)
    {
        token.ThrowIfCancellationRequested();
        int pid = window == IntPtr.Zero ? DesktopClient() : CodexScreen.SelectedOwner(window);
        using var client = Process.GetProcessById(pid);
        bool Current() => !client.HasExited && (window == IntPtr.Zero ? client.MainWindowHandle != IntPtr.Zero : CodexScreen.StillSelected(window, pid));
        string cli = ClientPath(client);
        if (cli == null) throw new Unavailable("Open the installed Codex desktop app or switch to the visible menu.");
        var start = new ProcessStartInfo(cli, "app-server --listen stdio://")
        {
            UseShellExecute = false, CreateNoWindow = true, WorkingDirectory = Path.GetDirectoryName(cli),
            RedirectStandardInput = true, RedirectStandardOutput = true, RedirectStandardError = true,
            StandardOutputEncoding = new UTF8Encoding(false, true)
        };
        if (!Current()) throw new OperationCanceledException();
        token.ThrowIfCancellationRequested();
        using var child = Process.Start(start) ?? throw Missing();
        void Stop()
        {
            try { if (!child.HasExited) child.Kill(); }
            catch (InvalidOperationException) { }
            catch (System.ComponentModel.Win32Exception) { }
        }
        using var registration = token.Register(Stop);
        try
        {
            _ = child.StandardError.BaseStream.CopyToAsync(Stream.Null);
            var result = await ExchangeAsync(child.StandardOutput, child.StandardInput, token).ConfigureAwait(false);
            token.ThrowIfCancellationRequested();
            if (!Current()) throw new OperationCanceledException();
            return Decode(result, name, DateTimeOffset.Now);
        }
        finally
        {
            try { child.StandardInput.Close(); } catch (IOException) { }
            if (!child.WaitForExit(600)) { Stop(); child.WaitForExit(400); }
        }
    }
}
