using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Threading;

namespace ReflexCore.Studio;

internal sealed class LimitChord
{
    IntPtr target;
    long pressed;
    bool held, blocked;

    // Trigger once on release. AltGr and longer Studio stop/HUD chords are excluded.
    internal bool Poll(IntPtr window, bool control, bool alt, bool other, long now)
    {
        if (!held && control && alt)
        {
            held = true;
            pressed = now;
            target = window;
            blocked = window == IntPtr.Zero;
        }
        if (!held) return false;
        blocked |= other || target != window || now - pressed > 3000;
        if (control || alt) return false;
        held = false;
        return !blocked;
    }
}

public sealed partial class StudioWindow
{
    const string LimitConfig = "codex-note.json";
    readonly DispatcherTimer limitKeys = new(DispatcherPriority.Input) { Interval = TimeSpan.FromMilliseconds(30) };
    readonly Stopwatch limitClock = Stopwatch.StartNew();
    LimitChord limitChord = new();
    CancellationTokenSource limitRequest;
    TextBlock limitStatus;
    Sw limitSwitch, directLimits;
    Button saveLimitsNow, openLimitNote;
    TextBlock limitHint;
    Window limitToast;
    IntPtr limitFront, readingWindow;
    string limitApp = "";
    bool noteWasVisible, limitClosed;
    long nextNoteCheck;

    [DllImport("user32.dll", EntryPoint = "GetAsyncKeyState")]
    static extern short LimitKey(int key);
    static bool DownForNote(int key) => (LimitKey(key) & 0x8000) != 0;

    // Agent is built lazily. Restore the user's choice even on an Overview launch.
    void InitializeLimitNote()
    {
        var config = Path.Combine(WidgetSettings.Folder, LimitConfig);
        var settings = WidgetSettings.Read(config);
        bool enabled = !hostedAgentTest && actions != null && WidgetSettings.Bool(settings, "enabled");
        directLimits = new Sw(enabled && WidgetSettings.Bool(settings, "direct")) { VerticalAlignment = VerticalAlignment.Center };
        AutomationProperties.SetName(directLimits, "Read resets directly from Codex");
        limitSwitch = new Sw(enabled) { VerticalAlignment = VerticalAlignment.Center };
        AutomationProperties.SetName(limitSwitch, "Enable Ctrl+Alt for the Codex limit note");
        limitStatus = Detail(enabled ? ReadyForNote() : "Off. No screen reading or file updates.");
        AutomationProperties.SetLiveSetting(limitStatus, AutomationLiveSetting.Polite);
        AutomationProperties.SetName(limitStatus, "Codex note status");
        limitKeys.Tick += CheckLimitShortcut;
        Loaded += (_, _) => SetLimitMonitoring(limitSwitch.On);
        Closed += (_, _) => { limitClosed = true; SetLimitMonitoring(false); };
    }

    string ReadyForNote() => directLimits.On ? "Ready · Both available limits, one shortcut." : "Ready · Visible menu only.";

    void RefreshLimitActions()
    {
        if (saveLimitsNow == null) return;
        directLimits.IsEnabled = limitSwitch.On;
        saveLimitsNow.IsEnabled = openLimitNote.IsEnabled = limitSwitch.On && limitRequest == null;
        saveLimitsNow.Visibility = directLimits.On ? Visibility.Visible : Visibility.Collapsed;
        limitHint.Text = directLimits.On
            ? "In Codex, tap Ctrl + left Alt and release. No menu needed. Or use Save limits now while Codex is open."
            : "In Codex, hover over a limit until “Resets in” appears. Tap Ctrl + left Alt and release with the menu and profile in view.";
    }

    void AddLimitNote(StackPanel content)
    {
        var panel = new StackPanel();
        var bar = new WrapPanel { VerticalAlignment = VerticalAlignment.Center };
        void Option(Sw toggle, string title)
        {
            bar.Children.Add(toggle);
            var label = Heading(title, 13);
            label.Margin = new Thickness(8, 0, 16, 0);
            bar.Children.Add(label);
        }
        Option(limitSwitch, "Ctrl + Alt");
        Option(directLimits, "Read resets directly from Codex");
        panel.Children.Add(bar);
        limitHint = Detail("");
        Space(panel, limitHint, 5);
        Space(panel, Detail("Direct mode asks the installed Codex app for current limits only when you request it. Your Desktop ladno.txt may sync. It stores a short account tag, times and the visible name when readable."), 4);
        var buttons = new WrapPanel();
        saveLimitsNow = LivingButton("Save limits now", () => RunLimitNote(IntPtr.Zero, false, true, true));
        openLimitNote = LivingButton("Open refreshed note", () => RunLimitNote(IntPtr.Zero, true, true));
        saveLimitsNow.Margin = new Thickness(0, 0, 8, 0);
        buttons.Children.Add(saveLimitsNow);
        buttons.Children.Add(openLimitNote);
        Space(panel, buttons, 6);
        Space(panel, limitStatus, 6);
        Space(content, new Expander { Header = "Codex limit note", Content = panel }, 4);
        RefreshLimitActions();
        void Change(Sw source, bool on)
        {
            if (hostedAgentTest || actions == null) { source.Put(!on); return; }
            bool direct = limitSwitch.On && directLimits.On;
            try
            {
                if (on && !File.Exists(CodexNote.PathOnDesktop)) throw new FileNotFoundException();
                var values = new Dictionary<string, object> { ["enabled"] = limitSwitch.On, ["direct"] = direct };
                WidgetSettings.Save(values, values.Keys, LimitConfig);
            }
            catch (Exception ex)
            {
                source.Put(!on);
                limitStatus.Text = ex is FileNotFoundException ? "Create ladno.txt on the Desktop first." : "Could not save this setting.";
                return;
            }
            directLimits.Put(direct);
            limitStatus.Text = limitSwitch.On ? ReadyForNote() : "Off. The note stays on your Desktop.";
            SetLimitMonitoring(limitSwitch.On);
            RefreshLimitActions();
        }
        limitSwitch.Changed += on => Change(limitSwitch, on);
        directLimits.Changed += on => Change(directLimits, on);
    }

    void SetLimitMonitoring(bool enabled)
    {
        limitKeys.Stop();
        limitRequest?.Cancel();
        limitToast?.Close();
        limitToast = null;
        limitChord = new LimitChord();
        noteWasVisible = false;
        if (!enabled || limitClosed) return;
        limitKeys.Interval = TimeSpan.FromMilliseconds(30);
        limitFront = IntPtr.Zero;
        limitKeys.Start();
        RunLimitNote(IntPtr.Zero, false, false);
    }

    void CheckLimitShortcut(object sender, EventArgs e)
    {
        IntPtr front = CodexScreen.GetForegroundWindow();
        long now = limitClock.ElapsedMilliseconds;
        if (front != limitFront)
        {
            if (readingWindow != IntPtr.Zero && front != readingWindow) limitRequest?.Cancel();
            limitFront = front;
            limitApp = CodexScreen.App(front);
            limitKeys.Interval = TimeSpan.FromMilliseconds(limitApp is "chatgpt" or "codex" or "notepad" ? 30 : 170);
            noteWasVisible = false;
            nextNoteCheck = 0;
            limitChord = new LimitChord();
        }
        if (limitApp == "notepad" && now >= nextNoteCheck)
        {
            nextNoteCheck = now + 450;
            bool visible = CodexScreen.NoteInFront(front);
            if (visible && !noteWasVisible && limitRequest == null) RunLimitNote(IntPtr.Zero, false, true);
            noteWasVisible = visible;
        }
        if (limitApp is not ("chatgpt" or "codex" or "notepad")) return;
        bool ctrl = DownForNote(0x11), alt = DownForNote(0xA4);
        bool other = (ctrl || alt) && (DownForNote(0xA5) || DownForNote(0x10) || DownForNote(0x5B) || DownForNote(0x5C) ||
            DownForNote(0x50) || DownForNote(0x48) || DownForNote(0x79) || DownForNote(0x1B));
        if (!limitChord.Poll(front, ctrl, alt, other, now)) return;
        if (limitRequest != null)
        {
            if (limitApp != "notepad" || CodexScreen.NoteInFront(front))
                ShowLimitNotice("A note check is in progress. Wait for it to finish.");
            return;
        }
        if (limitApp != "notepad") RunLimitNote(front, false, true);
        else if (CodexScreen.NoteInFront(front)) RunLimitNote(IntPtr.Zero, false, true);
    }

    async void RunLimitNote(IntPtr window, bool open, bool notify, bool saveNow = false)
    {
        if (limitRequest != null || limitClosed || limitSwitch?.On != true || (saveNow && !directLimits.On)) return;
        bool capture = window != IntPtr.Zero;
        bool direct = (capture || saveNow) && directLimits.On;
        bool recording = capture || saveNow;
        using var request = new CancellationTokenSource();
        using var deadline = CancellationTokenSource.CreateLinkedTokenSource(request.Token);
        deadline.CancelAfter(TimeSpan.FromSeconds(direct ? 12 : 4));
        limitRequest = request;
        readingWindow = window;
        var token = deadline.Token;
        RefreshLimitActions();
        string message;
        bool writing = false, verified = false;
        try
        {
            string path = CodexNote.PathOnDesktop;
            string root = projectRoot;
            if (notify) limitStatus.Text = direct ? "Checking Codex limits…" : capture ? "Reading the visible Codex limit…" : "Updating countdowns…";
            if (capture && direct) ShowLimitNotice("Checking Codex limits…");
            var result = await Task.Run(async () =>
            {
                CodexLimit[] rows = Array.Empty<CodexLimit>();
                if (direct)
                {
                    string name = capture ? await CodexScreen.FooterAsync(root, window, token).ConfigureAwait(false) : null;
                    rows = await CodexResetReader.ReadAsync(window, name, token).ConfigureAwait(false);
                }
                else if (capture)
                {
                    var value = await CodexScreen.ReadAsync(root, window, token).ConfigureAwait(false);
                    if (value == null) throw new FormatException();
                    rows = new[] { value };
                }
                token.ThrowIfCancellationRequested();
                bool Current() => !token.IsCancellationRequested && (!capture || CodexScreen.GetForegroundWindow() == window);
                if (!Current()) throw new OperationCanceledException();
                writing = true;
                var next = CodexNote.UpdateBatch(path, rows, DateTimeOffset.Now, Current);
                return (Rows: rows, Next: next);
            }, token);
            verified = true;
            if (request.IsCancellationRequested || limitClosed) return;
            var now = DateTimeOffset.Now;
            message = recording
                ? "Saved to ladno.txt · " + result.Rows[0].Profile + "\n" +
                    string.Join("\n", result.Rows.Select(r => r.Summary(now)))
                : result.Next == null ? "No upcoming reset saved. Use Ctrl + Alt in Codex."
                    : "Desktop · ladno.txt\n" + result.Next.Summary(now);
            if (open)
            {
                using var editor = Process.Start(new ProcessStartInfo(Path.Combine(Environment.SystemDirectory, "notepad.exe"),
                    "\"" + path + "\"") { UseShellExecute = false });
            }
        }
        catch (Exception) when (request.IsCancellationRequested)
        {
            if (limitClosed || !limitSwitch.On || direct != (recording && directLimits.On)) return;
            message = "Stopped · Keep Codex in front until the check finishes.";
        }
        catch (Exception) when (!writing && token.IsCancellationRequested)
        { message = "No update · Codex took too long to respond. Try again."; }
        catch (CodexResetReader.Unavailable ex) { message = "No update · " + ex.Message; }
        catch (OperationCanceledException) { message = "Stopped · Keep Codex in front until the check finishes."; }
        catch (Exception) when (direct && !writing)
        { message = "No update · Could not read Codex limits. Check your connection or use the visible menu."; }
        catch (CodexUsage.ExpiredFrameException) { message = "No update · Keep the menu visible and tap Ctrl + Alt again."; }
        catch (FormatException) { message = "No update · Hover until “Resets in” appears or enable direct reading in Agent → Codex limit note."; }
        catch (FileNotFoundException) { message = "Create ladno.txt on the Desktop, then try again."; }
        catch (InvalidDataException) { message = "Check ladno.txt. Use a local UTF-8 file and keep your notes outside the ReflexCore block."; }
        catch (InvalidOperationException) { message = "Uncover the lower left corner of Codex and try again."; }
        catch (Exception) { message = "Could not verify ladno.txt. Check Desktop access and save any edits."; }
        finally
        {
            limitRequest = null;
            readingWindow = IntPtr.Zero;
            RefreshLimitActions();
        }
        if (limitClosed || !limitSwitch.On) return;
        if (notify || !verified) limitStatus.Text = message;
        if (notify && !open) ShowLimitNotice(message);
    }

    [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr window, int index);
    [DllImport("user32.dll")] static extern int SetWindowLong(IntPtr window, int index, int style);

    Window CreateNotice(TextBlock text)
    {
        text.Foreground = (Brush)FindResource("Text");
        var area = SystemParameters.WorkArea;
        var card = LivingCard(text);
        card.Background = (Brush)FindResource("LivingPanel");
        card.BorderBrush = (Brush)FindResource("LivingLine");
        card.CornerRadius = new CornerRadius(12);
        card.Padding = new Thickness(16, 11, 16, 11);
        var popup = new Window
        {
            WindowStyle = WindowStyle.None, ShowActivated = false, ShowInTaskbar = false, Topmost = true,
            ResizeMode = ResizeMode.NoResize, AllowsTransparency = true, Background = Brushes.Transparent,
            IsHitTestVisible = false, Content = card, Width = 378, SizeToContent = SizeToContent.Height,
            Left = Math.Max(area.Left, area.Right - 396), Top = area.Top + 24
        };
        popup.SourceInitialized += (_, _) =>
        {
            var handle = new System.Windows.Interop.WindowInteropHelper(popup).Handle;
            // Do not steal focus or intercept a click through the transparent overlay.
            SetWindowLong(handle, -20, GetWindowLong(handle, -20) | 0x08000000 | 0x80 | 0x20);
        };
        return popup;
    }

    void ShowLimitNotice(string message)
    {
        limitToast?.Close();
        var popup = CreateNotice(Detail(message, 13));
        var hide = new DispatcherTimer { Interval = TimeSpan.FromSeconds(4) };
        hide.Tick += (_, _) => popup.Close();
        popup.Closed += (_, _) => { hide.Stop(); if (limitToast == popup) limitToast = null; };
        limitToast = popup;
        popup.Show();
        hide.Start();
    }
}
