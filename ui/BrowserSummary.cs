using System;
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
        var mediaQueue = CreateMediaQueue();
        var code = new TextBox { IsReadOnly = true, Visibility = Visibility.Collapsed };
        code.SetResourceReference(StyleProperty, "LivingInput");
        AutomationProperties.SetName(code, "Browser pairing code");
        var status = Detail("");
        var result = Detail("");
        var preview = Detail("");
        AutomationProperties.SetName(preview, "Chrome image selection");
        BrowserImage selection = null;
        var expiry = new System.Windows.Threading.DispatcherTimer { Interval = TimeSpan.FromSeconds(60) };
        AutomationProperties.SetName(status, "Browser connection");
        AutomationProperties.SetName(result, "Browser window result");
        AutomationProperties.SetLiveSetting(result, AutomationLiveSetting.Polite);
        var buttons = new WrapPanel();
        CancellationTokenSource active = null;
        Button pair = null, refresh = null, cancel = null, forget = null, review = null, saveImage = null, queueImage = null;
        pair = LivingButton("Pair Chrome", async () => await Check(true));
        refresh = LivingButton("Refresh summary", async () => await Check(false));
        review = LivingButton("Review Chrome image", async () => await Check(false, true));
        saveImage = LivingButton("Save PNG…", async () => await SaveSelection(false));
        queueImage = LivingButton("Queue PNG…", async () => await SaveSelection(true));
        queueImage.ToolTip = "Choose a destination and allow this download to continue after Studio closes.";
        cancel = LivingButton("Cancel check", () => active?.Cancel());
        forget = LivingButton("Forget pairing", Forget);
        foreach (var button in new[] { pair, refresh, review, saveImage, queueImage, cancel, forget })
        {
            button.Margin = new Thickness(0, 3, 8, 3);
            buttons.Children.Add(button);
        }
        void Sync()
        {
            bool paired = File.Exists(BrowserPairingPath);
            cancel.IsEnabled = active != null;
            pair.IsEnabled = active == null && !paired;
            refresh.IsEnabled = forget.IsEnabled = review.IsEnabled = active == null && paired;
            queueImage.IsEnabled = saveImage.IsEnabled = selection != null && active == null && paired;
        }
        void ClearSelection()
        {
            expiry.Stop();
            selection = null;
            preview.Text = "";
            queueImage.IsEnabled = saveImage.IsEnabled = false;
        }
        async Task SaveSelection(bool background)
        {
            var image = selection;
            if (active != null || image == null) return;
            var picker = new Microsoft.Win32.SaveFileDialog
            {
                Title = background ? "Queue a background download without replacing existing files"
                    : "Save a new PNG without replacing existing files",
                Filter = "PNG image (*.png)|*.png", FileName = "Chrome image.png", DefaultExt = ".png",
                AddExtension = true, OverwritePrompt = false, CheckPathExists = true
            };
            try
            {
                if (picker.ShowDialog(this) != true) return;
                if (image != selection || !image.Fresh || !File.Exists(BrowserPairingPath))
                {
                    ClearSelection();
                    status.Text = "Review the image again before saving.";
                    return;
                }
                using var task = new CancellationTokenSource(TimeSpan.FromSeconds(40));
                active = task;
                ClearSelection();
                Sync();
                if (background)
                {
                    // Closing a review can cancel a foreground save. A submitted
                    // queue request instead has the queue's own Stop control.
                    cancel.IsEnabled = false;
                    status.Text = "Adding the approved download to Media Hunter…";
                    var request = PngRequest(image.Url, picker.FileName, image.Width, image.Height);
                    var state = await MediaCommand(projectRoot, "queue-png", request);
                    status.Text = state.Paused ? "Queued. Select Resume in Media Hunter queue to download."
                        : "Added to Media Hunter queue. Check the queue for the verified result.";
                    mediaQueue.Show();
                    return;
                }
                status.Text = "Downloading and verifying the selected PNG…";
                status.Text = await SaveBrowserPng(projectRoot, image.Url, picker.FileName, image.Width, image.Height, task.Token);
                mediaQueue.Refresh();
            }
            catch (MediaCommandException error)
            {
                status.Text = error.Message;
            }
            catch (Exception error) when (BrowserCheckError(error) || error is System.Runtime.InteropServices.COMException)
            {
                status.Text = background ? "Queue request unconfirmed. Refresh Media Hunter queue before retrying."
                    : "Save unconfirmed. Use Check interrupted in Media Hunter queue before retrying.";
            }
            finally
            {
                active = null;
                Sync();
            }
        }
        void Forget()
        {
            if (active != null) return;
            result.Text = "";
            ClearSelection();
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
        async Task Check(bool first, bool imageReview = false)
        {
            if (active != null) return;
            using var timeout = new CancellationTokenSource(TimeSpan.FromSeconds(60));
            active = timeout;
            Sync();
            result.Text = "";
            ClearSelection();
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
                BrowserImage selected = null;
                if (imageReview) status.Text = "Open Media Hunter in the Chrome toolbar and choose a direct PNG for review.";
                var text = await ReceiveBrowserSummary(pipe, channel, key, extension, timeout.Token,
                    imageReview ? image => selected = image : null);
                timeout.Token.ThrowIfCancellationRequested();
                if (selected != null)
                {
                    selection = selected;
                    preview.Text = text;
                    expiry.Start();
                    status.Text = "Save only images you can use. Queue PNG keeps the request locally and can download after Studio closes. Use Stop queue to cancel.";
                    return;
                }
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
        expiry.Tick += (_, _) =>
        {
            ClearSelection();
            status.Text = "Image selection expired. Review it again to save.";
        };
        void StopCheck()
        {
            ClearSelection();
            active?.Cancel();
        }
        stopBrowserSummary = StopCheck;
        section.Expanded += (_, _) =>
        {
            Sync();
            status.Text = refresh.IsEnabled ? "Paired. Refresh and approve in Chrome for a new observation."
                : "Disconnected. Load the ReflexCore Local Page extension and enable its native host first.";
        };
        section.Collapsed += (_, _) => StopCheck();
        section.IsVisibleChanged += (_, _) => { if (!section.IsVisible) StopCheck(); };
        Closed += (_, _) => StopCheck();
        Space(panel, Detail("Refresh summary sends counts only. Review Chrome image lets you check one PNG address before choosing Save PNG or Queue PNG."), 4);
        Space(panel, buttons, 4);
        Space(panel, status, 4);
        Space(panel, code, 4);
        Space(panel, result, 4);
        Space(panel, preview, 4);
        Space(content, section, 4);
        Space(content, mediaQueue.Section, 4);
    }

    internal static bool BrowserCheckError(Exception error) => error is IOException or InvalidDataException or OperationCanceledException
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

    // Framework UtcNow can lag a fresh Chromium epoch sample by a Windows clock tick.
    // Keep the signed time and the strict no-future check in both receivers.
    [DllImport("kernel32.dll")]
    static extern void GetSystemTimePreciseAsFileTime(out long fileTime);

    static DateTimeOffset BrowserUtcNow()
    {
        GetSystemTimePreciseAsFileTime(out long fileTime);
        return new DateTimeOffset(DateTime.FromFileTimeUtc(fileTime));
    }

    async Task<string> ReceiveBrowserSummary(NamedPipeServerStream pipe, string channel, string key,
        string expectedExtension, CancellationToken token, Action<BrowserImage> select)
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
        await WriteChromeFrame(pipe, json, new { schema = BrowserSchema, request, proof = Sign((select == null ? "studio|" : "select-png|") + binding) }, token);
        var observation = await ReadChromeFrame(pipe, json, token);
        string[] fields = select != null
            ? new[] { "window", "tab", "document", "width", "height", "sampled", "url" }
            : new[] { "window", "tab", "total", "pinned", "audible", "discarded", "grouped", "images", "videos",
            "width", "height", "partial", "document", "sampled" };
        if (observation.Count != fields.Length + 4 || !observation.TryGetValue("schema", out schema) || !Equals(schema, BrowserSchema) ||
            !observation.TryGetValue("operation", out operation) || !Equals(operation, select == null ? "observe" : "select_png") ||
            !observation.TryGetValue("request", out var id) || !Equals(id, request) ||
            !observation.TryGetValue("proof", out var signature) || signature is not string proof ||
            fields.Any(field => !observation.TryGetValue(field, out var value) ||
                (field is "document" or "url" ? value is not string : value is not (int or long))))
            throw new InvalidDataException();
        // The pinned Rust host enforces typed bounds. Check the exact signed values again after IPC.
        var body = string.Join("|", fields.Select(field => Convert.ToString(observation[field], CultureInfo.InvariantCulture)));
        var expected = Sign((select == null ? "observe|" : "select_png|") + binding + "|" + body);
        if (proof.Length != expected.Length) throw new InvalidDataException();
        int difference = 0;
        for (int i = 0; i < proof.Length; ++i) difference |= proof[i] ^ expected[i];
        var sampled = DateTimeOffset.FromUnixTimeMilliseconds(Convert.ToInt64(observation["sampled"]));
        var age = BrowserUtcNow().ToUnixTimeMilliseconds() - sampled.ToUnixTimeMilliseconds();
        if (difference != 0 || age is < 0 or > 5000) throw new InvalidDataException();
        token.ThrowIfCancellationRequested();
        if (select != null)
        {
            var image = new BrowserImage((string)observation["url"], (int)observation["width"], (int)observation["height"], sampled);
            await WriteChromeFrame(pipe, json, new { schema = BrowserSchema, request, accepted = true, proof = Sign("selected|" + binding) }, token);
            select(image);
            return $"{image.Width} × {image.Height} · Quality unknown · Review expires in 60 seconds\n{image.Url}";
        }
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
