using System;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media;

namespace ReflexCore.Studio;

public sealed class StudioSkillCatalog
{
    public StudioSkill[] Skills { get; set; }
    public StudioSkillFlow[] Flows { get; set; }
}

public sealed class StudioSkill
{
    public string Name { get; set; }
    public string Category { get; set; }
    public string Description { get; set; }
    public int Version { get; set; }
    public string Effect { get; set; }
    public string Verifier { get; set; }
    public string[] Inputs { get; set; }
    public string[] Requirements { get; set; }
    public string[] Adapters { get; set; }
    public override string ToString() => Name ?? "";
}

public sealed class StudioSkillFlow
{
    public string id { get; set; }
    public int outputs { get; set; }
    public string submission { get; set; }
    public string[] adapters { get; set; }
    public string[] permissions { get; set; }
    public StudioSkillStep[] steps { get; set; }
    public override string ToString() => id ?? "";
}

public sealed class StudioSkillStep
{
    public string skill { get; set; }
    public int version { get; set; }
    public int? depends_on { get; set; }
    public string input { get; set; }
    public string output { get; set; }
}

public sealed partial class StudioWindow
{
    readonly Border skillWorkspace = new();
    readonly TextBlock skillStatus = new();
    readonly ListBox skillList = new();
    readonly StackPanel skillGraph = new() { Orientation = Orientation.Horizontal };
    readonly StackPanel skillInspector = new();
    readonly WrapPanel flowPicker = new();
    StudioSkillCatalog skillCatalog;
    TextBox skillSearch;
    Button refreshSkills;
    bool skillLoading;

    void BuildSkillWorkspace()
    {
        var root = new Grid { Margin = new Thickness(22,6,22,22) };
        root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1,GridUnitType.Star) });
        root.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(240) });
        root.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1,GridUnitType.Star) });

        var header = new DockPanel { Margin = new Thickness(0,0,0,13) };
        var compose = LivingButton("Configure composition", () => RunWorkflow("compose"), true);
        DockPanel.SetDock(compose,Dock.Right);
        header.Children.Add(compose);
        skillStatus.SetResourceReference(TextBlock.ForegroundProperty,"Sub");
        skillStatus.TextWrapping = TextWrapping.Wrap;
        header.Children.Add(skillStatus);
        Grid.SetColumnSpan(header,2);
        root.Children.Add(header);

        var library = new DockPanel { Margin = new Thickness(14) };
        var controls = new StackPanel();
        controls.Children.Add(Heading("Skill registry", 18));
        skillSearch = new TextBox { MaxLength = 120 };
        AutomationProperties.SetName(skillSearch,"Filter by skill ID or category");
        skillSearch.SetResourceReference(StyleProperty,"LivingInput");
        skillSearch.TextChanged += (_, _) => FilterSkills();
        Space(controls, Detail("Filter by ID or category", 12), 9);
        Space(controls, skillSearch, 5);
        refreshSkills = LivingButton("Refresh registry", LoadSkills);
        Space(controls, refreshSkills, 8);
        Space(controls, LivingButton("Replay statistics", () => RunWorkflow("skills")), 6);
        DockPanel.SetDock(controls,Dock.Top);
        library.Children.Add(controls);
        skillList.SetResourceReference(StyleProperty,"LivingQueueList");
        skillList.DisplayMemberPath = nameof(StudioSkill.Name);
        skillList.SelectionChanged += (_, _) => ShowSkill(skillList.SelectedItem as StudioSkill);
        library.Children.Add(skillList);
        var left = LivingCard(library);
        left.Margin = new Thickness(0,0,7,0);
        Grid.SetRow(left,1);
        root.Children.Add(left);

        var flow = new StackPanel { Margin = new Thickness(15) };
        flow.Children.Add(Heading("Composition sequence",18));
        Space(flow,Detail("Select a step to inspect its typed ports. Use the horizontal scrollbar to pan."),7);
        AutomationProperties.SetName(flowPicker,"Available compositions");
        Space(flow,flowPicker,10);
        var graphScroll = new ScrollViewer
        {
            Content=skillGraph, HorizontalScrollBarVisibility=ScrollBarVisibility.Auto,
            VerticalScrollBarVisibility=ScrollBarVisibility.Disabled, CanContentScroll=false
        };
        graphScroll.Resources[typeof(System.Windows.Controls.Primitives.ScrollBar)] = Resources["LivingScroll"];
        Space(flow,LivingCard(graphScroll),12);
        var zoomScale = new ScaleTransform(1,1);
        skillGraph.LayoutTransform = zoomScale;
        var commands = new WrapPanel();
        commands.Children.Add(LivingButton("Zoom out", () => zoomScale.ScaleX=zoomScale.ScaleY=Math.Max(.7,zoomScale.ScaleX-.15)));
        var zoomIn = LivingButton("Zoom in", () => zoomScale.ScaleX=zoomScale.ScaleY=Math.Min(1.6,zoomScale.ScaleX+.15));
        zoomIn.Margin = new Thickness(6,0,0,0);
        commands.Children.Add(zoomIn);
        var history = LivingButton("Inspect queue receipts", () => SelectPage(QueuePage));
        history.Margin = new Thickness(6,0,0,0);
        commands.Children.Add(history);
        Space(flow,commands,9);
        Space(flow,skillInspector,15);
        var details = new ScrollViewer();
        ConfigureScroll(details,flow);
        var right = LivingCard(details);
        right.Margin = new Thickness(7,0,0,0);
        Grid.SetColumn(right,1);
        Grid.SetRow(right,1);
        root.Children.Add(right);
        skillWorkspace.Child = root;
        LoadSkills();
    }

    async void LoadSkills()
    {
        if (skillLoading) return;
        skillLoading = true;
        refreshSkills.IsEnabled = false;
        skillStatus.Text = "Reading the local skill registry…";
        try
        {
            if (actions?.Skills == null) throw new InvalidOperationException();
            skillCatalog = await Task.Run(actions.Skills);
            FilterSkills();
            flowPicker.Children.Clear();
            foreach (var flow in skillCatalog.Flows)
            {
                var option = LivingButton(flow.outputs == 1 ? "One derived copy" :
                    flow.outputs == 2 ? "Two derived copies" : flow.id, () => RenderSkillFlow(flow));
                option.Tag = flow.id;
                option.Margin = new Thickness(0,0,8,6);
                flowPicker.Children.Add(option);
            }
            RenderSkillFlow(skillCatalog.Flows.FirstOrDefault());
            skillStatus.Text = $"{skillCatalog.Skills.Length} registered skills · {skillCatalog.Flows.Length} supported compositions";
        }
        catch (Exception ex) when (ex is System.IO.IOException || ex is System.ComponentModel.Win32Exception ||
            ex is InvalidOperationException || ex is UnauthorizedAccessException || ex is TimeoutException || ex is ArgumentException)
        {
            skillCatalog = null;
            FilterSkills();
            flowPicker.Children.Clear();
            skillGraph.Children.Clear();
            skillInspector.Children.Clear();
            skillStatus.Text = "Skill registry unavailable. Check the local runtime and refresh.";
        }
        finally
        {
            skillLoading = false;
            refreshSkills.IsEnabled = true;
        }
    }

    void FilterSkills()
    {
        var query = skillSearch.Text.Trim();
        skillList.ItemsSource = skillCatalog?.Skills.Where(skill =>
            skill.Name.IndexOf(query,StringComparison.OrdinalIgnoreCase) >= 0 ||
            (skill.Category ?? "").IndexOf(query,StringComparison.OrdinalIgnoreCase) >= 0).ToArray();
    }

    void RenderSkillFlow(StudioSkillFlow flow)
    {
        skillGraph.Children.Clear();
        foreach (Button option in flowPicker.Children)
            option.SetResourceReference(StyleProperty, (string)option.Tag == flow?.id ? "LivingPrimary" : "LivingButton");
        if (flow == null) return;
        for (int i = 0; i < flow.steps.Length; i++)
        {
            var step = flow.steps[i];
            if (step.depends_on.HasValue)
            {
                var edge = Label(" → ",17,"Accent");
                skillGraph.Children.Add(edge);
            }
            var button = LivingButton(step.skill, () => ShowStep(flow, step));
            var card = new StackPanel();
            card.Children.Add(Heading(step.skill,13));
            Space(card,Detail((step.input ?? "Start") + " → " + step.output,12),6);
            button.Content = card;
            button.Margin = new Thickness(6);
            skillGraph.Children.Add(button);
        }
        ShowStep(flow,flow.steps[0]);
    }

    void ShowStep(StudioSkillFlow flow, StudioSkillStep step)
    {
        ShowSkill(skillCatalog.Skills.FirstOrDefault(skill => skill.Name == step.skill && skill.Version == step.version));
        if (skillInspector.Children.Count == 0) skillInspector.Children.Add(Heading(step.skill,17));
        Space(skillInspector,Detail("Composition: " + flow.id),7);
        Space(skillInspector,Detail("Typed ports: " + (step.input ?? "Start") + " → " + step.output),7);
        Space(skillInspector,Detail("Composition adapters: " + Join(flow.adapters)),5);
        Space(skillInspector,Detail("Required grants: " + Join(flow.permissions)),5);
        Space(skillInspector,Detail(flow.outputs + " output(s) with independent readback · " +
            (flow.submission == "studio_approval" ? "Studio approval required" : "Review the runtime offer")),5);
    }

    void ShowSkill(StudioSkill skill)
    {
        skillInspector.Children.Clear();
        if (skill == null) return;
        skillInspector.Children.Add(Heading(skill.Name,17));
        Space(skillInspector,Detail(skill.Category + " · Version " + skill.Version),6);
        Space(skillInspector,Detail(skill.Description ?? ""),7);
        Space(skillInspector,Detail("Declared inputs: " + Join(skill.Inputs)),5);
        Space(skillInspector,Detail("Expected effect: " + skill.Effect),5);
        Space(skillInspector,Detail("Verifier: " + skill.Verifier),5);
        Space(skillInspector,Detail("Capabilities: " + Join(skill.Requirements)),5);
        if (skill.Adapters?.Length > 0) Space(skillInspector,Detail("Adapters: " + Join(skill.Adapters)),5);
    }

    static string Join(string[] values) => values?.Length > 0 ? String.Join(", ", values) : "None declared";
}