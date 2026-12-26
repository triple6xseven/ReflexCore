using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Data;
using System.Windows.Media;
using Microsoft.Win32;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    const int LogsPage = 11;
    const string LoggingSettings = "studio-logging.json";
    const string LoggingSetting = "enabled";
    readonly OperationalLog logs = new();
    readonly DockPanel logsWorkspace = new() { Margin = new Thickness(22, 6, 22, 20) };
    readonly ObservableCollection<LogEntry> logRows = new();
    readonly ListBox logList = new() { SelectionMode = SelectionMode.Extended };
    readonly TextBlock logCount = new(), logFeedback = new();
    readonly ComboBox logComponent = new(), logSeverity = new();
    readonly TextBox logSearch = new() { MaxLength = 128, MinWidth = 160 };
    LogEntry[] displayedLog = Array.Empty<LogEntry>();
    long displayedLogVersion = -1, clearedLogThrough;
    bool logPaused, logAutoScroll = true;
    string observedTray, trayIssueAt, trayDelayAt;
    bool trayWaiting;

    // Only the matching live Tray can supply a report. A quick interruption
    // may already be over by the time Studio reads its next status.
    public void ObserveTrayReport(string owner, string issue, string last, string lastAt, string delayAt)
    {
        if (owner != observedTray)
        {
            observedTray = owner;
            trayIssueAt = trayDelayAt = null;
            trayWaiting = false;
        }
        if (trayDelayAt != delayAt && !string.IsNullOrEmpty(delayAt))
        {
            trayDelayAt = delayAt;
            logs.Record(OperationalEvent.TrayStatusRetried);
        }
        if (trayIssueAt != lastAt && !string.IsNullOrEmpty(lastAt))
        {
            trayIssueAt = lastAt;
            switch (last)
            {
                case "queue": logs.Record(OperationalEvent.TrayQueueDelayed); trayWaiting = true; break;
                case "activity": logs.Record(OperationalEvent.TrayActivityDelayed); trayWaiting = true; break;
                case "shutdown": logs.Record(OperationalEvent.TrayShutdownDelayed); trayWaiting = true; break;
            }
        }
        if (trayWaiting && issue == "none")
        {
            trayWaiting = false;
            logs.Record(OperationalEvent.TrayRecovered);
        }
    }

    void LoadOperationalLog()
    {
        logs.Enabled = WidgetSettings.Bool(WidgetSettings.Read(Path.Combine(WidgetSettings.Folder, LoggingSettings)),
            LoggingSetting, true);
        LoadActivityBridge();
        csLobby.Log = logs;
        logs.Record(OperationalEvent.StudioStarted);
    }

    void BuildLogsWorkspace()
    {
        var controls = new StackPanel();
        var actions = new WrapPanel();
        var enable = new Sw(logs.Enabled) { Content = "Enable logging" };
        AutomationProperties.SetName(enable, "Enable logging");
        enable.Changed += value =>
        {
            try
            {
                WidgetSettings.Save(new Dictionary<string, object> { [LoggingSetting] = value },
                    new[] { LoggingSetting }, LoggingSettings);
                logs.Enabled = value;
                ChangeActivitySharing();
                logFeedback.Text = value ? "Logging enabled." : "Logging disabled.";
            }
            catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException)
            {
                enable.Put(logs.Enabled);
                logFeedback.Text = "Could not save logging preference.";
            }
        };
        var autoScroll = new Sw(true) { Content = "Auto-scroll" };
        AutomationProperties.SetName(autoScroll, "Auto-scroll");
        autoScroll.Changed += value => { logAutoScroll = value; ScrollToLatestLog(); };
        var pause = new Sw(false) { Content = "Pause display" };
        AutomationProperties.SetName(pause, "Pause display");
        pause.Changed += value =>
        {
            logPaused = value;
            if (!value) RefreshLogs();
            logFeedback.Text = value ? "Display paused. Collection follows your logging setting." : "";
        };

        void AddAction(Control item)
        {
            item.Margin = new Thickness(0, 0, 8, 6);
            actions.Children.Add(item);
        }

        AddAction(enable);
        AddAction(pause);
        AddAction(autoScroll);
        AddAction(LivingButton("Clear view", () =>
        {
            clearedLogThrough = logs.Version;
            FilterLogs();
            logFeedback.Text = "View cleared. Retained entries are still available to Copy all and Save log.";
        }));
        AddAction(LivingButton("Copy selected", () => CopyLogEntries(logList.SelectedItems.Cast<LogEntry>().OrderBy(entry => entry.Id))));
        AddAction(LivingButton("Copy all", () => CopyLogEntries(logs.Snapshot())));
        AddAction(LivingButton("Save log…", SaveOperationalLog));
        AddAction(BuildActivityToggle());
        controls.Children.Add(actions);

        var filters = new WrapPanel();
        void AddFilter(ComboBox selector, string caption, string[] options)
        {
            selector.ItemsSource = options;
            selector.SelectedIndex = 0;
            selector.SelectionChanged += (_, _) => FilterLogs();
            AutomationProperties.SetName(selector, caption);
            filters.Children.Add(new StackPanel { Margin = new Thickness(0, 0, 12, 8),
                Children = { Detail(caption, 12), selector } });
        }
        AddFilter(logComponent, "Component", new[] { "All components", "Studio", "Tray", "CS 1.6", "ReflexVision", "ReflexReplay", "Chrome", "Media Hunter", "Delta", "Batch", "Shelf" });
        AddFilter(logSeverity, "Severity", new[] { "All severities", "DEBUG", "INFO", "WARN", "ERROR", "FATAL" });
        logSearch.SetResourceReference(StyleProperty, "LivingInput");
        AutomationProperties.SetName(logSearch, "Search logs");
        logSearch.TextChanged += (_, _) => FilterLogs();
        filters.Children.Add(new StackPanel { Margin = new Thickness(0, 0, 12, 8),
            Children = { Detail("Search logs", 12), logSearch } });
        controls.Children.Add(filters);
        logCount.SetResourceReference(TextBlock.ForegroundProperty, "Sub");
        logFeedback.SetResourceReference(TextBlock.ForegroundProperty, "Sub");
        AutomationProperties.SetLiveSetting(logFeedback, AutomationLiveSetting.Polite);
        controls.Children.Add(logCount);
        controls.Children.Add(logFeedback);
        DockPanel.SetDock(controls, Dock.Top);
        logsWorkspace.Children.Add(controls);

        logList.Margin = new Thickness(0, 8, 0, 0);
        AutomationProperties.SetName(logList, "Log entries");
        logList.SetResourceReference(StyleProperty, "LivingQueueList");
        logList.ItemsSource = logRows;
        var text = new FrameworkElementFactory(typeof(TextBlock), "LogLine");
        text.SetBinding(TextBlock.TextProperty, new Binding(nameof(LogEntry.Line)));
        text.SetValue(TextBlock.FontFamilyProperty, new FontFamily("Consolas"));
        text.SetValue(TextBlock.TextWrappingProperty, TextWrapping.Wrap);
        text.SetResourceReference(TextBlock.ForegroundProperty, "Text");
        var template = new DataTemplate { VisualTree = text };
        foreach (var severity in new[] { "ERROR", "FATAL" })
        {
            var emphasis = new DataTrigger { Binding = new Binding(nameof(LogEntry.Severity)), Value = severity };
            emphasis.Setters.Add(new Setter(TextBlock.FontWeightProperty, FontWeights.Bold, "LogLine"));
            emphasis.Setters.Add(new Setter(TextBlock.ForegroundProperty, new DynamicResourceExtension("Accent2"), "LogLine"));
            template.Triggers.Add(emphasis);
        }
        logList.ItemTemplate = template;
        logsWorkspace.Children.Add(logList);
        RefreshLogs();
    }

    void RefreshLogs()
    {
        if (logPaused || displayedLogVersion == logs.Version) return;
        displayedLogVersion = logs.Version;
        displayedLog = logs.Snapshot();
        FilterLogs();
    }

    void FilterLogs()
    {
        string component = logComponent.SelectedItem as string ?? "All components";
        string severity = logSeverity.SelectedItem as string ?? "All severities";
        string query = logSearch.Text.Trim();
        var entries = displayedLog.Where(entry => entry.Id > clearedLogThrough &&
            (component == "All components" || entry.Component == component) &&
            (severity == "All severities" || entry.Severity == severity) &&
            entry.Line.IndexOf(query, StringComparison.OrdinalIgnoreCase) >= 0).ToArray();
        // Entries are ordered by sequence. Keep matching rows attached so
        // new events do not reset selection or the viewport.
        int index = 0;
        foreach (var entry in entries)
        {
            while (index < logRows.Count && logRows[index].Id < entry.Id) logRows.RemoveAt(index);
            if (index == logRows.Count || logRows[index].Id != entry.Id) logRows.Insert(index, entry);
            index++;
        }
        while (logRows.Count > index) logRows.RemoveAt(logRows.Count - 1);
        logCount.Text = entries.Length + " shown · " + displayedLog.Length + " retained" +
            (logs.Dropped > 0 ? " · " + logs.Dropped + " older entries dropped" : "");
        ScrollToLatestLog();
    }

    void ScrollToLatestLog()
    {
        if (logAutoScroll && logList.Items.Count > 0) logList.ScrollIntoView(logList.Items[logList.Items.Count - 1]);
    }

    void CopyLogEntries(IEnumerable<LogEntry> entries)
    {
        string text = OperationalLog.Format(entries);
        if (text.Length == 0) { logFeedback.Text = "No log entries to copy."; return; }
        try { Clipboard.SetText(text); logFeedback.Text = "Copied."; }
        catch (ExternalException) { logFeedback.Text = "Clipboard busy. Try again."; }
    }

    void SaveOperationalLog()
    {
        string text = OperationalLog.Format(logs.Snapshot());
        if (text.Length == 0) { logFeedback.Text = "No log entries to save."; return; }
        var picker = new SaveFileDialog { Filter = "Log file (*.log)|*.log|Text file (*.txt)|*.txt",
            DefaultExt = ".log", FileName = "reflexcore.log", AddExtension = true };
        if (picker.ShowDialog(this) != true) return;
        try { File.WriteAllText(picker.FileName, text + Environment.NewLine, new UTF8Encoding(false)); logFeedback.Text = "Log saved."; }
        catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException)
        { logFeedback.Text = "Could not save the log. Choose another location."; }
    }
}
