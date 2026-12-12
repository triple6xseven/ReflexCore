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
using Forms = System.Windows.Forms;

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
        var preview = Detail("");
        AutomationProperties.SetName(preview, "Chrome image selection");
        BrowserImage selection = null;
        string selectionBinding = null;
        var expiry = new System.Windows.Threading.DispatcherTimer { Interval = TimeSpan.FromSeconds(60) };
        AutomationProperties.SetName(status, "Browser connection");
        AutomationProperties.SetName(result, "Browser window result");
        AutomationProperties.SetLiveSetting(result, AutomationLiveSetting.Polite);
        var buttons = new WrapPanel();
        var imageActions = new WrapPanel();
        CancellationTokenSource active = null;
        Button pair = null, refresh = null, cancel = null, forget = null, review = null, saveImage = null, queueImage = null;
        Button automatic = null;
        var mediaQueue = CreateMediaQueue(() =>
        {
            // Return to the right step without sending a request or losing a current review.
            section.IsExpanded = true;
            section.Dispatcher.BeginInvoke(System.Windows.Threading.DispatcherPriority.Loaded, new Action(() =>
            {
                if (!section.IsExpanded || !section.IsVisible) return;
                var next = pair.IsEnabled ? pair : queueImage.IsEnabled ? queueImage : review;
                next.BringIntoView();
                if (next.IsEnabled) next.Focus();
            }));
        });
        pair = LivingButton("Pair Chrome", async () => await Check(true));
        refresh = LivingButton("Refresh summary", async () => await Check(false));
        review = LivingButton("Review Chrome image", async () => await Check(false, true));
        saveImage = LivingButton("Save image…", async () => await SaveSelection(false));
        queueImage = LivingButton("Queue image…", async () => await SaveSelection(true));
        queueImage.ToolTip = "Choose a destination and allow this download to continue after Studio closes.";
        automatic = LivingButton("Set up auto collection…", async () => await ConfigureAutomatic());
        automatic.ToolTip = "Use the reviewed site's address and this image's width as the minimum. Chrome approval is also required.";
        cancel = LivingButton("Cancel check", () => active?.Cancel());
        forget = LivingButton("Forget pairing", async () => await Forget());
        refresh.ToolTip = "Request fresh tab counts from the paired Chrome window.";
        review.ToolTip = "Select a PNG, JPEG or static WebP in the Chrome extension.";
        saveImage.ToolTip = "Save the original image now. Keep Studio open until verification finishes.";
        forget.ToolTip = "Disable automatic collection and remove the saved Chrome pairing.";
        foreach (var button in new[] { pair, refresh, review, cancel, forget, saveImage, queueImage, automatic })
        {
            button.Margin = new Thickness(0, 3, 8, 3);
            bool imageAction = button == saveImage || button == queueImage || button == automatic;
            (imageAction ? imageActions : buttons).Children.Add(button);
        }
        void Sync()
        {
            bool paired = File.Exists(BrowserPairingPath);
            cancel.IsEnabled = active != null;
            pair.IsEnabled = active == null && !paired;
            refresh.IsEnabled = forget.IsEnabled = review.IsEnabled = active == null && paired;
            automatic.IsEnabled = queueImage.IsEnabled = saveImage.IsEnabled = selection != null && active == null && paired;
        }
        void ClearSelection()
        {
            expiry.Stop();
            selection = null;
            selectionBinding = null;
            preview.Text = "";
            automatic.IsEnabled = queueImage.IsEnabled = saveImage.IsEnabled = false;
        }
        bool StillApproved(BrowserImage image, out string extension)
        {
            var pairing = ReadBrowserPairing();
            extension = pairing.extension;
            if (image == selection && image.Fresh && selectionBinding == MediaBinding(pairing.key, extension, ImageOrigin(image)))
                return true;
            ClearSelection();
            status.Text = "The pairing or image review changed. Review the image again.";
            return false;
        }
        async Task ConfigureAutomatic()
        {
            var image = selection;
            if (active != null || image == null) return;
            try
            {
                if (!StillApproved(image, out _)) return;
                string origin = ImageOrigin(image);
                using var picker = new Forms.FolderBrowserDialog
                {
                    Description = "Choose an existing local folder for automatic image downloads.",
                    ShowNewFolderButton = false
                };
                var owner = new StudioDialogOwner(new System.Windows.Interop.WindowInteropHelper(this).Handle);
                if (picker.ShowDialog(owner) != Forms.DialogResult.OK || !StillApproved(image, out _)) return;
                string folder = picker.SelectedPath;
                string details = $"Site   {origin}\nFolder   {folder}\nMinimum width   {image.Width:N0} pixels\n\n" +
                    "Allow up to 16 direct PNG, JPEG or static WebP images from this site on one top-level page for up to 30 minutes. " +
                    "Downloads can continue after Studio closes. Existing files are never replaced.\n\n" +
                    "This replaces any existing rule and cancels its pending downloads. " +
                    "To start, you must also choose Watch this page in Chrome.\n\nEnable this rule?";
                if (MessageBox.Show(this, details, "Media Hunter · Automatic collection", MessageBoxButton.YesNo,
                    MessageBoxImage.Question, MessageBoxResult.No) != MessageBoxResult.Yes) return;
                if (!StillApproved(image, out var extension)) return;
                var json = new JavaScriptSerializer { MaxJsonLength = 32768, RecursionLimit = 3 };
                var request = Encoding.UTF8.GetBytes(json.Serialize(new {
                    origin, folder, min_width = image.Width, extension, token = selectionBinding, include_photos = true
                }) + "\n");
                if (request.Length > 8192) throw new MediaCommandException("Choose a shorter folder path.");
                using var task = new CancellationTokenSource();
                active = task;
                ClearSelection();
                Sync();
                cancel.IsEnabled = false;
                status.Text = "Saving the rule…";
                var state = await MediaCommand(projectRoot, "auto-enable", request);
                status.Text = "Choose Watch this page in the paired Chrome extension." +
                    (state.Paused ? " The queue is paused. Select Resume to allow downloads." : "");
                mediaQueue.Show();
            }
            catch (Exception error) when (BrowserCheckError(error) || error is COMException)
            {
                status.Text = error is MediaCommandException ? error.Message :
                    "Rule unconfirmed. Refresh Media Hunter queue or select Disable auto before trying again.";
            }
            finally
            {
                active = null;
                Sync();
            }
        }
        async Task SaveSelection(bool background)
        {
            var image = selection;
            if (active != null || image == null) return;
            try
            {
                var picker = ImageDialog(image.Url, background);
                if (picker.ShowDialog(this) != true) return;
                if (!StillApproved(image, out _)) return;
                var format = MediaFormat(image.Url);
                if (MediaFormat(picker.FileName).name != format.name)
                    throw new MediaCommandException($"Choose a {format.name} filename ({format.suffix}). Studio saves the original format.");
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
                    var request = ImageRequest(image.Url, picker.FileName, image.Width, image.Height);
                    var state = await MediaCommand(projectRoot, "queue-png", request);
                    status.Text = state.Paused ? "Queued. Select Resume in Media Hunter queue to download."
                        : "Added to Media Hunter queue. Check the queue for the verified result.";
                    mediaQueue.Show();
                    return;
                }
                status.Text = $"Downloading and verifying the selected {format.name}…";
                status.Text = await SaveBrowserImage(projectRoot, image.Url, picker.FileName, image.Width, image.Height, task.Token);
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
        async Task Forget()
        {
            if (active != null) return;
            result.Text = "";
            ClearSelection();
            using var task = new CancellationTokenSource();
            active = task;
            Sync();
            cancel.IsEnabled = false;
            try
            {
                status.Text = "Disabling automatic collection before disconnecting…";
                await MediaCommand(projectRoot, "auto-disable");
                mediaQueue.Refresh();
                ReadBrowserPairing();
                File.Delete(BrowserPairingPath);
                if (File.Exists(BrowserPairingPath)) throw new IOException();
                status.Text = "Disconnected. Forget the pairing in the Chrome extension too.";
            }
            catch (Exception error) when (BrowserCheckError(error))
            {
                status.Text = "Disconnect unconfirmed. Check automatic collection in Media Hunter queue, then try Forget pairing again.";
            }
            finally
            {
                active = null;
                Sync();
            }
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
                if (imageReview) status.Text = "In Chrome, choose Media Hunter → Scan page. Select a PNG, JPEG or static WebP and click Send selection to Studio.";
                var text = await ReceiveBrowserSummary(pipe, channel, key, extension, timeout.Token,
                    imageReview ? image => selected = image : null);
                timeout.Token.ThrowIfCancellationRequested();
                if (selected != null)
                {
                    selectionBinding = MediaBinding(key, extension, ImageOrigin(selected));
                    selection = selected;
                    preview.Text = text;
                    expiry.Start();
                    status.Text = "Save only images you can use. Queued downloads can continue after Studio closes. Stop queue cancels background work.";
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
            status.Text = "Image selection expired. Review it again to continue.";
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
            status.Text = refresh.IsEnabled ? "Pairing saved. Choose Review Chrome image for PNG, JPEG or static WebP, or Refresh summary for fresh tab counts."
                : "Load the ReflexCore Local Page extension and enable its native host. Then choose Pair Chrome.";
        };
        section.Collapsed += (_, _) => StopCheck();
        section.IsVisibleChanged += (_, _) => { if (!section.IsVisible) StopCheck(); };
        Closed += (_, _) => StopCheck();
        Space(panel, buttons, 4);
        Space(panel, status, 4);
        Space(panel, code, 4);
        Space(panel, result, 4);
        Space(panel, preview, 4);
        Space(panel, imageActions, 4);
        Space(content, section, 4);
        Space(content, mediaQueue.Section, 4);
    }

    static string ImageOrigin(BrowserImage image)
    {
        if (!Uri.TryCreate(image.Url, UriKind.Absolute, out var uri) || uri.UserInfo.Length != 0 ||
            !(uri.Scheme == "https" || (uri.Scheme == "http" && uri.Host == "127.0.0.1" && uri.Port >= 1024)))
            throw new InvalidDataException();
        string origin = uri.GetLeftPart(UriPartial.Authority);
        if (!image.Url.StartsWith(origin + "/", StringComparison.Ordinal)) throw new InvalidDataException();
        return origin;
    }

    // Keep an origin-bound proof for the short review. Re-read the pairing
    // after each modal dialog, so a replacement cannot inherit a selection.
    static string MediaBinding(string key, string extension, string origin)
    {
        using var sha = SHA256.Create();
        return HexBytes(sha.ComputeHash(Encoding.UTF8.GetBytes("rc-media-v1|" + key + "|" + extension + "|" + origin)));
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
            string format = MediaFormat(image.Url).name;
            await WriteChromeFrame(pipe, json, new { schema = BrowserSchema, request, accepted = true, proof = Sign("selected|" + binding) }, token);
            select(image);
            return $"Expected {format} · {image.Width} × {image.Height} · Quality unknown · Review expires in 60 seconds\n{image.Url}";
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
