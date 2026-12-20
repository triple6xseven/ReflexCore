using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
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
        blocked |= other || target != window || now - pressed > 1400;
        if (control || alt) return false;
        held = false;
        return !blocked;
    }
}

public sealed partial class StudioWindow
{
    const string LimitConfig = "codex-note.json";
    readonly DispatcherTimer limitKeys = new(DispatcherPriority.Background) { Interval = TimeSpan.FromMilliseconds(45) };
    readonly Stopwatch limitClock = Stopwatch.StartNew();
    LimitChord limitChord = new();
    CancellationTokenSource limitRequest;
    TextBlock limitStatus;
    Sw limitSwitch;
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
        bool enabled = !hostedAgentTest && actions != null && WidgetSettings.Bool(WidgetSettings.Read(config), "enabled");
        limitSwitch = new Sw(enabled) { VerticalAlignment = VerticalAlignment.Center };
        AutomationProperties.SetName(limitSwitch, "Enable Ctrl+Alt for the Codex limit note");
        limitStatus = Detail(enabled ? "Ready in Codex." : "Off. No screen reading or file updates.");
        AutomationProperties.SetLiveSetting(limitStatus, AutomationLiveSetting.Polite);
        AutomationProperties.SetName(limitStatus, "Codex note status");
        limitKeys.Tick += CheckLimitShortcut;
        Loaded += (_, _) => SetLimitMonitoring(limitSwitch.On);
        Closed += (_, _) => { limitClosed = true; SetLimitMonitoring(false); };
    }

    void AddLimitNote(StackPanel content)
    {
        var panel = new StackPanel();
        var bar = new WrapPanel { VerticalAlignment = VerticalAlignment.Center };
        bar.Children.Add(limitSwitch);
        var caption = Heading("Ctrl + Alt", 13);
        caption.Margin = new Thickness(8, 0, 14, 0);
        bar.Children.Add(caption);
        var open = LivingButton("Open refreshed note", () => RunLimitNote(IntPtr.Zero, true, true));
        open.IsEnabled = limitSwitch.On;
        bar.Children.Add(open);
        panel.Children.Add(bar);
        Space(panel, Detail("Create ladno.txt on your Desktop. In Codex, hover over the 5-hour or weekly limit until “Resets in” appears. Tap Ctrl + left Alt together and release. Keep the menu visible."), 4);
        Space(panel, Detail("Saves the visible profile name and times to that note only. Desktop sync may copy it. Refreshes on opening it in Notepad while Studio runs."), 4);
        Space(panel, limitStatus, 6);
        Space(content, new Expander { Header = "Codex limit note", Content = panel }, 4);
        limitSwitch.Changed += on =>
        {
            try
            {
                if (on && !File.Exists(CodexNote.PathOnDesktop)) throw new FileNotFoundException();
                WidgetSettings.Save(new Dictionary<string, object> { ["enabled"] = on }, new[] { "enabled" }, LimitConfig);
            }
            catch (Exception ex)
            {
                limitSwitch.Put(!on);
                limitStatus.Text = ex is FileNotFoundException ? "Create ladno.txt on the Desktop first." : "Could not save this setting.";
                return;
            }
            open.IsEnabled = on;
            limitStatus.Text = on ? "Ready in Codex." : "Off. The note stays on your Desktop.";
            SetLimitMonitoring(on);
        };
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
        limitKeys.Interval = TimeSpan.FromMilliseconds(45);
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
            limitKeys.Interval = TimeSpan.FromMilliseconds(limitApp is "chatgpt" or "codex" or "notepad" ? 40 : 270);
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
        if (!limitChord.Poll(front, ctrl, alt, other, now) || limitRequest != null) return;
        if (limitApp != "notepad") RunLimitNote(front, false, true);
        else if (CodexScreen.NoteInFront(front)) RunLimitNote(IntPtr.Zero, false, true);
    }

    async void RunLimitNote(IntPtr window, bool open, bool notify)
    {
        if (limitRequest != null || limitClosed || limitSwitch?.On != true) return;
        using var request = new CancellationTokenSource(TimeSpan.FromSeconds(4));
        limitRequest = request;
        readingWindow = window;
        var token = request.Token;
        string message;
        try
        {
            bool capture = window != IntPtr.Zero;
            string path = CodexNote.PathOnDesktop;
            string root = projectRoot;
            limitStatus.Text = capture ? "Reading the visible Codex limit…" : "Updating countdowns…";
            var reading = await Task.Run(async () =>
            {
                var value = capture ? await CodexScreen.ReadAsync(root, window, token).ConfigureAwait(false) : null;
                if (capture && value == null) throw new FormatException();
                token.ThrowIfCancellationRequested();
                bool Current() => !token.IsCancellationRequested && (!capture || CodexScreen.GetForegroundWindow() == window);
                if (!Current()) throw new OperationCanceledException();
                var next = CodexNote.Update(path, value, DateTimeOffset.Now, Current);
                return value ?? next;
            }, token);
            if (token.IsCancellationRequested || limitClosed) return;
            message = (capture ? "Saved to ladno.txt" : "Desktop · ladno.txt") +
                (reading == null ? "  ·  No pending reset." : "\n" + reading.Summary(DateTimeOffset.Now));
            if (open)
            {
                using var editor = Process.Start(new ProcessStartInfo(Path.Combine(Environment.SystemDirectory, "notepad.exe"),
                    "\"" + path + "\"") { UseShellExecute = false });
            }
        }
        catch (CodexUsage.ExpiredFrameException) { message = "The menu took too long to read. Keep it visible and tap Ctrl + Alt again."; }
        catch (FormatException) { message = "Hover over a Codex limit until “Resets in” appears. Keep your profile name visible and tap Ctrl + Alt again."; }
        catch (FileNotFoundException) { message = "Create ladno.txt on the Desktop, then try again."; }
        catch (InvalidDataException) { message = "Check ladno.txt. Use a local UTF-8 file and keep your notes outside the ReflexCore block."; }
        catch (OperationCanceledException) { message = "Reading stopped. Keep the Codex menu visible and try again."; }
        catch (InvalidOperationException) { message = "Uncover the lower left corner of Codex and try again."; }
        catch (Exception) { message = "Could not verify the note. Check Desktop access, save any edits and try again."; }
        finally { limitRequest = null; readingWindow = IntPtr.Zero; }
        if (limitClosed || !limitSwitch.On) return;
        limitStatus.Text = message;
        if (notify && !open) ShowLimitNotice(message);
    }

    void ShowLimitNotice(string message)
    {
        limitToast?.Close();
        var text = Detail(message, 13);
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
            IsHitTestVisible = false, Content = card, Width = 342, SizeToContent = SizeToContent.Height,
            Left = Math.Max(area.Left, area.Right - 360), Top = area.Top + 24
        };
        var hide = new DispatcherTimer { Interval = TimeSpan.FromSeconds(4) };
        hide.Tick += (_, _) => popup.Close();
        popup.Closed += (_, _) => { hide.Stop(); if (limitToast == popup) limitToast = null; };
        limitToast = popup;
        popup.Show();
        hide.Start();
    }
}
