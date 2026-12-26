using Microsoft.Win32;
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    const string IntegrationPreferences = "cs16-integration-check.json";
    const string IntegrationInstaller = "ReflexCore-CS16-Integration-Setup-win-x64.exe";

    static string IntegrationDownload(string version)
    {
        const string releases = "https://github.com/triple6xseven/ReflexCore/releases";
        // Never derive an arbitrary host, path or executable from local settings.
        return System.Text.RegularExpressions.Regex.IsMatch(version ?? "",
            @"\A[0-9]+\.[0-9]+\.[0-9]+-(?:alpha|beta)\.[0-9]+-windows\.[0-9]+\z")
            ? releases + "/download/v" + version + "/" + IntegrationInstaller
            : releases;
    }

    UIElement BuildPlayIntegration()
    {
        var saved = WidgetSettings.Read(Path.Combine(WidgetSettings.Folder, IntegrationPreferences));
        bool automaticEnabled = WidgetSettings.Bool(saved, "automatic");
        bool attemptedAutomaticCheck = false, automaticCheckRunning = false;
        CancellationTokenSource running = null;
        string recordedStamp = WidgetSettings.String(saved, "input_stamp");
        string recordedState = WidgetSettings.String(saved, "state");
        string recordedTime = WidgetSettings.String(saved, "checked_utc");
        if (IntegrationCaption(recordedState) == null || !TryIntegrationTime(recordedTime, out _))
            recordedStamp = "";
        string shownStamp = IntegrationInputStamp();
        var panel = new StackPanel { Margin = new Thickness(6, 8, 6, 0) };
        var state = Heading("Not checked", 16);
        AutomationProperties.SetLiveSetting(state, AutomationLiveSetting.Polite);
        var detail = Detail("");
        var history = Detail("");
        var settingsNote = Detail("");
        var row = new WrapPanel();
        var automatic = new Sw(automaticEnabled);
        Button check = null, cancel = null, install = null, download = null;

        Button Add(string caption, Action handler)
        {
            var button = LivingButton(caption, handler);
            button.Margin = new Thickness(0, 0, 8, 6);
            row.Children.Add(button);
            return button;
        }

        void SetState(string status, string message)
        {
            state.Text = IntegrationCaption(status) ?? status;
            detail.Text = message;
            download.Visibility = status is "verified" or "legacy" or "Checking integration…"
                ? Visibility.Collapsed : Visibility.Visible;
            install.Content = status is "repair" or "changes" ? "Repair Integration…" : "Open Integration Setup…";
        }

        void ShowHistory(bool current = false)
        {
            var label = IntegrationCaption(recordedState);
            history.Text = label != null && TryIntegrationTime(recordedTime, out var time)
                ? (current ? "Checked · " : "Last check · " + label + " · ") +
                    time.ToLocalTime().ToString("g", CultureInfo.CurrentCulture)
                : "";
            history.Visibility = history.Text.Length == 0 ? Visibility.Collapsed : Visibility.Visible;
        }

        void ShowCached(string stamp)
        {
            if (stamp != null && recordedStamp.Length != 0 && stamp != recordedStamp)
                SetState("changes", "The integration selection or Studio build changed. Select Check integration to verify it.");
            else if (history.Visibility == Visibility.Visible)
                SetState("Previous result", "Select Check integration to verify the current files.");
            else
                SetState("Not checked", "Select Check integration to verify the installed files.");
            if (stamp != null && stamp == recordedStamp && recordedState is "repair" or "missing")
                SetState(recordedState, "Check the current files or open the matching add-on for this Studio version.");
        }

        void CancelCheck()
        {
            if (running == null || running.IsCancellationRequested) return;
            cancel.IsEnabled = false;
            state.Text = "Cancelling integration check…";
            running.Cancel();
        }

        void CheckIntegration(bool automaticCheck)
        {
            if (running != null) return;
            automaticCheckRunning = automaticCheck;
            var scanStamp = IntegrationInputStamp();
            var source = running = new CancellationTokenSource();
            SetState("Checking integration…", "Verifying the selected integration files.");
            ShowHistory();
            check.IsEnabled = false;
            cancel.IsEnabled = true;
            cancel.Visibility = Visibility.Visible;
            var script = Path.Combine(projectRoot, "tools", "Get-CS16IntegrationStatus.ps1");
            RunLocalPlayCommand(Cs16LobbySession.PowerShell,
                "-NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -File " + Cs16LobbySession.Quote(script),
                TimeSpan.FromSeconds(18), result =>
                {
                    bool cancelled = source.IsCancellationRequested || result.ExitCode == -2;
                    source.Dispose();
                    running = null;
                    automaticCheckRunning = false;
                    check.IsEnabled = true;
                    cancel.Visibility = Visibility.Collapsed;
                    if (cancelled)
                    {
                        SetState("Check cancelled", "Select Check integration to start again.");
                        return;
                    }
                    if (result.ExitCode == -3)
                    {
                        SetState("Check timed out", result.FailureDetail);
                        return;
                    }
                    shownStamp = IntegrationInputStamp();
                    if (scanStamp != shownStamp)
                    {
                        ShowCached(shownStamp);
                        SetState("changes", "The selected integration changed during the check. Run it again.");
                        return;
                    }
                    var fields = result.Object();
                    var status = WidgetSettings.String(fields, "state");
                    var message = WidgetSettings.String(fields, "detail");
                    var timestamp = WidgetSettings.String(fields, "checked_utc");
                    if (IntegrationCaption(status) == null || !TryIntegrationTime(timestamp, out _))
                    {
                        SetState("unavailable", result.FailureDetail.Length == 0
                            ? "The integration check returned an invalid status. Try again and check access to the Studio files if it persists."
                            : result.FailureDetail);
                        return;
                    }
                    SetState(status, message);
                    recordedState = status;
                    recordedTime = timestamp;
                    recordedStamp = scanStamp ?? "";
                    ShowHistory(current: true);
                    var report = new Dictionary<string, object>
                    {
                        ["state"] = recordedState, ["checked_utc"] = recordedTime, ["input_stamp"] = recordedStamp
                    };
                    try { WidgetSettings.Save(report, report.Keys, IntegrationPreferences); }
                    catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException)
                    { settingsNote.Text = "This result could not be saved for the next Studio session."; }
                }, source.Token);
        }

        void OnVisible()
        {
            if (!localPlay.IsVisible || running != null) return;
            var stamp = IntegrationInputStamp();
            if (stamp != shownStamp)
            {
                shownStamp = stamp;
                ShowCached(stamp);
            }
            if (!automaticEnabled || attemptedAutomaticCheck || stamp == null ||
                (stamp == recordedStamp && recordedState != "unavailable")) return;
            attemptedAutomaticCheck = true;
            CheckIntegration(true);
        }

        check = Add("Check integration", () => CheckIntegration(false));
        cancel = Add("Cancel check", CancelCheck);
        cancel.Visibility = Visibility.Collapsed;
        download = Add("Download matching add-on", () =>
        {
            try { Process.Start(new ProcessStartInfo(IntegrationDownload(ReadCaptionStamp(Path.Combine(projectRoot, "VERSION.txt"))))
                { UseShellExecute = true }); }
            catch (Exception ex) when (ex is Win32Exception or InvalidOperationException or IOException or UnauthorizedAccessException)
            { settingsNote.Text = "Could not open the releases page. Check your default browser."; }
        });
        install = Add("Open Integration Setup…", () =>
        {
            const string setupName = IntegrationInstaller;
            var picker = new OpenFileDialog
            {
                Title = "Open the downloaded ReflexCore CS 1.6 Integration Setup",
                Filter = "ReflexCore Integration Setup|" + setupName,
                CheckFileExists = true
            };
            if (picker.ShowDialog(this) != true) return;
            if (!String.Equals(Path.GetFileName(picker.FileName), setupName, StringComparison.OrdinalIgnoreCase))
            {
                settingsNote.Text = "Choose the downloaded " + setupName + " file.";
                return;
            }
            try { Process.Start(new ProcessStartInfo(picker.FileName) { UseShellExecute = true }); }
            catch (Exception ex) when (ex is IOException || ex is Win32Exception ||
                ex is InvalidOperationException || ex is UnauthorizedAccessException)
            { settingsNote.Text = "Could not open Setup. Check access to the selected file and try again."; }
        });

        Space(panel, state, 4);
        Space(panel, detail, 4);
        Space(panel, history, 8);
        Space(panel, row, 8);
        AddSwitch(panel, "Automatically check integration", automatic, value =>
        {
            var preference = new Dictionary<string, object> { ["automatic"] = value };
            try { WidgetSettings.Save(preference, preference.Keys, IntegrationPreferences); }
            catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException)
            {
                automatic.Put(automaticEnabled);
                settingsNote.Text = "Could not save this preference. Check access to Studio settings and try again.";
                return;
            }
            automaticEnabled = value;
            settingsNote.Text = "";
            if (!automaticEnabled && automaticCheckRunning) CancelCheck();
            else OnVisible();
        });
        Space(panel, Detail("When enabled, Studio can audit once per session on this page if the selection or build changed, or a previous result is unavailable. Server startup checks run separately."), 4);
        Space(panel, settingsNote, 4);
        ShowHistory();
        ShowCached(shownStamp);
        localPlay.Loaded += (_, _) => OnVisible();
        localPlay.IsVisibleChanged += (_, _) => OnVisible();
        Closed += (_, _) => running?.Cancel();
        var advanced = new Expander
        {
            Header = Heading("Integration & Setup", 15),
            Content = panel,
            Margin = new Thickness(12),
            IsExpanded = recordedState is "missing" or "repair"
        };
        AutomationProperties.SetName(advanced, "Integration & Setup");
        return advanced;
    }

    static string IntegrationCaption(string state) => state switch
    {
        "verified" => "Verified",
        "legacy" => "Prepared local server",
        "changes" => "Changes detected",
        "repair" => "Needs repair",
        "missing" => "Missing",
        "unavailable" => "Unavailable",
        _ => null
    };

    static bool TryIntegrationTime(string value, out DateTimeOffset time) =>
        DateTimeOffset.TryParse(value, CultureInfo.InvariantCulture, DateTimeStyles.None, out time) &&
        time <= DateTimeOffset.UtcNow.AddMinutes(1);

    string IntegrationInputStamp()
    {
        var stamp = new StringBuilder(projectRoot);
        // These are change hints for the optional audit. Server admission verifies its own inputs.
        foreach (var relative in new[] { "VERSION.txt", "SOURCE-REVISION.txt",
            "data/settings/cs16-integration.json", "data/settings/cs16-lobby-build.json" })
        {
            var file = new FileInfo(Path.Combine(projectRoot, relative));
            stamp.Append('|');
            try
            {
                stamp.Append(file.Length.ToString(CultureInfo.InvariantCulture)).Append(':')
                    .Append(file.LastWriteTimeUtc.Ticks.ToString(CultureInfo.InvariantCulture));
            }
            catch (FileNotFoundException) { stamp.Append('-'); }
            catch (DirectoryNotFoundException) { stamp.Append('-'); }
            catch (IOException) { return null; }
            catch (UnauthorizedAccessException) { return null; }
        }
        using var sha = SHA256.Create();
        return Convert.ToBase64String(sha.ComputeHash(Encoding.UTF8.GetBytes(stamp.ToString())));
    }
}
