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
    public StudioFixtureAdmission Admission { get; set; }
    public StudioFixtureExperience Experience { get; set; }
    public StudioSdkCatalog Packages { get; set; }
}

public sealed class StudioSdkCatalog
{
    public string status { get; set; }
    public StudioSdkEntry[] entries { get; set; }
}

public sealed class StudioSdkEntry
{
    public string package_id { get; set; }
    public int package_version { get; set; }
    public string skill_id { get; set; }
    public int skill_version { get; set; }
    public string effect { get; set; }
    public string state { get; set; }
    public string adapter { get; set; }
    public int adapter_version { get; set; }
    public string verifier { get; set; }
    public int verifier_version { get; set; }
    public bool runtime_compatible { get; set; }
    public string contract_sha256 { get; set; }
    public string qualification_run { get; set; }
    public StudioAdmissionTrial matching { get; set; }
    public StudioAdmissionTrial mismatching { get; set; }
}

public sealed class StudioFixtureExperience
{
    public string status { get; set; }
    public StudioExperienceCounts compatible { get; set; }
    public int history_only { get; set; }
}

public sealed class StudioExperienceCounts
{
    public int sample_size { get; set; }
    public int verified_matches { get; set; }
    public int verified_mismatches { get; set; }
    public int unknown_effects { get; set; }
    public int cancelled { get; set; }
    public int interrupted { get; set; }
    public int pending { get; set; }
}

public sealed class StudioFixtureAdmission
{
    public string state { get; set; }
    public StudioAdmissionRecord record { get; set; }
}

public sealed class StudioAdmissionRecord
{
    public string decision { get; set; }
    public string proposal_fingerprint { get; set; }
    public StudioAdmissionProposal proposal { get; set; }
}

public sealed class StudioAdmissionProposal
{
    public string qualification_run { get; set; }
    public string contract_sha256 { get; set; }
    public StudioAdmissionContract contract { get; set; }
    public StudioAdmissionTrial matching { get; set; }
    public StudioAdmissionTrial mismatching { get; set; }
}

public sealed class StudioAdmissionContract
{
    public string[] capabilities { get; set; }
    public string verifier { get; set; }
    public int verifier_version { get; set; }
}

public sealed class StudioAdmissionTrial
{
    public string id { get; set; }
    public string outcome { get; set; }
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
    readonly TextBlock replaySkills = Detail("", 12);
    readonly ListBox skillList = new();
    readonly StackPanel admissionDetails = new();
    readonly StackPanel sdkDetails = new();
    readonly Canvas skillGraph = new() { Height=310 };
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
        root.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(205) });
        root.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1,GridUnitType.Star) });

        var header = new DockPanel { Margin = new Thickness(0,0,0,13) };
        var compose = LivingButton("Configure composition", () => RunWorkflow("compose"), true);
        DockPanel.SetDock(compose,Dock.Right);
        header.Children.Add(compose);
        if (actions != null)
        {
            var replayButton = LivingButton("ReflexReplay", ShowReplay);
            DockPanel.SetDock(replayButton, Dock.Right);
            replayButton.Margin = new Thickness(8, 0, 8, 0);
            header.Children.Add(replayButton);
        }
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

        var flow = new StackPanel { Margin = new Thickness(13) };
        var stageContent = new StackPanel();
        flow.Children.Add(Heading("Composition sequence",18));
        Space(flow,Detail("Select a step to inspect its typed ports. Use the horizontal scrollbar to pan."),7);
        AutomationProperties.SetName(flowPicker,"Available compositions");
        Space(flow,flowPicker,10);
        var graphScroll = new ScrollViewer
        {
            Content=skillGraph, HorizontalScrollBarVisibility=ScrollBarVisibility.Auto,
            VerticalScrollBarVisibility=ScrollBarVisibility.Auto, CanContentScroll=false
        };
        graphScroll.Resources[typeof(System.Windows.Controls.Primitives.ScrollBar)] = Resources["LivingScroll"];
        graphScroll.SetResourceReference(BackgroundProperty,"LivingWell");
        graphScroll.MaxHeight=440;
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
        var inspect=StatusPanel("Node inspector","\uE8F1");
        inspect.Children.Add(skillInspector);
        flow.Margin=new Thickness(13);
        stageContent.Children.Add(LivingCard(flow));
        var evidence=StatusPanel("Execution evidence","\uE9D9");
        evidence.Children.Add(Detail("Inspect the terminal receipt in Queue & History after running an approved composition.",12));
        Space(evidence,LivingButton("Open queue receipts", () => SelectPage(QueuePage)),8);
        Space(stageContent,LivingCard(evidence),12);
        if (actions != null)
        {
            var examples = StatusPanel("Local demonstrations", "\uE8C8");
            examples.Children.Add(replaySkills);
            Space(examples, Detail("Replay adapts timing to your feedback. Demonstrations stay separate from verified skills.", 12), 5);
            Space(stageContent, LivingCard(examples), 12);
        }
        var admission=StatusPanel("Fixture admission","\uE72E");
        admission.Children.Add(admissionDetails);
        Space(stageContent,LivingCard(admission),12);
        var packages=StatusPanel("Skill SDK packages","\uE7B8");
        packages.Children.Add(sdkDetails);
        Space(stageContent,LivingCard(packages),12);
        var workspace=SplitWorkspace(stageContent,LivingCard(inspect),240);
        var details = new ScrollViewer();
        ConfigureScroll(details,workspace);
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
        ShowAdmission(null);
        sdkDetails.Children.Clear();
        try
        {
            if (actions?.Skills == null) throw new InvalidOperationException();
            skillCatalog = await Task.Run(actions.Skills);
            FilterSkills();
            ShowAdmission(skillCatalog.Admission);
            ShowExperience(skillCatalog.Experience);
            ShowPackages(skillCatalog.Packages);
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

    void ShowAdmission(StudioFixtureAdmission admission)
    {
        admissionDetails.Children.Clear();
        string status = admission?.state switch
        {
            "vacant" => "No operator decision on record",
            "admitted" => "Admitted for the owned fixture",
            "rejected" => "Rejected by the operator",
            "stale" => "Qualification belongs to a different runtime revision",
            "incompatible" => "Incompatible with the current runtime",
            "revoked" => "Revoked by the operator",
            _ => "Admission status unavailable"
        };
        admissionDetails.Children.Add(Heading(status,15));
        var record = admission?.record;
        if (record?.proposal is StudioAdmissionProposal proposal)
        {
            var facts = new StackPanel();
            Space(facts,Detail("Decision: " + record.decision),4);
            Space(facts,Detail("Capabilities: " + Join(proposal.contract?.capabilities)),4);
            Space(facts,Detail("Verifier: " + proposal.contract?.verifier + " v" + proposal.contract?.verifier_version),4);
            Space(facts,Detail("Qualification run: " + proposal.qualification_run,12),4);
            Space(facts,Detail("Matching trial: " + proposal.matching?.outcome + " · " + proposal.matching?.id,12),4);
            Space(facts,Detail("Negative control: " + proposal.mismatching?.outcome + " · " + proposal.mismatching?.id,12),4);
            Space(facts,Detail("Contract fingerprint: " + proposal.contract_sha256,12),4);
            Space(facts,Detail("Proposal fingerprint: " + record.proposal_fingerprint,12),4);
            Space(admissionDetails,new Expander { Header="Qualification evidence",Content=facts },8);
        }
        if (admission?.state == "vacant" || admission?.state == "rejected" || admission?.state == "revoked")
            Space(admissionDetails,Detail("Review in the local operator console with reflexcore learning admission review.",12),8);
    }

    void ShowExperience(StudioFixtureExperience experience)
    {
        if (experience?.status != "available" || experience.compatible == null)
        {
            Space(admissionDetails,Detail("Fixture experience unavailable.",12),8);
            return;
        }
        var counts = experience.compatible;
        var data = new StackPanel();
        data.Children.Add(Detail("Scope: this admitted fixture's current binding, verifier, implementation and Windows environment.",12));
        Space(data,Detail($"Compatible terminal attempts: {counts.sample_size}. Matches: {counts.verified_matches}. Mismatches: {counts.verified_mismatches}. Unknown effect: {counts.unknown_effects}.",12),5);
        Space(data,Detail($"Cancelled: {counts.cancelled}. Interrupted: {counts.interrupted}. Pending recovery: {counts.pending}.",12),5);
        Space(data,Detail($"History only: {experience.history_only}. Use learning memory in the local console for run provenance and compatibility reasons.",12),5);
        Space(admissionDetails,new Expander { Header="Fixture experience",Content=data },8);
    }

    void ShowPackages(StudioSdkCatalog catalog)
    {
        sdkDetails.Children.Clear();
        if (catalog?.status != "available" || catalog.entries == null)
        {
            sdkDetails.Children.Add(Detail("Package inspection is unavailable in this runtime.",12));
            return;
        }

        sdkDetails.Children.Add(Detail("Validate or inspect local bundles with reflexcore learning sdk. Review and run authorization use the local operator console.",12));
        if (catalog.entries.Length == 0)
            Space(sdkDetails,Detail("No SDK package decisions recorded.",12),6);
        foreach (var package in catalog.entries.Take(16))
        {
            var facts = new StackPanel();
            facts.Children.Add(Detail($"Skill: {package.skill_id} v{package.skill_version}",12));
            Space(facts,Detail($"Profile: {package.effect?.Replace('_',' ')}",12),4);
            Space(facts,Detail($"Adapter: {package.adapter} v{package.adapter_version} · Verifier: {package.verifier} v{package.verifier_version}",12),4);
            Space(facts,Detail(package.runtime_compatible
                ? "Native runtime compatible. Run authorization checks the exact local bundle and dependencies."
                : "Native runtime has changed. Fresh qualification is required.",12),4);
            Space(facts,Detail("Contract fingerprint: " + package.contract_sha256,12),4);
            Space(facts,Detail("Qualification run: " + package.qualification_run,12),4);
            Space(facts,Detail("Matching trial: " + package.matching?.outcome + " · " + package.matching?.id,12),4);
            Space(facts,Detail("Negative control: " + package.mismatching?.outcome + " · " + package.mismatching?.id,12),4);
            var heading = Detail($"{package.package_id} v{package.package_version} · {package.state}",13);
            Space(sdkDetails,new Expander { Header=heading,Content=facts },8);
        }
    }

    void WaitForSkillCatalog()
    {
        SelectPage(SkillsPage);
        UpdateLayout();
        var frame = new System.Windows.Threading.DispatcherFrame();
        var deadline = DateTime.UtcNow.AddSeconds(7);
        var polling = new System.Windows.Threading.DispatcherTimer { Interval=TimeSpan.FromMilliseconds(25) };
        polling.Tick += (_,_) => { if (!skillLoading || DateTime.UtcNow >= deadline) frame.Continue=false; };
        polling.Start();
        try { System.Windows.Threading.Dispatcher.PushFrame(frame); }
        finally { polling.Stop(); }
    }

    public void VerifySkillSdkCatalog()
    {
        WaitForSkillCatalog();
        var entries=skillCatalog?.Packages?.entries;
        if (entries == null || entries.Length != 2 ||
            entries.Any(entry => entry.state != "admitted" || !entry.runtime_compatible ||
                entry.matching?.outcome != "verified" || entry.mismatching?.outcome != "mismatch_rejected") ||
            sdkDetails.Children.OfType<Expander>().Count() != entries.Length)
            throw new InvalidOperationException("SDK identities, compatibility and qualification were not shown in Skill Flow.");
    }

    public void VerifyAdmittedFixtureCatalog()
    {
        WaitForSkillCatalog();
        var record=skillCatalog?.Admission?.record;
        if (skillCatalog?.Admission?.state != "admitted" || record?.decision != "approved" ||
            record.proposal?.matching?.outcome != "verified" ||
            record.proposal?.mismatching?.outcome != "mismatch_rejected" ||
            !admissionDetails.Children.OfType<Expander>().Any(expander => Equals(expander.Header,"Qualification evidence")) ||
            skillCatalog.Experience?.compatible?.verified_matches != 1 ||
            !admissionDetails.Children.OfType<Expander>().Any(expander => Equals(expander.Header,"Fixture experience")))
            throw new InvalidOperationException("The admitted binding, qualification and stored reuse were not shown in Skill Flow.");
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
            option.SetResourceReference(StyleProperty,(string)option.Tag==flow?.id?"LivingPrimary":"LivingButton");
        if (flow==null) return;

        const double nodeWidth=171, nodeHeight=81, columnPitch=206, rowPitch=133;
        int columns=Math.Min(3,flow.steps.Length);
        int rows=(flow.steps.Length+columns-1)/columns;
        skillGraph.Width=22+columns*columnPitch;
        skillGraph.Height=34+rows*rowPitch;
        var dot=new GeometryDrawing(Fill(Color.FromArgb(92,113,159,165)),null,new EllipseGeometry(new Point(2,2),1,1));
        var dots=new DrawingBrush(dot){TileMode=TileMode.Tile,ViewportUnits=BrushMappingMode.Absolute,
            Viewport=new Rect(0,0,17,17),Stretch=Stretch.None,AlignmentX=AlignmentX.Left,AlignmentY=AlignmentY.Top};
        dots.Freeze();
        skillGraph.Background=dots;
        Point Position(int index)
        {
            int row=index/columns;
            int column=index%columns;
            return new Point(22+(row%2==0?column:columns-1-column)*columnPitch,26+row*rowPitch);
        }

        for (int i=0;i<flow.steps.Length;i++)
        {
            int? parent=flow.steps[i].depends_on;
            if (!parent.HasValue || parent.Value<0 || parent.Value>=i) continue;
            Point a=Position(parent.Value), b=Position(i);
            var curve=new PathFigure();
            if (a.Y!=b.Y)
            {
                curve.StartPoint=new Point(a.X+nodeWidth/2,a.Y+nodeHeight);
                curve.Segments.Add(new LineSegment(new Point(b.X+nodeWidth/2,b.Y),true));
            }
            else
            {
                double sign=b.X>a.X?1:-1;
                curve.StartPoint=new Point(a.X+(sign>0?nodeWidth:0),a.Y+nodeHeight/2);
                var end=new Point(b.X+(sign>0?0:nodeWidth),b.Y+nodeHeight/2);
                curve.Segments.Add(new BezierSegment(new Point(curve.StartPoint.X+20*sign,curve.StartPoint.Y),
                    new Point(end.X-20*sign,end.Y),end,true));
            }
            var geometry=new PathGeometry(new[]{curve});
            geometry.Freeze();
            var edge=new System.Windows.Shapes.Path{Data=geometry,StrokeThickness=1.5,Opacity=.72,IsHitTestVisible=false};
            edge.SetResourceReference(System.Windows.Shapes.Shape.StrokeProperty,"Accent2");
            skillGraph.Children.Add(edge);
        }
        var nodes=new Button[flow.steps.Length];
        void Select(int selected)
        {
            for(int i=0;i<nodes.Length;i++)
                nodes[i].SetResourceReference(BorderBrushProperty,i==selected?"Accent":"LivingLine");
            ShowStep(flow,flow.steps[selected]);
        }
        for (int i=0;i<flow.steps.Length;i++)
        {
            int index=i;
            var step=flow.steps[i];
            var button=LivingButton(step.skill,() => Select(index));
            var card=new StackPanel();
            var name=Heading(step.skill,11);

            name.TextTrimming=TextTrimming.CharacterEllipsis;
            card.Children.Add(name);
            Space(card,Detail("In    "+(step.input??"Start"),11),6);
            Space(card,Detail("Out  "+step.output,11),3);
            button.Content=card;
            button.Width=nodeWidth;
            button.Height=nodeHeight;
            button.HorizontalContentAlignment=HorizontalAlignment.Left;
            Point origin=Position(i);
            Canvas.SetLeft(button,origin.X);
            Canvas.SetTop(button,origin.Y);
            skillGraph.Children.Add(button);
            nodes[i]=button;
        }
        if(nodes.Length>0)Select(0);
    }

    void ShowStep(StudioSkillFlow flow, StudioSkillStep step)
    {
        ShowSkill(skillCatalog.Skills.FirstOrDefault(skill => skill.Name == step.skill && skill.Version == step.version));
        if (skillInspector.Children.Count == 0) skillInspector.Children.Add(Heading(step.skill,17));
        var identity=Detail("Composition: " + flow.id);

        Space(skillInspector,identity,7);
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