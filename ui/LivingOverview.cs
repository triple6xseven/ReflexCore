using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    readonly ScrollViewer overview = new(), agentWorkspace = new();
    readonly TextBlock overviewState = new(), queueCounts = new(), liveActivity = new(), previewEvidence = new();
    readonly List<TextBlock> recentTask = new(), recentStatus = new();
    readonly List<FrameworkElement> activeWindowButtons = new();
    readonly List<ToggleButton> backgroundSwitches = new();
    StudioQueueRow[] latest = Array.Empty<StudioQueueRow>();
    string snapshotSignature, lastTone;
    static readonly (string Label, string Command, string Hint)[] workflows =
    {
        ("Run Agent Demo", "demo", "Execute the owned UI Automation fixture."),
        ("Verify a Handoff Folder", "handoff", "Check files against a local checklist."),
        ("Rename Extensions", "rename", "Review a batch rename before applying it."),
        ("Notepad · Create File", "notepad", "Use the owned foreground editor."),
        ("Compose Text", "compose", "Configure a verified one- or two-copy workflow.")
    };

    FrameworkElement Composer()
    {
        var content = new StackPanel { Margin = new Thickness(16) };
        content.Children.Add(Heading("Ask Reflex", 17));
        Space(content, Detail("Check files or preview extension changes. English or Russian."), 4);
        var line = new DockPanel();
        var input = new TextBox { MaxLength = 8192, MinHeight = 39 };
        AutomationProperties.SetName(input, "Ask Reflex");
        input.SetResourceReference(StyleProperty, "LivingInput");
        var run = LivingButton("Preview task", () => Dispatch(() => actions?.Preview?.Invoke(input.Text.Trim())), true);
        run.IsEnabled = false;
        input.TextChanged += (_, _) => run.IsEnabled = !String.IsNullOrWhiteSpace(input.Text) && actions?.Preview != null;
        input.KeyDown += (_, e) =>
        {
            if (e.Key != Key.Enter || !run.IsEnabled) return;
            e.Handled = true;
            Dispatch(() => actions.Preview(input.Text.Trim()));
        };
        DockPanel.SetDock(run, Dock.Right);
        run.Margin = new Thickness(10,0,0,0);
        line.Children.Add(run);
        line.Children.Add(input);
        Space(content, line, 12);
        var sample = LivingButton("Try: Check README.md", () => { input.Text = "Check README.md."; input.Focus(); input.CaretIndex = input.Text.Length; });
        sample.HorizontalAlignment = HorizontalAlignment.Left;
        Space(content, sample, 10);
        return LivingCard(content);
    }

    FrameworkElement Workflows(string title, bool expanded = false)
    {
        var content = new StackPanel { Margin = new Thickness(16) };
        content.Children.Add(Heading(title, 17));
        var buttons = new WrapPanel();
        string[] icons = { "\uE768", "\uE8B7", "\uE8AC", "\uE7C3", "\uE70F" };
        int iconIndex = 0;
        foreach (var action in workflows)
        {
            string command = action.Command;
            var button = LivingButton(action.Label, () => RunWorkflow(command));
            button.ToolTip = action.Hint;
            if (expanded)
            {
                var card = new StackPanel { Width=177, MinHeight=83, Margin=new Thickness(1,3,1,3) };
                var icon = Label(icons[iconIndex],18,"Accent");
                icon.FontFamily=new FontFamily("Segoe MDL2 Assets");
                card.Children.Add(icon);
                Space(card,Heading(action.Label,13),8);
                Space(card,Detail(action.Hint,11),5);
                button.Content=card;
                button.HorizontalContentAlignment=HorizontalAlignment.Left;
            }
            iconIndex++;
            button.Margin = new Thickness(0,0,7,7);
            buttons.Children.Add(button);
            if (command == "notepad") activeWindowButtons.Add(button);
        }
        Space(content, buttons, 10);
        return LivingCard(content);
    }

    void BuildOverview()
    {
        var page = new StackPanel { Margin = new Thickness(22,6,22,22) };
        var hero = new Grid { MinHeight = 173 };
        var atmosphere = living.Waves(.52);
        atmosphere.VerticalAlignment = VerticalAlignment.Bottom;
        atmosphere.Height = 100;
        hero.Children.Add(atmosphere);
        var lead = new Grid { Margin = new Thickness(9,7,20,7) };
        lead.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(248) });
        lead.ColumnDefinitions.Add(new ColumnDefinition());
        var emblem = living.Emblem();
        var mark = new TextBlock
        {
            Text = "R", FontSize = 56, FontStyle = FontStyles.Italic, FontWeight = FontWeights.Black,
            HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center
        };
        mark.SetResourceReference(TextBlock.ForegroundProperty, "Accent");
        emblem.Children.Add(mark);
        lead.Children.Add(emblem);
        var headline = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(10,0,0,0) };
        headline.Children.Add(Heading("Local execution", 30));
        overviewState.FontSize = 17;
        overviewState.FontWeight = FontWeights.SemiBold;
        overviewState.SetResourceReference(TextBlock.ForegroundProperty, "LivingStateText");
        Space(headline, overviewState, 8);
        liveActivity.TextWrapping = TextWrapping.Wrap;
        liveActivity.SetResourceReference(TextBlock.ForegroundProperty, "Sub");
        Space(headline, liveActivity, 6);
        Grid.SetColumn(headline,1);
        lead.Children.Add(headline);
        hero.Children.Add(lead);
        page.Children.Add(LivingCard(hero));
        Space(page, Composer(), 13);
        Space(page, Workflows("Quick actions"), 13);

        var bottom = new Grid();
        bottom.ColumnDefinitions.Add(new ColumnDefinition());
        bottom.ColumnDefinitions.Add(new ColumnDefinition());
        var evidence = new StackPanel { Margin = new Thickness(16) };
        evidence.Children.Add(Heading("Verification", 17));
        previewEvidence.TextWrapping = TextWrapping.Wrap;
        previewEvidence.SetResourceReference(TextBlock.ForegroundProperty, "Sub");
        Space(evidence, previewEvidence, 9);
        var queue = new StackPanel { Margin = new Thickness(16) };
        var header = new DockPanel();
        var link = LivingButton("Open queue", () => SelectPage(QueuePage));
        DockPanel.SetDock(link, Dock.Right);
        header.Children.Add(link);
        header.Children.Add(Heading("Recent activity", 17));
        queue.Children.Add(header);
        queueCounts.SetResourceReference(TextBlock.ForegroundProperty,"Sub");
        Space(queue, queueCounts, 4);
        for (int i = 0; i < 3; i++)
        {
            var row = new DockPanel();
            var status = Detail("", 11); status.Margin = new Thickness(8,0,0,0);
            var task = Label("", 12); task.TextTrimming = TextTrimming.CharacterEllipsis;
            DockPanel.SetDock(status, Dock.Right);
            row.Children.Add(status); row.Children.Add(task);
            recentTask.Add(task); recentStatus.Add(status);
            Space(queue, row, 8);
        }
        var left = LivingCard(evidence); left.Margin = new Thickness(0,0,7,0);
        var right = LivingCard(queue); right.Margin = new Thickness(7,0,0,0);
        Grid.SetColumn(right,1);
        bottom.Children.Add(left);
        bottom.Children.Add(right);
        Space(page, bottom, 13);
        ConfigureScroll(overview,page);
        ApplyLivingPalette(current);
    }

    void BuildAgentWorkspace()
    {
        var page = new StackPanel { Margin = new Thickness(22,6,22,22) };
        var options = new DockPanel { Margin = new Thickness(16) };
        var useBackground = new ToggleButton { Content = "Background", MinHeight=34, Padding=new Thickness(10,5,10,5) };
        useBackground.SetResourceReference(StyleProperty,"LivingToggle");
        useBackground.IsChecked = actions?.Background?.Invoke() == true;
        useBackground.Click += (_, _) =>
        {
            Dispatch(() => actions?.SetBackground?.Invoke(useBackground.IsChecked == true));
            UpdateBackgroundChoices();
        };
        backgroundSwitches.Add(useBackground);
        DockPanel.SetDock(useBackground, Dock.Right);
        options.Children.Add(useBackground);
        var mode = new StackPanel();
        mode.Children.Add(Heading("Execution mode", 16));
        Space(mode, Detail("Background keeps input free for supported folder and UI Automation tasks."), 4);
        options.Children.Add(mode);
        page.Children.Add(LivingCard(options));
        Space(page, Composer(), 13);
        Space(page, Workflows("Workflow library", true), 13);
        var tools = new WrapPanel();
        var model = LivingButton("Notepad · Check with Model", () => RunWorkflow("visual"));
        activeWindowButtons.Add(model);
        tools.Children.Add(model);
        var skills = LivingButton("Skill Library", () => RunWorkflow("skills"));
        skills.Margin = new Thickness(9,0,0,0);
        tools.Children.Add(skills);
        var queue = LivingButton("Queue & History", () => SelectPage(QueuePage), true);
        queue.Margin = new Thickness(9,0,0,0);
        tools.Children.Add(queue);
        Space(page, tools, 13);
        ConfigureScroll(agentWorkspace,page);
    }

    void UpdateBackgroundChoices()
    {
        bool background = actions?.Background?.Invoke() == true;
        foreach (var toggle in backgroundSwitches) toggle.IsChecked = background;
        foreach (var button in activeWindowButtons) button.IsEnabled = !background;
    }

    void RefreshLiving()
    {
        if (active != OverviewPage && active != QueuePage && active != 0) return;
        UpdateBackgroundChoices();
        try { latest = actions?.Snapshot?.Invoke() ?? Array.Empty<StudioQueueRow>(); }
        catch (System.IO.IOException) { ReportQueueUnavailable(); return; }
        catch (UnauthorizedAccessException) { ReportQueueUnavailable(); return; }
        string signature = String.Join("|", latest.Select(row => row.Id + "/" + row.Status + "/" + row.Verification + "/" + row.Progress + "/" + row.Evidence));
        if (signature != snapshotSignature)
        {
            snapshotSignature = signature;
            if (queueWorkspace.Children.Count != 0) FilterQueue();
        }
        if (overview.Content == null) return;

        var currentTask = latest.FirstOrDefault(row => row.State == "running" || row.State == "stopping");
        var pending = latest.Count(row => row.State == "pending");
        var approvals = latest.Count(row => row.Status == "Awaiting approval");
        string state = currentTask?.Status ?? (approvals > 0 ? "Awaiting approval" : pending > 0 ? "Queued" : "Idle");
        if (readStage() == "HUMAN OVERRIDE") state = "Paused by human input";
        overviewState.Text = state;
        liveActivity.Text = currentTask == null ? "Choose a workflow or preview a supported request." :
            currentTask.Task + (String.IsNullOrEmpty(currentTask.Progress) ? "" : "\n" + currentTask.Progress);
        queueCounts.Text = pending + " pending · " + approvals + " awaiting approval";
        var terminal = latest.FirstOrDefault(row => row.State != "pending" && row.State != "running" && row.State != "stopping");
        previewEvidence.Text = terminal == null ? "Verified results appear here after an independent check." :
            terminal.Task + " · " + terminal.Status + "\n" + terminal.Evidence;
        for (int i = 0; i < recentTask.Count; i++)
        {
            var row = i < latest.Length ? latest[i] : null;
            recentTask[i].Text = row?.Task ?? (i == 0 ? "No jobs yet" : "");
            recentStatus[i].Text = row?.Status ?? "";
        }

        string tone = currentTask?.State == "stopping" ? "stopping" : state == "Awaiting approval" ? "approval" :
            state == "Paused by human input" ? "paused" : currentTask != null ? "running" : "idle";
        if (tone == lastTone || SystemParameters.HighContrast) return;
        lastTone = tone;
        var color = tone == "approval" ? Col("#F2CC80") : tone == "stopping" ? Col("#F49A9B") :
            tone == "paused" ? Col("#B6A5FF") : tone == "running" ? Col(current.Accent2) : Col(current.Accent);
        Resources["LivingHalo"] = Halo(color);
        Resources["LivingStateText"] = Fill(color);
    }

    void ReportQueueUnavailable()
    {
        latest = Array.Empty<StudioQueueRow>();
        snapshotSignature = null;
        if (queueWorkspace.Children.Count != 0) FilterQueue();
        queueNotice.Text = "Local queue unavailable.";
        overviewState.Text = "Queue unavailable";
        liveActivity.Text = "";
        previewEvidence.Text = "Evidence temporarily unavailable.";
        queueCounts.Text = "";
        foreach (var text in recentTask.Concat(recentStatus)) text.Text = "";
    }
}
