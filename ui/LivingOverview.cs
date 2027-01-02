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
    FrameworkElement handoffPanel;
    string previousReceipt;
    bool receiptBaseline;
    readonly TextBlock overviewState = new(), queueCounts = new(), liveActivity = new(), previewEvidence = new();
    readonly List<TextBlock> recentTask = new(), recentStatus = new();
    readonly List<FrameworkElement> activeWindowButtons = new();
    readonly List<Sw> backgroundSwitches = new();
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

    FrameworkElement Composer(bool compact=false)
    {
        var content = new StackPanel { Margin = new Thickness(13) };
        if(!compact)
        {
            content.Children.Add(SectionTitle("Task composer","\uE945"));
            Space(content, Detail("Find indexed files, check folders or preview a Shelf WebP as PNG. English or Russian."), 4);
        }
        var line = new DockPanel();
        var pasteHint = Detail("");
        pasteHint.Visibility = Visibility.Collapsed;
        AutomationProperties.SetLiveSetting(pasteHint, AutomationLiveSetting.Polite);
        AutomationProperties.SetName(pasteHint, "Task input guidance");
        var input = new TextBox {
            MaxLength = 8192, MinHeight = 39, MaxHeight = 110, TextWrapping = TextWrapping.Wrap,
            AcceptsReturn = true, VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
            ToolTip = "Enter to preview. Drop a saved Replay .txt task here or paste its text. Shift+Enter for another line. Ctrl+Z restores the previous draft."
        };
        AutomationProperties.SetName(input, "Ask Reflex");
        input.SetResourceReference(StyleProperty, "LivingInput");
        AttachReplayDrop(input, paths =>
        {
            if (paths.Length != 1 || replay == null) throw new InvalidOperationException();
            replay.ReviewTask(ReplayTaskFile.Read(paths[0]), paths[0]);
            pasteHint.Visibility = Visibility.Collapsed;
        }, () =>
        {
            pasteHint.Text = "Drop one local .txt task saved by ReflexReplay.";
            pasteHint.Visibility = Visibility.Visible;
        });
        Func<string, bool> indexedSearch = null;
        Action checkFolder = null;
        void Preview()
        {
            string brief = input.Text.Trim();
            if (IsStrategyGamesRequest(brief))
            {
                SelectPage(GameXPage);
                return;
            }
            if (RedirectChromeCode(brief)) return;
            if (replay != null && replay.OpenRequest(brief)) return;
            if (indexedSearch?.Invoke(brief) == true) return;
            if (checkFolder != null) checkFolder();
            else Dispatch(() => actions?.Preview?.Invoke(brief));
        }
        bool RedirectChromeCode(string text)
        {
            string guidance = ChromeCodeGuidance(text);
            if (guidance == null) return false;
            pasteHint.Text = guidance;
            pasteHint.Visibility = Visibility.Visible;
            return true;
        }
        DataObject.AddPastingHandler(input, (_, e) =>
        {
            // Inspect only an explicit paste into this box. Never poll the desktop clipboard.
            try
            {
                if (e.SourceDataObject.GetData(DataFormats.UnicodeText, true) is string text)
                {
                    if (RedirectChromeCode(text)) e.CancelCommand();
                    else if (text.Length > input.MaxLength - input.Text.Length + input.SelectionLength)
                    {
                        e.CancelCommand();
                        pasteHint.Text = "Too long for a task. Paste up to 8,192 characters.";
                        pasteHint.Visibility = Visibility.Visible;
                    }
                }
            }
            catch (System.Runtime.InteropServices.ExternalException)
            {
                e.CancelCommand();
                pasteHint.Text = "Clipboard busy. Try Paste again.";
                pasteHint.Visibility = Visibility.Visible;
            }
        });
        var run = LivingButton("Preview task", Preview, true);
        if(compact)
        {
            run.Content="▶  Preview";
            run.ToolTip="Review a supported request before submitting it";
            AutomationProperties.SetName(run,"Preview task");
            run.MinWidth=112;
        }
        run.IsEnabled = false;
        input.TextChanged += (_, _) =>
        {
            pasteHint.Visibility = Visibility.Collapsed;
            bool secret = RedirectChromeCode(input.Text);
            run.IsEnabled = !secret && !String.IsNullOrWhiteSpace(input.Text) &&
                (actions?.Preview != null || indexedSearch != null || IsStrategyGamesRequest(input.Text) ||
                    replay?.CanPreview(input.Text) == true);
        };
        input.PreviewKeyDown += (_, e) =>
        {
            if (e.Key != Key.Enter || Keyboard.Modifiers.HasFlag(ModifierKeys.Shift)) return;
            e.Handled = true;
            if (run.IsEnabled) Preview();
        };
        DockPanel.SetDock(run, Dock.Right);
        run.Margin = new Thickness(10,0,0,0);
        line.Children.Add(run);
        var paste = LivingButton("Paste", () =>
        {
            input.Focus();
            try
            {
                if (Clipboard.ContainsText()) input.Paste();
                else
                {
                    pasteHint.Text = "Copy a task description first.";
                    pasteHint.Visibility = Visibility.Visible;
                }
            }
            catch (System.Runtime.InteropServices.ExternalException)
            {
                pasteHint.Text = "Clipboard busy. Try Paste again.";
                pasteHint.Visibility = Visibility.Visible;
            }
        });
        paste.ToolTip = "Paste a task description (Ctrl+V)";
        paste.Margin = new Thickness(8, 0, 0, 0);
        AutomationProperties.SetName(paste, "Paste task");
        DockPanel.SetDock(paste, Dock.Right);
        line.Children.Add(paste);
        var editor=new Grid();
        editor.Children.Add(input);
        var placeholder=Detail("Describe a supported task…",13);
        placeholder.Margin=new Thickness(13,0,13,0);
        placeholder.IsHitTestVisible=false;
        editor.Children.Add(placeholder);
        input.TextChanged+=(_,_)=>placeholder.Visibility=input.Text.Length==0?Visibility.Visible:Visibility.Collapsed;
        line.Children.Add(editor);
        Space(content, line, compact?0:12);
        Space(content, pasteHint, 4);
        var samples = new WrapPanel();
        void Example(string label, string task)
        {
            var button = LivingButton(label, () =>
            {
                // Use a single undoable edit so trying a preset preserves the draft.
                input.Focus();
                input.SelectAll();
                input.SelectedText = task;
                input.CaretIndex = input.Text.Length;
                if (run.IsEnabled) Preview();
            });
            button.ToolTip = "Preview this example. Ctrl+Z in the task box restores your draft.";
            button.Margin = new Thickness(0, 0, 8, 3);
            samples.Children.Add(button);
        }
        Example("Try: Check README.md", "Check README.md.");
        if (compact && actions != null)
        {
            overviewChrome = CreateChromeEntry(true);
            samples.Children.Add(overviewChrome);
        }
        if (!compact && actions?.Preview != null)
        {
            Example("Try: Find largest files", "Find largest files");
            Example("Try: Preview WebP → PNG", "Preview this Shelf WebP as PNG");
        }
        if (actions != null)
        {
            var replayButton = LivingButton("ReflexReplay", ShowReplay);
            replayButton.ToolTip = "Ask for files, photos or a cache check here. ReflexReplay also records and verifies actions in one window.";
            replayButton.Margin = new Thickness(8, 0, 0, 3);
            samples.Children.Add(replayButton);
        }
        Space(content, samples, 10);
        if(!compact)
        {
            checkFolder = AddDirectFolderCheck(content, input);
            indexedSearch = AddAgentIndexedSearch(content, input);
            AddLimitNote(content);
            AddBrowserSummary(content);
            AddReflexBatch(content);
            AddChromeHeadingSkill(content);
            AddFolderInspection(content,input);
        }
        return LivingCard(content);
    }

    FrameworkElement Workflows(string title, bool expanded = false, bool list = false)
    {
        var content = new StackPanel { Margin = new Thickness(13) };
        content.Children.Add(Heading(title, 17));
        Panel buttons = list ? new StackPanel() : new UniformGrid { Columns=expanded?4:5 };
        if (buttons is UniformGrid cards)
            cards.SizeChanged+=(_,e) => cards.Columns=expanded?(e.NewSize.Width>=560?4:2):
                e.NewSize.Width>=740?5:e.NewSize.Width>=500?3:2;
        string[] icons = { "\uE768", "\uE8B7", "\uE8AC", "\uE7C3", "\uE70F" };
        int iconIndex = 0;
        foreach (var action in workflows)
        {
            string command = action.Command;
            if (expanded && command=="demo") { iconIndex++; continue; }
            var button = LivingButton(action.Label, () =>
            {
                if(command!="handoff"){RunWorkflow(command);return;}
                SelectPage(0);
                handoffPanel?.BringIntoView();
            });
            if(!expanded && !list && command=="demo")button.SetResourceReference(StyleProperty,"LivingFeatured");
            button.ToolTip = action.Hint;
            if (expanded)
            {
                var card = new StackPanel { MinHeight=69, Margin=new Thickness(1,3,1,3) };
                var icon = Label(icons[iconIndex],18,"Accent");
                icon.FontFamily=new FontFamily("Segoe MDL2 Assets");
                card.Children.Add(icon);
                var caption=Heading(action.Label,13); caption.TextWrapping=TextWrapping.Wrap;
                Space(card,caption,8);
                Space(card,Detail(action.Hint,11),5);
                button.Content=card;
                button.HorizontalContentAlignment=HorizontalAlignment.Left;
            }
            if(list)
            {
                var item=new StackPanel();
                var caption=Heading(action.Label,12);
                caption.TextWrapping=TextWrapping.Wrap;
                item.Children.Add(caption);
                Space(item,Detail(action.Hint,11),4);
                button.Content=item;
                button.HorizontalContentAlignment=HorizontalAlignment.Left;
            }
            else if(!expanded)
            {
                var inline=new DockPanel();
                var icon=Glyph(icons[iconIndex],20);
                icon.Margin=new Thickness(0,0,8,0);
                inline.Children.Add(icon);
                var text = new StackPanel { VerticalAlignment=VerticalAlignment.Center };
                var name=Label(action.Label,13);
                name.TextWrapping=TextWrapping.Wrap;
                text.Children.Add(name);
                Space(text, Detail(command switch {
                    "demo" => "Run a verified task",
                    "handoff" => "Check a folder",
                    "rename" => "Review a batch",
                    "notepad" => "Use the editor",
                    _ => "Prepare a draft"
                }, 11), 3);
                inline.Children.Add(text);
                button.MinHeight=59;
                button.Padding=new Thickness(10,8,10,8);
                button.HorizontalContentAlignment=HorizontalAlignment.Left;
                button.Content=inline;
            }
            iconIndex++;
            button.Margin = new Thickness(0,0,7,7);
            buttons.Children.Add(button);
            if (command == "notepad") activeWindowButtons.Add(button);
        }
        Space(content, buttons, 10);
        return LivingCard(content);
    }

    TextBlock activeTaskCount, pendingTaskCount, retainedReceiptCount, observedTask, observedStage;
    readonly List<Border> executionSteps = new();
    readonly List<DockPanel> activityRows = new();

    StackPanel StatusPanel(string heading, string icon)
    {
        var stack = new StackPanel { Margin=new Thickness(14) };
        stack.Children.Add(SectionTitle(heading,icon));
        stack.Children.Add(Divider());
        return stack;
    }

    FrameworkElement ActivityPanel(string heading, bool counts)
    {
        var activity = StatusPanel(heading,"\uE823");
        if (counts)
        {
            queueCounts.SetResourceReference(TextBlock.ForegroundProperty,"Sub");
            activity.Children.Add(queueCounts);
        }
        for (int i=0;i<4;i++)
        {
            var row = new DockPanel { MinHeight=32 };
            var dot = Glyph("\uE91F",11);
            dot.Margin=new Thickness(0,0,7,0);
            row.Children.Add(dot);
            var status = Label("",11,"Accent2");
            status.Margin = new Thickness(8,0,0,0);
            var task = Label("",12);
            task.TextTrimming = TextTrimming.CharacterEllipsis;
            DockPanel.SetDock(status,Dock.Right);
            row.Children.Add(status);
            row.Children.Add(task);
            recentTask.Add(task);
            recentStatus.Add(status);
            activityRows.Add(row);
            Space(activity,row,3);
        }
        Space(activity,LivingButton("View history  →", () => SelectPage(QueuePage)),12);
        return AtmosphereCard(activity,.58);
    }

    void BuildOverview()
    {
        var page = new StackPanel { Margin = new Thickness(13,10,15,12) };
        var main = new StackPanel();
        var hero = new Grid { Height=201,ClipToBounds=true };
        var atmosphere = living.Waves(.32);
        atmosphere.VerticalAlignment = VerticalAlignment.Bottom;
        atmosphere.Height = 110;
        hero.Children.Add(atmosphere);
        var lead = new Grid { Margin=new Thickness(8,0,16,0) };
        lead.ColumnDefinitions.Add(new ColumnDefinition { Width=new GridLength(1,GridUnitType.Star) });
        lead.ColumnDefinitions.Add(new ColumnDefinition { Width=new GridLength(1,GridUnitType.Star) });
        var emblem = living.Emblem();
        var monogram = new System.Windows.Shapes.Path {
            Data=Geometry.Parse("M3,55 L24,4 L52,4 C70,4 71,25 55,31 L44,34 L57,55 L46,55 L31,29 L45,29 C58,29 62,13 52,13 L31,13 L13,55 Z"),
            Width=62, Height=53, Stretch=Stretch.Uniform, HorizontalAlignment=HorizontalAlignment.Center,
            VerticalAlignment=VerticalAlignment.Center, IsHitTestVisible=false
        };
        monogram.SetResourceReference(System.Windows.Shapes.Shape.FillProperty,"Accent");
        emblem.Children.Add(monogram);
        lead.Children.Add(new Viewbox { Child=emblem,StretchDirection=StretchDirection.DownOnly,Margin=new Thickness(0,5,0,5) });
        var state = new StackPanel { VerticalAlignment=VerticalAlignment.Center, Margin=new Thickness(10,0,0,0) };
        StudioText.SetBaseSize(overviewState,31);
        overviewState.FontWeight=FontWeights.SemiBold;
        overviewState.TextWrapping=TextWrapping.Wrap;
        overviewState.SetResourceReference(TextBlock.ForegroundProperty,"LivingStateText");
        state.Children.Add(overviewState);
        liveActivity.TextWrapping=TextWrapping.Wrap;
        liveActivity.SetResourceReference(TextBlock.ForegroundProperty,"Sub");
        Space(state,liveActivity,8);
        var modes = new WrapPanel();
        var local = LivingButton("Local queue", () => OpenQueueFromOverview(false));
        local.ToolTip = "Show all local tasks";
        var gated = LivingButton("Approval & readback", () => OpenQueueFromOverview(true));
        gated.ToolTip = "Review pending approvals or the latest completed task";
        gated.Margin = new Thickness(6, 0, 0, 0);
        modes.Children.Add(local);
        modes.Children.Add(gated);
        Space(state,modes,11);
        Grid.SetColumn(state,1);
        lead.Children.Add(state);
        hero.Children.Add(lead);
        var center = new StackPanel();
        center.Children.Add(hero);
        var composer=Composer(true);
        composer.Margin=new Thickness(11,0,11,11);
        center.Children.Add(composer);
        main.Children.Add(LivingCard(center));
        Space(main,Workflows("Quick tasks"),12);

        var receipt = StatusPanel("Execution & verification","\uE9D9");
        var stages = new UniformGrid { Columns=4 };
        string[] icons = { "\uE8B7","\uE768","\uE73E","\uE8A5" };
        string[] labels = { "Queue","Execute","Verify","Result" };
        for (int i=0;i<labels.Length;i++)
        {
            var cell = new StackPanel { Margin=new Thickness(8), HorizontalAlignment=HorizontalAlignment.Center };
            cell.Children.Add(Glyph(icons[i],16));
            Space(cell,Heading(labels[i],12),4);
            var tile = LivingCard(cell);
            tile.Margin=new Thickness(0,0,5,0);
            executionSteps.Add(tile);
            stages.Children.Add(tile);
        }
        receipt.Children.Add(stages);
        observedTask=Detail("",13);
        observedStage=Detail("",12);
        var selectedTask=StatusPanel("Current task","\uE768");
        selectedTask.Children.Add(observedTask);
        Space(selectedTask,observedStage,5);
        var result=StatusPanel("Verification","\uE73E");
        previewEvidence.TextWrapping=TextWrapping.Wrap;
        previewEvidence.SetResourceReference(TextBlock.ForegroundProperty,"Sub");
        previewEvidence.MaxHeight=75;
        result.Children.Add(previewEvidence);
        var summary=new UniformGrid{Columns=2};
        var leftSummary=LivingCard(selectedTask);
        leftSummary.Margin=new Thickness(0,0,8,0);
        summary.Children.Add(leftSummary);
        summary.Children.Add(LivingCard(result));
        Space(receipt,summary,12);
        var executionGlass=new Grid();
        var executionCurrent=living.Waves(.43);
        executionCurrent.VerticalAlignment=VerticalAlignment.Bottom;
        executionCurrent.Height=57;
        executionGlass.Children.Add(executionCurrent);
        executionGlass.Children.Add(receipt);
        Space(main,AtmosphereCard(executionGlass,.37),12);

        var side = new StackPanel();
        var runtime = StatusPanel("Runtime status","\uE950");
        activeTaskCount=Label("",13,"Accent");
        pendingTaskCount=Label("",13);
        retainedReceiptCount=Label("",13);
        runtime.Children.Add(activeTaskCount);
        Space(runtime,pendingTaskCount,8);
        Space(runtime,retainedReceiptCount,8);
        side.Children.Add(LivingCard(runtime));
        var models=StatusPanel("Local models","\uE964");
        models.Children.Add(Detail("Inspect availability and manage Ollama leases.",12));
        Space(models,LivingButton("Open Models  →", () => SelectPage(1)),8);
        Space(side,LivingCard(models),12);
        var activity=ActivityPanel("Recent activity",true);
        activity.MinHeight=346;
        Space(side,activity,12);
        page.Children.Add(SplitWorkspace(main,side,344));
        ConfigureScroll(overview,page);
        ApplyLivingPalette(current);
    }

    void BuildAgentWorkspace()
    {
        var page = new StackPanel { Margin=new Thickness(16,6,16,16) };
        var main = new StackPanel();
        main.Children.Add(Composer());
        Space(main,Workflows("Task presets",true),12);
        handoffPanel=BuildHandoffForm();
        Space(main,handoffPanel,12);
        var tools=new WrapPanel();
        var model=LivingButton("Notepad · Check with Model",() => RunWorkflow("visual"));
        activeWindowButtons.Add(model);
        tools.Children.Add(model);
        var skills=LivingButton("Skill Flow",() => SelectPage(SkillsPage));
        skills.Margin=new Thickness(8,0,0,0);
        tools.Children.Add(skills);
        Space(main,tools,12);

        var inspector=StatusPanel("Task inspector","\uE8F1");
        inspector.Children.Add(BackgroundChoice());
        Space(inspector,Detail("Keep your mouse free for supported folder, UI Automation and private simulator tasks. Strategy Games has a separate option to continue during desktop input.",12),10);
        inspector.Children.Add(Divider());
        inspector.Children.Add(Heading("Handoff verification",14));
        Space(inspector,Detail("Requires approval in Queue & History. The worker checks the folder against the selected checklist and verifies the report independently.",12),6);
        Space(inspector,LivingButton("Open queue  →",() => SelectPage(QueuePage)),10);
        var side=new StackPanel();
        side.Children.Add(LivingCard(inspector));
        Space(side,ActivityPanel("Recent tasks",false),12);
        page.Children.Add(SplitWorkspace(main,side));
        ConfigureScroll(agentWorkspace,page);
    }

    Sw BackgroundChoice()
    {
        var toggle = new Sw(actions?.Background?.Invoke() == true) { Content = "Background mode", Padding = new Thickness(10,8,10,8) };
        toggle.Changed += enabled =>
        {
            Dispatch(() => actions?.SetBackground?.Invoke(enabled));
            // RefreshLiving skips pages without a queue, including Strategy Games.
            UpdateBackgroundChoices();
        };
        backgroundSwitches.Add(toggle);
        return toggle;
    }

    void UpdateBackgroundChoices()
    {
        bool background = actions?.Background?.Invoke() == true;
        foreach (var toggle in backgroundSwitches) toggle.Put(background);
        foreach (var button in activeWindowButtons) button.IsEnabled = !background;
        gameX?.RefreshInputChoices();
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
        if (overview.Content == null && agentWorkspace.Content == null) return;

        var currentTask = latest.FirstOrDefault(row => row.State == "running" || row.State == "stopping");
        var pending = latest.Count(row => row.State == "pending");
        var approvals = latest.Count(row => row.Status == "Awaiting approval");
        bool supervisorReady=actions?.SupervisorReady?.Invoke() ?? false;
        string state = currentTask?.Status ?? (approvals > 0 ? "Awaiting approval" : pending > 0 ? "Queued" : "Idle");
        if (!supervisorReady) state = "Task supervisor unavailable";
        else if (readStage() == "HUMAN OVERRIDE") state = "Paused by human input";
        overviewState.Text = state;
        liveActivity.Text = !supervisorReady ? "Open this installation's tray to run local tasks." :
            currentTask == null ? "Choose a workflow or preview a supported request." :
            currentTask.Task + (String.IsNullOrEmpty(currentTask.Progress) ? "" : "\n" + currentTask.Progress);
        queueCounts.Text = pending + " pending · " + approvals + " awaiting approval";
        if (activeTaskCount != null)
        {
            activeTaskCount.Text = supervisorReady
                ? $"{latest.Count(row => row.State == "running" || row.State == "stopping")} running or stopping"
                : "Task supervisor unavailable for this installation";
            pendingTaskCount.Text = $"{pending} pending · {approvals} to approve";
            retainedReceiptCount.Text = $"{latest.Count(row => row.Status == "Verified")} verified in recent queue";
            observedTask.Text=currentTask?.Task ?? "No task is running.";
            observedStage.Text=currentTask?.Progress ?? state;
        }
        var terminal = latest.FirstOrDefault(row => row.State != "pending" && row.State != "running" && row.State != "stopping");
        previewEvidence.Text = terminal == null ? "Verified results appear here after an independent check." :
            terminal.Task + " · " + terminal.Status + "\n" + terminal.Evidence;
        living.Status(currentTask?.State=="running",state=="Verifying");
        if(receiptBaseline && terminal?.Id!=previousReceipt && terminal?.Status=="Verified")living.Verified();
        previousReceipt=terminal?.Id;
        receiptBaseline=true;
        int highlighted = currentTask != null ? (state == "Verifying" ? 2 : 1) : pending > 0 ? 0 : terminal != null ? 3 : -1;
        for (int i = 0; i < executionSteps.Count; i++)
            executionSteps[i].SetResourceReference(Border.BorderBrushProperty,i==highlighted?"Accent":"LivingLine");
        for (int i = 0; i < recentTask.Count; i++)
        {
            int slot = i % 4;
            var row = slot < latest.Length ? latest[slot] : null;
            recentTask[i].Text = row?.Task ?? (slot == 0 ? "No jobs yet" : "");
            recentStatus[i].Text = row?.Status ?? "";
            activityRows[i].Visibility = slot==0 || row!=null ? Visibility.Visible : Visibility.Collapsed;
        }

        string tone = currentTask?.State == "stopping" ? "stopping" : state == "Awaiting approval" ? "approval" :
            state == "Paused by human input" ? "paused" : state == "Verifying" ? "verifying" : currentTask != null ? "running" : "idle";
        if (tone == lastTone || SystemParameters.HighContrast) return;
        lastTone = tone;
        var color = tone == "approval" ? Col("#F2CC80") : tone == "stopping" ? Col("#F49A9B") :
            tone == "paused" ? Col("#B6A5FF") : state=="Verifying" ? Col("#A1DFFF") :
            tone == "running" ? Col(current.Accent2) : Col(current.Accent);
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
        if(activeTaskCount!=null)
        {
            activeTaskCount.Text="Queue unavailable";
            pendingTaskCount.Text=retainedReceiptCount.Text="";
            observedTask.Text="Local queue unavailable.";
            observedStage.Text="";
        }
        for(int i=0;i<executionSteps.Count;i++)
            executionSteps[i].SetResourceReference(Border.BorderBrushProperty,"LivingLine");
        foreach (var text in recentTask.Concat(recentStatus)) text.Text = "";
    }
}
