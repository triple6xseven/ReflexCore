using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.IO.Pipes;
using System.Linq;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    const string BrowserSchema = "reflexcore.browser.v1";
    Action stopBrowserSummary;

    void AddBrowserSummary(StackPanel content)
    {
        var panel = new StackPanel();
        var section = new Expander { Header = "Chrome window summary", Content = panel };
        var code = new TextBox { IsReadOnly = true, Visibility = Visibility.Collapsed };
        code.SetResourceReference(StyleProperty, "LivingInput");
        AutomationProperties.SetName(code, "Browser pairing code");
        var status = Detail("");
        var result = Detail("");
        AutomationProperties.SetName(status, "Browser connection");
        AutomationProperties.SetName(result, "Browser window result");
        AutomationProperties.SetLiveSetting(result, AutomationLiveSetting.Polite);
        var buttons = new WrapPanel();
        CancellationTokenSource active = null;
        Button pair = null, refresh = null, cancel = null, forget = null;
        pair = LivingButton("Pair Chrome", async () => await Check(true));
        refresh = LivingButton("Refresh summary", async () => await Check(false));
        cancel = LivingButton("Cancel check", () => active?.Cancel());
        forget = LivingButton("Forget pairing", Forget);
        foreach (var button in new[] { pair, refresh, cancel, forget })
        {
            button.Margin = new Thickness(0, 3, 8, 3);
            buttons.Children.Add(button);
        }
        void Sync()
        {
            bool paired = File.Exists(BrowserPairingPath);
            cancel.IsEnabled = active != null;
            pair.IsEnabled = active == null && !paired;
            refresh.IsEnabled = forget.IsEnabled = active == null && paired;
        }
        void Forget()
        {
            if (active != null) return;
            result.Text = "";
            try
            {
                ReadBrowserPairing();
                File.Delete(BrowserPairingPath);
                if (File.Exists(BrowserPairingPath)) throw new IOException();
                status.Text = "Disconnected. Forget the pairing in the Chrome extension too.";
            }
            catch (Exception error) when (BrowserCheckError(error))
            {
                status.Text = "Could not verify or remove the saved pairing. Check your Windows profile.";
            }
            Sync();
        }
        async Task Check(bool first)
        {
            if (active != null) return;
            using var timeout = new CancellationTokenSource(TimeSpan.FromSeconds(60));
            active = timeout;
            Sync();
            result.Text = "";
            try
            {
                var (key, extension) = first ? (NewBrowserNonce(), "") : ReadBrowserPairing();
                using var sha = SHA256.Create();
                string channel = HexBytes(sha.ComputeHash(Encoding.UTF8.GetBytes(BrowserSchema + "|" + key))).Substring(0, 32);
                using var pipe = OpenChromePipe("ReflexCore.Chrome.Browser." + channel);
                using var close = timeout.Token.Register(() => pipe.Dispose());
                code.Text = first ? key : "";
                code.Visibility = first ? Visibility.Visible : Visibility.Collapsed;
                status.Text = first
                    ? "Pair one Chrome profile. Paste this private code in the toolbar extension and share the window summary within 60 seconds."
                    : "Waiting for permission. Share the window summary in the paired Chrome toolbar within 60 seconds.";
                var text = await ReceiveBrowserSummary(pipe, channel, key, extension, timeout.Token);
                timeout.Token.ThrowIfCancellationRequested();
                result.Text = text;
                status.Text = "Connected for this check. Refresh to see later changes.";
            }
            catch (Exception error) when (BrowserCheckError(error))
            {
                status.Text = timeout.IsCancellationRequested ? "Check cancelled or expired." :
                    "Could not confirm the browser connection. Check the installed native host and paired profile, then retry.";
                if (first && File.Exists(BrowserPairingPath))
                    status.Text += " Pairing saved locally. If Chrome did not save it, forget both sides and pair again.";
            }
            finally
            {
                active = null;
                code.Clear();
                code.Visibility = Visibility.Collapsed;
                Sync();
            }
        }
        stopBrowserSummary = () => active?.Cancel();
        section.Expanded += (_, _) =>
        {
            Sync();
            status.Text = refresh.IsEnabled ? "Paired. Refresh and approve in Chrome for a new observation."
                : "Disconnected. Load the ReflexCore Local Page extension and enable its native host first.";
        };
        section.Collapsed += (_, _) => active?.Cancel();
        section.IsVisibleChanged += (_, _) => { if (!section.IsVisible) active?.Cancel(); };
        Closed += (_, _) => active?.Cancel();
        Space(panel, Detail("Count tabs in one window. Optionally inspect media dimensions in the active tab. No titles, URLs or browsing history are sent."), 4);
        Space(panel, buttons, 4);
        Space(panel, status, 4);
        Space(panel, code, 4);
        Space(panel, result, 4);
        Space(content, section, 4);
    }

    static bool BrowserCheckError(Exception error) => error is IOException or InvalidDataException or OperationCanceledException
        or UnauthorizedAccessException or InvalidOperationException or ArgumentException or Win32Exception
        or CryptographicException or System.Security.SecurityException or NotSupportedException;

    static string BrowserPairingPath => Path.Combine(Environment.GetEnvironmentVariable("LOCALAPPDATA") ??
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "ReflexCore", "browser-window-v1.bin");

    static (string key, string extension) ReadBrowserPairing()
    {
        var file = new FileInfo(BrowserPairingPath);
        if (!file.Exists || file.Length is < 1 or > 4096 || (file.Attributes & FileAttributes.ReparsePoint) != 0)
            throw new InvalidDataException();
        using var stream = file.OpenRead();
        if (stream.Length is < 1 or > 4096) throw new InvalidDataException();
        var encrypted = new BinaryReader(stream).ReadBytes((int)stream.Length);
        var bytes = ProtectedData.Unprotect(encrypted, Encoding.UTF8.GetBytes(BrowserSchema), DataProtectionScope.CurrentUser);
        string text = Encoding.ASCII.GetString(bytes);
        if (!Regex.IsMatch(text, @"\A[0-9a-f]{32}:[a-p]{32}\z")) throw new InvalidDataException();
        return (text.Substring(0, 32), text.Substring(33));
    }

    static void SaveBrowserPairing(string key, string extension)
    {
        var encrypted = ProtectedData.Protect(Encoding.ASCII.GetBytes(key + ":" + extension),
            Encoding.UTF8.GetBytes(BrowserSchema), DataProtectionScope.CurrentUser);
        var parent = Directory.CreateDirectory(Path.GetDirectoryName(BrowserPairingPath));
        if ((parent.Attributes & FileAttributes.ReparsePoint) != 0) throw new InvalidDataException();
        var temp = BrowserPairingPath + "." + NewBrowserNonce();
        bool staged = false;
        try
        {
            using (var file = new FileStream(temp, FileMode.CreateNew, FileAccess.Write, FileShare.None))
            {
                staged = true;
                file.Write(encrypted, 0, encrypted.Length);
                file.Flush(true);
            }
            File.Move(temp, BrowserPairingPath);
            staged = false;
        }
        finally { if (staged) File.Delete(temp); }
        if (ReadBrowserPairing() != (key, extension)) throw new InvalidDataException();
    }

    static string HexBytes(byte[] data) => BitConverter.ToString(data).Replace("-", "").ToLowerInvariant();
    static string NewBrowserNonce()
    {
        using var source = RandomNumberGenerator.Create();
        var bytes = new byte[16];
        source.GetBytes(bytes);
        return HexBytes(bytes);
    }

    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool GetNamedPipeClientProcessId(Microsoft.Win32.SafeHandles.SafePipeHandle pipe, out uint pid);

    async Task<string> ReceiveBrowserSummary(NamedPipeServerStream pipe, string channel, string key,
        string expectedExtension, CancellationToken token)
    {
        await pipe.WaitForConnectionAsync(token);
        if (!GetNamedPipeClientProcessId(pipe.SafePipeHandle, out uint pid)) throw new InvalidDataException();
        using var client = Process.GetProcessById((int)pid);
        var host = Path.GetFullPath(Path.Combine(projectRoot, "target", "release", "reflexcore.exe"));
        if (!String.Equals(client.MainModule?.FileName, host, StringComparison.OrdinalIgnoreCase))
            throw new InvalidDataException();
        var json = new JavaScriptSerializer { MaxJsonLength = ChromeFrameLimit, RecursionLimit = 3 };
        var hello = await ReadChromeFrame(pipe, json, token);
        if (hello.Count != 5 || !hello.TryGetValue("schema", out var schema) || !Equals(schema, BrowserSchema) ||
            !hello.TryGetValue("operation", out var operation) || !Equals(operation, "connect") ||
            !hello.TryGetValue("channel", out var address) || !Equals(address, channel) ||
            !hello.TryGetValue("challenge", out var nonce) || nonce is not string challenge ||
            !Regex.IsMatch(challenge, @"\A[0-9a-f]{32}\z") ||
            !hello.TryGetValue("extension", out var origin) || origin is not string extension ||
            !Regex.IsMatch(extension, @"\A[a-p]{32}\z") || (expectedExtension != "" && expectedExtension != extension))
            throw new InvalidDataException();
        string request = NewBrowserNonce();
        string binding = string.Join("|", channel, challenge, extension, request);
        using var mac = new HMACSHA256(Encoding.UTF8.GetBytes(key));
        string Sign(string text) => HexBytes(mac.ComputeHash(Encoding.UTF8.GetBytes(text)));
        await WriteChromeFrame(pipe, json, new { schema = BrowserSchema, request, proof = Sign("studio|" + binding) }, token);
        var observation = await ReadChromeFrame(pipe, json, token);
        string[] fields = { "window", "tab", "total", "pinned", "audible", "discarded", "grouped", "images", "videos",
            "width", "height", "partial", "document", "sampled" };
        if (observation.Count != fields.Length + 4 || !observation.TryGetValue("schema", out schema) || !Equals(schema, BrowserSchema) ||
            !observation.TryGetValue("operation", out operation) || !Equals(operation, "observe") ||
            !observation.TryGetValue("request", out var id) || !Equals(id, request) ||
            !observation.TryGetValue("proof", out var signature) || signature is not string proof ||
            fields.Any(field => !observation.TryGetValue(field, out var value) ||
                (field == "document" ? value is not string : value is not (int or long))))
            throw new InvalidDataException();
        // The pinned Rust host enforces typed bounds. Check the exact signed values again after IPC.
        var body = string.Join("|", fields.Select(field => Convert.ToString(observation[field], CultureInfo.InvariantCulture)));
        var expected = Sign("observe|" + binding + "|" + body);
        if (proof.Length != expected.Length) throw new InvalidDataException();
        int difference = 0;
        for (int i = 0; i < proof.Length; ++i) difference |= proof[i] ^ expected[i];
        var sampled = DateTimeOffset.FromUnixTimeMilliseconds(Convert.ToInt64(observation["sampled"]));
        var age = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds() - sampled.ToUnixTimeMilliseconds();
        if (difference != 0 || age is < 0 or > 5000) throw new InvalidDataException();
        token.ThrowIfCancellationRequested();
        if (expectedExtension == "") SaveBrowserPairing(key, extension);
        await WriteChromeFrame(pipe, json, new { schema = BrowserSchema, request, accepted = true, proof = Sign("accepted|" + binding) }, token);
        var media = Equals(observation["document"], "-") ? "Media not requested" :
            $"Images: {observation["images"]} · Videos: {observation["videos"]}" +
            (Equals(observation["width"], 0) ? "" : $" · Largest image: {observation["width"]} × {observation["height"]}") +
            (Equals(observation["partial"], 1) ? " · Partial scan" : "");
        return $"Tabs: {observation["total"]} · Pinned: {observation["pinned"]} · Audible: {observation["audible"]} · " +
            $"Discarded: {observation["discarded"]} · Grouped: {observation["grouped"]}\n{media}\n" +
            $"Observed at {sampled.LocalDateTime:G} · One window, snapshot only";
    }
}
