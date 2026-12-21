using System;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Input;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    readonly Grid queueWorkspace = new();
    readonly TextBlock queueNotice = new(), inspectorTitle = new(), inspectorStatus = new(), inspectorEvidence = new();
    readonly TextBlock queueEmpty = new();
    readonly ListBox queueList = new();
    readonly WrapPanel queueFilters = new();
    string queueFilter = "All";
    TextBox queueSearch;
    Button approveTask, cancelTask, openTaskReport, nextTaskStep;

    void BuildQueueWorkspace()
    {
        queueWorkspace.Margin = new Thickness(22,6,22,22);
        var libraries = new ColumnDefinition { Width=new GridLength(0) };
        queueWorkspace.ColumnDefinitions.Add(libraries);
        queueWorkspace.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(3,GridUnitType.Star), MinWidth = 305 });
        queueWorkspace.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(2,GridUnitType.Star), MinWidth = 238 });
        var library = Workflows("Workflows",list:true);
        library.Margin = new Thickness(0,0,12,0);
        queueWorkspace.Children.Add(library);
        queueWorkspace.SizeChanged+=(_,e) =>
        {
            bool wide=e.NewSize.Width>=950;
            libraries.Width=new GridLength(wide?215:0);
            library.Visibility=wide?Visibility.Visible:Visibility.Collapsed;
        };
        var queue = new DockPanel { Margin = new Thickness(15) };
        var controls = new StackPanel();
        controls.Children.Add(SectionTitle("Task queue","\uE8FD"));
        queueSearch = new TextBox { MaxLength = 120, MinHeight = 38 };
        queueSearch.SetResourceReference(StyleProperty, "LivingInput");
        AutomationProperties.SetName(queueSearch, "Search tasks");
        queueSearch.TextChanged += (_, _) => FilterQueue();
        Space(controls, Detail("Search by workflow or status", 12), 11);
        Space(controls, queueSearch, 5);
        foreach (string value in new[] { "All", "Awaiting approval", "In progress", "Verified", "History" })
        {
            var button = LivingButton(value, () => SetQueueFilter(value), value == "All");
            button.Margin = new Thickness(0,0,6,6);
            queueFilters.Children.Add(button);
        }
        Space(controls, queueFilters, 9);
        DockPanel.SetDock(controls, Dock.Top);
        queue.Children.Add(controls);
        var listArea = new Grid { Margin = new Thickness(0,7,0,0) };
        queueList.SetResourceReference(StyleProperty, "LivingQueueList");
        queueList.SetResourceReference(ItemsControl.ItemTemplateProperty, "LivingQueueRow");
        queueList.Resources[typeof(System.Windows.Controls.Primitives.ScrollBar)] = Resources["LivingScroll"];
        AutomationProperties.SetName(queueList, "Task queue");
        queueList.SelectedValuePath = "Id";
        queueList.SelectionChanged += (_, _) => UpdateInspector();
        listArea.Children.Add(queueList);
        queueEmpty.Text = "No matching tasks";
        queueEmpty.SetResourceReference(TextBlock.ForegroundProperty,"Sub");
        queueEmpty.HorizontalAlignment = HorizontalAlignment.Center;
        queueEmpty.VerticalAlignment = VerticalAlignment.Center;
        queueEmpty.IsHitTestVisible = false;
        listArea.Children.Add(queueEmpty);
        queue.Children.Add(listArea);
        var left = LivingCard(queue); left.Margin = new Thickness(0,0,7,0);
        Grid.SetColumn(left,1);
        queueWorkspace.Children.Add(left);

        var inspector = new StackPanel { Margin = new Thickness(16) };
        inspector.Children.Add(SectionTitle("Task inspector","\uE8F1"));
        inspector.Children.Add(Divider());
        StudioText.SetBaseSize(inspectorTitle,15);
        inspectorTitle.FontWeight = FontWeights.SemiBold;
        inspectorTitle.TextWrapping = TextWrapping.Wrap;
        inspectorTitle.SetResourceReference(TextBlock.ForegroundProperty, "Text");
        Space(inspector, inspectorTitle, 19);
        inspectorStatus.SetResourceReference(TextBlock.ForegroundProperty, "Accent2");
        Space(inspector, inspectorStatus, 7);
        inspectorEvidence.TextWrapping = TextWrapping.Wrap;

        inspectorEvidence.SetResourceReference(TextBlock.ForegroundProperty,"Sub");
        Space(inspector, inspectorEvidence, 12);
        var pair = new WrapPanel();
        approveTask = LivingButton("Approve selected", () => SendQueue("approve"), true);
        cancelTask = LivingButton("Cancel selected", () => SendQueue("cancel"));
        approveTask.Margin = new Thickness(0,0,6,6);
        cancelTask.Margin = new Thickness(0,0,6,6);
        pair.Children.Add(approveTask); pair.Children.Add(cancelTask);
        Space(inspector, pair, 17);
        openTaskReport = LivingButton("Open report", () => SendQueue("report"));
        nextTaskStep = LivingButton("Preview next step", () => SendQueue("continue"));
        Space(inspector,openTaskReport,7); Space(inspector,nextTaskStep,7);
        queueNotice.TextWrapping = TextWrapping.Wrap;
        queueNotice.SetResourceReference(TextBlock.ForegroundProperty, "Sub");
        Space(inspector, queueNotice, 10);
        var scroller = new ScrollViewer();
        ConfigureScroll(scroller,inspector);
        var right = LivingCard(scroller); right.Margin = new Thickness(7,0,0,0);
        Grid.SetColumn(right,2);
        queueWorkspace.Children.Add(right);
        FilterQueue();
    }

    void SetQueueFilter(string value)
    {
        queueFilter = value;
        foreach (Button item in queueFilters.Children)
            item.SetResourceReference(StyleProperty, (string)item.Content == value ? "LivingPrimary" : "LivingButton");
        FilterQueue();
    }

    void OpenQueueFromOverview(bool review)
    {
        SelectPage(QueuePage);
        queueSearch.Clear();
        bool awaiting = latest.Any(row => row.Status == "Awaiting approval");
        SetQueueFilter(!review ? "All" : awaiting ? "Awaiting approval" : "History");
        if (review && queueList.Items.Count != 0)
        {
            queueList.SelectedIndex = 0;
            queueList.ScrollIntoView(queueList.SelectedItem);
        }
        else if (review) queueEmpty.Text = "No pending approvals or completed tasks yet.";
        if (review && queueList.SelectedItem != null) queueList.Focus();
        else queueSearch.Focus();
    }

    void SendQueue(string command)
    {
        if (!(queueList.SelectedItem is StudioQueueRow row)) return;
        Dispatch(() => queueNotice.Text = actions?.QueueCommand?.Invoke(row.Id, command) ?? "");
    }

    void FilterQueue()
    {
        string selected = queueList.SelectedValue as string;
        string query = queueSearch?.Text.Trim() ?? "";
        var visible = latest.Where(row =>
            (queueFilter == "All" || queueFilter == "Awaiting approval" && row.Status == "Awaiting approval" ||
             queueFilter == "In progress" && (row.State == "running" || row.State == "stopping") ||
             queueFilter == "Verified" && row.Status == "Verified" ||
             queueFilter == "History" && row.State != "pending" && row.State != "running" && row.State != "stopping") &&
            (query.Length == 0 || row.Task.IndexOf(query,StringComparison.OrdinalIgnoreCase) >= 0 ||
             row.Status.IndexOf(query,StringComparison.OrdinalIgnoreCase) >= 0)).ToArray();
        queueList.ItemsSource = visible;
        if (selected != null) queueList.SelectedValue = selected;
        queueEmpty.Text = latest.Length == 0 ? "No tasks yet. Add one from Agent." : "No matching tasks.";
        queueEmpty.Visibility = visible.Length == 0 ? Visibility.Visible : Visibility.Collapsed;
        UpdateInspector();
    }

    void UpdateInspector()
    {
        if (approveTask == null) return;
        var row = queueList.SelectedItem as StudioQueueRow;
        if (row != null && actions?.Inspect != null)
        {
            try { row = actions.Inspect(row.Id) ?? row; }
            catch (System.IO.IOException) { }
            catch (UnauthorizedAccessException) { }
        }
        inspectorTitle.Text = row?.Task ?? "Choose a task";
        inspectorStatus.Text = row?.Status ?? "";
        inspectorEvidence.Text = row == null ? "Select a task to see its outcome and verification evidence." :
            (row.Progress == null ? "" : row.Progress + "\n") + row.Evidence;
        approveTask.IsEnabled = row?.Approve == true;
        cancelTask.IsEnabled = row?.Cancel == true;
        openTaskReport.Visibility = row?.Report == true ? Visibility.Visible : Visibility.Collapsed;
        nextTaskStep.Visibility = row?.Continue == true ? Visibility.Visible : Visibility.Collapsed;
    }

    void ShowCommandPalette()
    {
        var palette = new Window { Title = "Find an action", Owner = this, Width = 480, Height = 405,
            WindowStartupLocation = WindowStartupLocation.CenterOwner, ResizeMode = ResizeMode.NoResize };
        palette.Resources.MergedDictionaries.Add(Resources);
        palette.SetResourceReference(BackgroundProperty, "LivingPanel");
        var entries = new (string Name, Action Invoke)[]
        {
            ("Overview", () => SelectPage(OverviewPage)), ("Agent", () => SelectPage(0)), ("Queue & History", () => SelectPage(QueuePage)),
            ("Run Agent Demo", () => RunWorkflow("demo")), ("Verify a Handoff Folder", () => RunWorkflow("handoff")),
            ("Rename Extensions", () => RunWorkflow("rename")), ("Compose Text", () => RunWorkflow("compose")),
            ("Project Oracle", () => SelectPage(OraclePage)),
            (StrategyGamesTitle, () => SelectPage(GameXPage)),
            ("Skill Flow", () => SelectPage(SkillsPage)), ("File Intelligence", () => SelectPage(FileIntelligencePage)), ("Diagnostics", () => SelectPage(2)), ("Logs", () => SelectPage(LogsPage)), ("Appearance", () => SelectPage(6))
        };
        var form = new DockPanel { Margin = new Thickness(14) };
        var search = new TextBox { MinHeight = 37 };
        search.SetResourceReference(StyleProperty,"LivingInput");
        AutomationProperties.SetName(search,"Search commands");
        var results = new ListBox { DisplayMemberPath = "Name" };
        var commands = entries.Where(item => (item.Name != "File Intelligence" || actions?.FileIndex != null) &&
                (item.Name != StrategyGamesTitle || gameXInstalled))
            .Select(item => new { item.Name, item.Invoke }).ToArray();
        bool Match(string name) => name.IndexOf(search.Text.Trim(), StringComparison.OrdinalIgnoreCase) >= 0 ||
            name == StrategyGamesTitle && IsStrategyGamesRequest(search.Text);
        void Update()
        {
            results.ItemsSource = commands.Where(item => Match(item.Name)).ToArray();
            results.SelectedIndex = results.Items.Count == 0 ? -1 : 0;
        }
        void Run()
        {
            int index = results.SelectedIndex;
            if (index < 0) return;
            var selection = commands.Where(item => Match(item.Name)).ElementAt(index);
            palette.Close();
            selection.Invoke();
        }
        results.SetResourceReference(StyleProperty,"LivingQueueList");
        search.TextChanged += (_, _) => Update();
        results.MouseDoubleClick += (_, _) => Run();
        palette.PreviewKeyDown += (_, e) =>
        {
            if (e.Key == Key.Escape) { palette.Close(); e.Handled = true; }
            if (e.Key == Key.Enter) { Run(); e.Handled = true; }
            if (e.Key == Key.Down && search.IsKeyboardFocused && results.SelectedIndex + 1 < results.Items.Count)
            { results.SelectedIndex++; e.Handled = true; }
            if (e.Key == Key.Up && search.IsKeyboardFocused && results.SelectedIndex > 0)
            { results.SelectedIndex--; e.Handled = true; }
        };
        DockPanel.SetDock(search,Dock.Top); search.Margin = new Thickness(0,0,0,10);
        form.Children.Add(search); form.Children.Add(results);
        palette.Content = form;
        Update();
        palette.Loaded += (_, _) => search.Focus();
        palette.ShowDialog();
    }

    public void VerifyNativeWorkspaces()
    {
        SelectPage(OverviewPage);
        UpdateLayout();
        if (!overview.IsVisible || native.IsVisible) throw new InvalidOperationException("Overview is not native");
        SelectPage(0);
        UpdateLayout();
        if (!agentWorkspace.IsVisible || native.IsVisible) throw new InvalidOperationException("Agent is not native");
        SelectPage(QueuePage);
        RefreshLiving();
        UpdateLayout();
        if (!queueWorkspace.IsVisible || native.IsVisible || queueList.Items.Count == 0)
            throw new InvalidOperationException("Queue fixture did not reach its native workspace");
        queueSearch.Text = "nonmatching-workspace-test";
        if (queueList.Items.Count != 0) throw new InvalidOperationException("Queue search failed");
        queueSearch.Clear();
        void PumpMotion()
        {
            var frame=new System.Windows.Threading.DispatcherFrame();
            var limit=new System.Windows.Threading.DispatcherTimer { Interval=TimeSpan.FromMilliseconds(240) };
            limit.Tick+=(_,_)=>{limit.Stop();frame.Continue=false;};
            limit.Start();
            System.Windows.Threading.Dispatcher.PushFrame(frame);
        }
        var control=new Sw(false);
        int notifications=0;
        control.Changed+=_=>notifications++;
        control.Put(true);
        var peer=new System.Windows.Automation.Peers.ToggleButtonAutomationPeer(control);
        var accessible=(System.Windows.Automation.Provider.IToggleProvider)peer.GetPattern(System.Windows.Automation.Peers.PatternInterface.Toggle);
        accessible.Toggle();
        if(control.On || notifications!=1)throw new InvalidOperationException("Switch automation did not apply the setting once");
        if(!LivingMotion.OrbitFits())throw new InvalidOperationException("An orbit exceeds the emblem canvas");
        int before= living.TickCount;
        living.Set(true,true,false,false);
        if (living.UsingSilk != SilkSurface.Supported) throw new InvalidOperationException("Ultra caption renderer unavailable");
        living.Set(true,false,false,false);
        if (living.UsingSilk) throw new InvalidOperationException("Balanced caption kept the shader");
        PumpMotion();
        if(living.TickCount<=before)throw new InvalidOperationException("Decorative clock did not advance");
        WindowState=WindowState.Minimized;
        PumpMotion();
        if(living.Running)throw new InvalidOperationException("Minimized Studio still animates");
        WindowState=WindowState.Normal;
        var original = livingEffects;
        livingEffects = false;
        UpdateLivingClock();
        if (living.Running) throw new InvalidOperationException("Effects clock still attached");
        livingEffects = original;
        int selected = motionPreset;
        motionPreset = 2;
        UpdateLivingClock();
        if (living.Running) throw new InvalidOperationException("Performance mode still animates");
        motionPreset = selected;
        UpdateLivingClock();
    }
}
