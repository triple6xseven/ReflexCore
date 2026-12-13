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

    Button overviewChrome;
    Action<bool> openChromeTools;
    bool pairingChrome;
    string summaryCodeDigest, headingCodeDigest;

    static string ChromeCodeDigest(string code)
    {
        using var sha = SHA256.Create();
        return HexBytes(sha.ComputeHash(Encoding.ASCII.GetBytes(code.ToLowerInvariant())));
    }

    string ChromeCodeGuidance(string text)
    {
        if (summaryCodeDigest == null && headingCodeDigest == null) return null;
        text = text.Trim();
        if (text.Length != 32 || !text.All(Uri.IsHexDigit)) return null;
        string digest = ChromeCodeDigest(text);
        if (digest == summaryCodeDigest)
            return "This code belongs in Chrome. Open Extensions → ReflexCore Local Page → Check this window. Paste it in Studio pairing key, then select Send window summary.";
        if (digest == headingCodeDigest)
            return "This task code belongs in Chrome. Open Extensions → ReflexCore Local Page → Run a Studio task and paste the code there.";
        return null;
    }

    Button CreateChromeEntry(bool overview)
    {
        Button entry = null;
        entry = LivingButton("Connect Chrome", () =>
        {
            // Navigation can lazily build Agent. Preserve what this button actually offered.
            bool connect = entry.Tag is true;
            if (overview) SelectPage(0);
            openChromeTools?.Invoke(connect);
        }, true);
        AutomationProperties.SetAutomationId(entry, overview ? "OverviewChrome" : "AgentChrome");
        SetChromeEntry(entry, File.Exists(BrowserPairingPath), pairingChrome);
        return entry;
    }

    static void SetChromeEntry(Button entry, bool paired, bool waiting)
    {
        if (entry == null) return;
        var label = waiting ? "Show pairing code" : paired ? "Media Hunter" : "Connect Chrome";
        entry.Tag = !waiting && !paired;
        entry.Content = label;
        AutomationProperties.SetName(entry, label);
        entry.ToolTip = waiting ? "Return to the current Chrome connection" :
            paired ? "Review an image in Chrome or open the Media Hunter queue" :
            "Register this Studio for your Windows user and get a private code. Confirm in Chrome within one minute.";
    }

    void AddBrowserSummary(StackPanel content)
    {
        var tools = new WrapPanel();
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
        var remaining = Detail("");
        var countdown = new System.Windows.Threading.DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
        var lifetime = new Stopwatch();
        void ShowRemaining() => remaining.Text = Math.Max(0, 60 - (int)lifetime.Elapsed.TotalSeconds) + " s left";
        countdown.Tick += (_, _) => ShowRemaining();
        var expiry = new System.Windows.Threading.DispatcherTimer { Interval = TimeSpan.FromSeconds(60) };
        AutomationProperties.SetName(status, "Browser connection");
        AutomationProperties.SetLiveSetting(status, AutomationLiveSetting.Polite);
        AutomationProperties.SetName(result, "Browser window result");
        AutomationProperties.SetLiveSetting(result, AutomationLiveSetting.Polite);
        var buttons = new WrapPanel();
        var imageActions = new WrapPanel();
        CancellationTokenSource active = null;
        Button pair = null, refresh = null, cancel = null, forget = null, review = null, saveImage = null, queueImage = null;
        Button automatic = null;
        (StackPanel Panel, Action<int> Open) editor = default;
        void Reveal(FrameworkElement target)
        {
            // Expansion changes the scroll extent on the next layout pass.
            target.Dispatcher.BeginInvoke(System.Windows.Threading.DispatcherPriority.Loaded, new Action(() =>
            {
                if (!target.IsVisible) return;
                if (section.IsExpanded && section.IsAncestorOf(target)) section.BringIntoView();
                target.BringIntoView();
                if (target.IsEnabled && IsActive) target.Focus();
            }));
        }
        var mediaQueue = CreateMediaQueue(() =>
        {
            // Return to the right step without sending a request or losing a current review.
            section.IsExpanded = true;
            Reveal(!review.IsEnabled ? pair : queueImage.IsEnabled ? queueImage : review);
        });
        var setup = new StackPanel();
        var setupButtons = new WrapPanel();
        var instructions = Detail("1. Copy the extension path below.\n2. In Chrome open chrome://extensions, turn on Developer mode and choose Load unpacked. Paste the path in the folder picker and select the folder.\n3. Return here and click Connect Chrome. You only load ReflexCore Local Page once.");
        var hostFolder = Path.GetDirectoryName(BrowserPairingPath);
        var setupHelp = new Expander { Header = "Extension setup and repair", Content = setup };
        var firstRun = Detail("Already have ReflexCore Local Page? Select Connect Chrome. Otherwise load the included extension once.");
        var copyPath = LivingButton("Copy extension path", () =>
        {
            try
            {
                Clipboard.SetText(ChromeHost.ExtensionFolder(projectRoot));
                status.Text = "Folder path copied. In chrome://extensions choose Load unpacked and paste this path in the folder picker.";
            }
            catch (Exception error) when (BrowserCheckError(error) || error is ExternalException)
            {
                status.Text = error is ChromeHost.SetupError ? error.Message : "Could not copy the folder path. Check the clipboard and installation.";
            }
        });
        Button repair = null, remove = null, copyCode = null, install = null, openQueue = null;
        TextBlock purpose = null;
        DataObject privateClipboard = null;
        repair = LivingButton("Repair link", async () => await ChangeRegistration(false));
        remove = LivingButton("Remove link", async () => await ChangeRegistration(true));
        foreach (var button in new[] { copyPath, repair, remove })
        {
            button.Margin = new Thickness(0, 3, 8, 3);
            setupButtons.Children.Add(button);
        }
        Space(setup, instructions, 4);
        Space(setup, setupButtons, 4);
        Space(setup, Detail("Repair checks the native host for this installation. To remove the link, forget any saved pairing first. Chrome manages the extension itself."), 4);
        pair = CreateChromeEntry(false);
        install = LivingButton("Set up extension…", () =>
        {
            section.IsExpanded = true;
            setupHelp.IsExpanded = true;
            Reveal(copyPath);
        });
        openQueue = LivingButton("Open Media Hunter queue", () =>
        {
            mediaQueue.Section.IsExpanded = true;
            Reveal(mediaQueue.Section);
        });
        foreach (var button in new[] { pair, install, openQueue })
        {
            button.Margin = new Thickness(0, 3, 8, 3);
            tools.Children.Add(button);
        }
        purpose = Detail("For Media Hunter and window checks", 12);
        purpose.VerticalAlignment = VerticalAlignment.Center;
        tools.Children.Add(purpose);
        bool requestedCancel = false;
        void CancelCheck()
        {
            requestedCancel = true;
            active?.Cancel();
        }
        openChromeTools = async connect =>
        {
            section.IsExpanded = true;
            if (active == null && connect && !File.Exists(BrowserPairingPath))
            {
                setupHelp.IsExpanded = false;
                await Check(true);
            }
            else
            {
                Sync();
                Reveal(code.Visibility == Visibility.Visible ? copyCode : review.IsEnabled ? review : pair);
            }
        };
        void ReleasePairingCode()
        {
            // Clear only the same unflushed OLE object. Never inspect other clipboard data.
            try { if (privateClipboard != null && Clipboard.IsCurrent(privateClipboard)) Clipboard.Clear(); }
            catch (ExternalException) { }
            privateClipboard = null;
        }
        copyCode = LivingButton("Copy pairing code", () =>
        {
            if (active == null || code.Text.Length != 32 || !code.IsVisible) return;
            try
            {
                var clip = new DataObject();
                clip.SetText(code.Text);
                clip.SetData("ExcludeClipboardContentFromMonitorProcessing", new MemoryStream(new byte[4]));
                Clipboard.SetDataObject(clip, false);
                privateClipboard = clip;
                status.Text = "Copied. In Chrome open Extensions → ReflexCore Local Page → Check this window. Paste in Studio pairing key and select Send window summary.";
            }
            catch (ExternalException) { status.Text = "Clipboard busy. Copy the code manually and select Send window summary in Chrome."; }
        });
        copyCode.Visibility = Visibility.Collapsed;
        refresh = LivingButton("Refresh summary", async () => await Check(false));
        review = LivingButton("Review Chrome image", async () => await Check(false, true));
        saveImage = LivingButton("Save image…", async () => await SaveSelection(false));
        queueImage = LivingButton("Queue image…", async () => await SaveSelection(true));
        queueImage.ToolTip = "Choose a destination and allow this download to continue after Studio closes.";
        editor = CreatePageRuleEditor(ConfigureAutomatic);
        automatic = LivingButton("Set up auto collection…", () =>
        {
            if (selection == null || active != null) return;
            if (editor.Panel.IsVisible) editor.Panel.Visibility = Visibility.Collapsed;
            else editor.Open(selection.Width);
        });
        automatic.ToolTip = "Choose dimensions, file size, shape, formats and a collection limit for this site. Chrome approval is required.";
        cancel = LivingButton("Cancel check", CancelCheck);
        forget = LivingButton("Forget pairing", async () => await Forget());
        refresh.ToolTip = "Request fresh tab counts from the paired Chrome window.";
        review.ToolTip = "Select a PNG, JPEG or static WebP in the Chrome extension.";
        saveImage.ToolTip = "Save the original image now. Keep Studio open until verification finishes.";
        forget.ToolTip = "Disable automatic collection and remove the saved Chrome pairing.";
        foreach (var button in new[] { review, refresh, cancel, forget, saveImage, queueImage, automatic })
        {
            button.Margin = new Thickness(0, 3, 8, 3);
            bool imageAction = button == saveImage || button == queueImage || button == automatic;
            (imageAction ? imageActions : buttons).Children.Add(button);
        }
        void Sync()
        {
            bool paired = File.Exists(BrowserPairingPath);
            cancel.IsEnabled = active != null;
            SetChromeEntry(overviewChrome, paired, pairingChrome);
            SetChromeEntry(pair, paired, pairingChrome);
            install.Visibility = purpose.Visibility = !paired && active == null ? Visibility.Visible : Visibility.Collapsed;
            openQueue.Visibility = paired ? Visibility.Visible : Visibility.Collapsed;
            cancel.Visibility = active == null ? Visibility.Collapsed : Visibility.Visible;
            review.Visibility = refresh.Visibility = forget.Visibility = paired ? Visibility.Visible : Visibility.Collapsed;
            imageActions.Visibility = selection == null ? Visibility.Collapsed : Visibility.Visible;
            firstRun.Visibility = paired || active != null ? Visibility.Collapsed : Visibility.Visible;
            copyPath.IsEnabled = repair.IsEnabled = active == null;
            remove.IsEnabled = active == null && !paired;
            refresh.IsEnabled = forget.IsEnabled = review.IsEnabled = active == null && paired;
            automatic.IsEnabled = queueImage.IsEnabled = saveImage.IsEnabled = selection != null && active == null && paired;
            editor.Panel.IsEnabled = automatic.IsEnabled;
        }
        void ClearSelection()
        {
            expiry.Stop();
            selection = null;
            selectionBinding = null;
            editor.Panel.Visibility = imageActions.Visibility = Visibility.Collapsed;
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
        async Task ConfigureAutomatic(PageRule filters)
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
                string details = $"Site   {origin}\nFolder   {folder}\n{filters.Summary}\n\n" +
                    "Allow collection on one top-level page for up to 30 minutes. " +
                    "Each accepted link counts toward the limit, even if its file size is outside the chosen range. " +
                    "Downloads can continue after Studio closes. Existing files are never replaced.\n\n" +
                    "This replaces any existing rule and cancels its pending downloads. " +
                    "To start, you must also choose Watch this page in Chrome.\n\nEnable this rule?";
                if (MessageBox.Show(this, details, "Media Hunter · Automatic collection", MessageBoxButton.YesNo,
                    MessageBoxImage.Question, MessageBoxResult.No) != MessageBoxResult.Yes) return;
                if (!StillApproved(image, out var extension)) return;
                var json = new JavaScriptSerializer { MaxJsonLength = 32768, RecursionLimit = 3 };
                var request = Encoding.UTF8.GetBytes(json.Serialize(new {
                    origin, folder, min_width = filters.Width, extension, token = selectionBinding, include_photos = filters.Photos,
                    files = new { min = filters.MinimumBytes, max = filters.MaximumBytes, skip_identical = filters.SkipIdentical },
                    filter = filters.ImageFilter
                }) + "\n");
                if (request.Length > 8192) throw new MediaCommandException("Choose a shorter folder path.");
                using var task = new CancellationTokenSource();
                active = task;
                ClearSelection();
                Sync();
                cancel.IsEnabled = false;
                status.Text = "Saving the rule…";
                var state = await MediaCommand(projectRoot, "auto-enable", request);
                logs.Record(OperationalEvent.MediaRule);
                status.Text = "Choose Watch this page in the paired Chrome extension." +
                    (state.Paused ? " The queue is paused. Select Resume to allow downloads." : "");
                mediaQueue.Show();
            }
            catch (Exception error) when (BrowserCheckError(error) || error is COMException)
            {
                logs.Record(OperationalEvent.MediaFailed);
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
                    logs.Record(OperationalEvent.MediaQueued);
                    ReportMedia(state);
                    status.Text = state.Paused ? "Queued. Select Resume in Media Hunter queue to download."
                        : "Added to Media Hunter queue. Check the queue for the verified result.";
                    mediaQueue.Show();
                    return;
                }
                status.Text = $"Downloading and verifying the selected {format.name}…";
                logs.Record(OperationalEvent.MediaSave);
                status.Text = await SaveReviewedImage(projectRoot, image.Url, picker.FileName, image.Width, image.Height, task.Token,
                    outcome => logs.Record(outcome));
                mediaQueue.Refresh();
            }
            catch (MediaCommandException error)
            {
                logs.Record(OperationalEvent.MediaFailed);
                status.Text = error.Message;
            }
            catch (Exception error) when (BrowserCheckError(error) || error is System.Runtime.InteropServices.COMException)
            {
                logs.Record(OperationalEvent.MediaFailed);
                status.Text = background ? "Queue request unconfirmed. Refresh Media Hunter queue before retrying."
                    : "Save unconfirmed. Use Check interrupted in Media Hunter queue before retrying.";
            }
            finally
            {
                active = null;
                Sync();
            }
        }
        async Task ChangeRegistration(bool deleting)
        {
            if (active != null || (deleting && File.Exists(BrowserPairingPath))) return;
            if (deleting && MessageBox.Show(this, "Remove this Windows user's ReflexCore Chrome host? Chrome tools will stop working until you reconnect.",
                "Remove Chrome link", MessageBoxButton.YesNo, MessageBoxImage.Question, MessageBoxResult.No) != MessageBoxResult.Yes) return;
            using var task = new CancellationTokenSource();
            active = task;
            ClearSelection();
            Sync();
            cancel.IsEnabled = false;
            result.Text = "";
            try
            {
                if (!deleting && File.Exists(BrowserPairingPath) && ReadBrowserPairing().extension != ChromeHost.Extension)
                    throw new ChromeHost.SetupError("This pairing uses an older extension. Forget it on both sides before changing the link.");
                await Task.Run(() => ChromeHost.Configure(projectRoot, hostFolder, deleting));
                logs.Record(deleting ? OperationalEvent.ChromeRemoved : OperationalEvent.ChromeRepair);
                status.Text = deleting ? "Chrome link removed. Manage the extension in chrome://extensions."
                    : File.Exists(BrowserPairingPath) ? "Link registered. Select Refresh summary to verify this Chrome profile."
                    : "Link registered. Select Connect Chrome to pair your profile.";
            }
            catch (Exception error) when (BrowserCheckError(error))
            {
                logs.Record(OperationalEvent.ChromeSetupFailed);
                status.Text = error is ChromeHost.SetupError ? error.Message : "Could not verify the Chrome link. Check installation and current-user permissions.";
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
                logs.Record(OperationalEvent.ChromeDisconnected);
                status.Text = "Disconnected. Forget the pairing in the Chrome extension too.";
            }
            catch (Exception error) when (BrowserCheckError(error))
            {
                logs.Record(OperationalEvent.ChromeFailed);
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
            requestedCancel = false;
            pairingChrome = first;
            Sync();
            result.Text = "";
            ClearSelection();
            try
            {
                if (first)
                {
                    logs.Record(OperationalEvent.ChromeConnecting);
                    status.Text = "Checking the Chrome extension and registering this Studio…";
                    await Task.Run(() => ChromeHost.Configure(projectRoot, hostFolder));
                    timeout.Token.ThrowIfCancellationRequested();
                    logs.Record(OperationalEvent.ChromeRegistered);
                    timeout.CancelAfter(TimeSpan.FromSeconds(60));
                    lifetime.Restart();
                    ShowRemaining();
                    countdown.Start();
                }
                var (key, extension) = first ? (NewBrowserNonce(), ChromeHost.Extension) : ReadBrowserPairing();
                using var sha = SHA256.Create();
                string channel = HexBytes(sha.ComputeHash(Encoding.UTF8.GetBytes(BrowserSchema + "|" + key))).Substring(0, 32);
                using var pipe = OpenCurrentUserPipe("ReflexCore.Chrome.Browser." + channel);
                using var close = timeout.Token.Register(() => pipe.Dispose());
                if (first) summaryCodeDigest = ChromeCodeDigest(key);
                code.Text = first ? key : "";
                remaining.Visibility = copyCode.Visibility = code.Visibility = first ? Visibility.Visible : Visibility.Collapsed;
                status.Text = first
                    ? "1. Copy the private code.\n2. In Chrome open Extensions → ReflexCore Local Page → Check this window.\n3. Paste in Studio pairing key and click Send window summary within 60 seconds."
                    : "Waiting for permission. Share the window summary in the paired Chrome toolbar within 60 seconds.";
                BrowserImage selected = null;
                if (imageReview) status.Text = "In Chrome, choose Media Hunter → Scan page. Select a PNG, JPEG or static WebP and click Send selection to Studio.";
                if (first && section.IsVisible) Reveal(copyCode);
                logs.Record(OperationalEvent.ChromeWaiting);
                var text = await ReceiveBrowserSummary(pipe, channel, key, extension, first, timeout.Token,
                    imageReview ? image => selected = image : null);
                timeout.Token.ThrowIfCancellationRequested();
                if (selected != null)
                {
                    selectionBinding = MediaBinding(key, extension, ImageOrigin(selected));
                    selection = selected;
                    logs.Record(OperationalEvent.ChromeImage);
                    preview.Text = text;
                    expiry.Start();
                    status.Text = "Save only images you can use. Queued downloads can continue after Studio closes. Stop queue cancels background work.";
                    return;
                }
                logs.Record(OperationalEvent.ChromeVerified);
                result.Text = text;
                status.Text = first ? "Paired. Choose Review Chrome image to start Media Hunter." :
                    "Connected for this check. Refresh to see later changes.";
            }
            catch (Exception error) when (BrowserCheckError(error))
            {
                logs.Record(timeout.IsCancellationRequested ? OperationalEvent.ChromeCancelled :
                    error is ChromeHost.SetupError ? OperationalEvent.ChromeSetupFailed : OperationalEvent.ChromeFailed);
                status.Text = error is ChromeHost.SetupError ? error.Message :
                    timeout.IsCancellationRequested ? requestedCancel ? "Check cancelled." :
                    first ? "Code expired. Select Connect Chrome for a new code." : "Check expired. Start a new check when Chrome is ready." :
                    "Connection unconfirmed. Try Extension setup and repair → Repair link and check the selected profile.";
                if (first && File.Exists(BrowserPairingPath))
                    status.Text += " Pairing saved locally. If Chrome did not save it, forget both sides and pair again.";
            }
            finally
            {
                active = null;
                pairingChrome = false;
                countdown.Stop();
                lifetime.Stop();
                ReleasePairingCode();
                code.Clear();
                remaining.Visibility = copyCode.Visibility = code.Visibility = Visibility.Collapsed;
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
            CancelCheck();
        }
        stopBrowserSummary = StopCheck;
        section.Expanded += (_, e) =>
        {
            if (e.OriginalSource != section) return;
            Sync();
            if (active != null) return;
            status.Text = refresh.IsEnabled ? "Pairing saved. Choose Review Chrome image for PNG, JPEG or static WebP, or Refresh summary for fresh tab counts."
                : "";
        };
        section.Collapsed += (_, e) => { if (e.OriginalSource == section) StopCheck(); };
        // A user may look at Overview while copying the first link code. Keep only
        // this explicit handshake alive until its original deadline. Stop, close
        // and collapsing the check still revoke it. Image review never follows.
        section.IsVisibleChanged += (_, _) => { if (!section.IsVisible && !pairingChrome) StopCheck(); };
        Closed += (_, _) => StopCheck();
        var codeLine = new DockPanel();
        DockPanel.SetDock(copyCode, Dock.Left);
        copyCode.Margin = new Thickness(0, 0, 8, 0);
        remaining.Margin = new Thickness(8, 0, 0, 0);
        remaining.Visibility = Visibility.Collapsed;
        remaining.VerticalAlignment = VerticalAlignment.Center;
        DockPanel.SetDock(remaining, Dock.Right);
        codeLine.Children.Add(remaining);
        codeLine.Children.Add(copyCode);
        codeLine.Children.Add(code);
        Space(panel, firstRun, 4);
        Space(panel, status, 4);
        Space(panel, codeLine, 4);
        Space(panel, buttons, 4);
        Space(panel, result, 4);
        Space(panel, preview, 4);
        Space(panel, imageActions, 4);
        Space(panel, editor.Panel, 4);
        Space(panel, setupHelp, 4);
        Space(content, tools, 8);
        Space(content, section, 4);
        Space(content, mediaQueue.Section, 4);
        Sync();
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
        string expectedExtension, bool first, CancellationToken token, Action<BrowserImage> select)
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
            !Regex.IsMatch(extension, @"\A[a-p]{32}\z") || expectedExtension != extension)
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
        if (first) SaveBrowserPairing(key, extension);
        await WriteChromeFrame(pipe, json, new { schema = BrowserSchema, request, accepted = true, proof = Sign("accepted|" + binding) }, token);
        var media = Equals(observation["document"], "-") ? "Media not requested" :
            $"Images: {observation["images"]} · Videos: {observation["videos"]}" +
            (Equals(observation["width"], 0) ? "" : $" · Largest image: {observation["width"]} × {observation["height"]} CSS px") +
            (Equals(observation["partial"], 1) ? " · Partial scan" : "");
        return $"Tabs: {observation["total"]} · Pinned: {observation["pinned"]} · Audible: {observation["audible"]} · " +
            $"Discarded: {observation["discarded"]} · Grouped: {observation["grouped"]}\n{media}\n" +
            $"Observed at {sampled.LocalDateTime:G} · One window, snapshot only";
    }
}
