using System;
using System.IO;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Globalization;
using System.Windows.Forms;
using System.Text;
using System.Security.Cryptography;
using System.Security.AccessControl;
using System.Text.RegularExpressions;
using Microsoft.Win32;
using System.Net;
using System.Threading;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;
using ReflexCore.Bridge;

namespace ReflexCore.Control
{
    public static class Center
    {
        public static void SelfTest(string root)
        {
            if(!File.Exists(Path.Combine(root,"Cargo.toml")))throw new Exception("Cargo.toml missing");
            if(!File.Exists(Path.Combine(root,"tools","ReflexGame-Server.ps1")))throw new Exception("Game server missing");
            if(Dashboard.IsFileIndexEnabled(false,"1") || Dashboard.IsFileIndexEnabled(true,null) ||
                !Dashboard.IsFileIndexEnabled(false,null) || !Dashboard.IsFileIndexEnabled(false,"0"))
                throw new Exception("Studio File Intelligence startup override is invalid");
            Console.WriteLine("[ReflexCore] Control Center C# compiled and self-test passed.");
        }
        public static void Smoke(string root,bool fixtureAdmission=false,bool skillSdk=false)
        {
            Application.EnableVisualStyles();
            string fixture=Path.Combine(Path.GetTempPath(),"ReflexCore-StudioQueue-"+Guid.NewGuid().ToString("N"));
            var tasks=Directory.CreateDirectory(Path.Combine(fixture,"tasks"));
            try{
                foreach(string task in new[]{"agent-demo","agent-background","notepad-save","notepad-visual","verify-handoff"})
                    File.WriteAllText(Path.Combine(tasks.FullName,task+".ps1"),"");
                using(var form=new Dashboard(root,"Agent",new ReflexCore.Bridge.QueueStore(fixture)))form.ShowStudio(true,fixtureAdmission,skillSdk);
            }finally{Directory.Delete(fixture,true);}
            if(skillSdk)Console.WriteLine("[ReflexCore] Studio displayed both SDK package decisions and qualification evidence.");
            else if(fixtureAdmission)Console.WriteLine("[ReflexCore] Studio loaded the persisted fixture admission and both trial outcomes.");
            else Console.WriteLine("[ReflexCore] Studio passed: queue flows, theme and navigation, native workspaces, compact hosted page layout and section switching.");
        }
        [STAThread]
        public static void Run(string root,string initialTab)
        {
            bool first;
            using(var mutex=new Mutex(true,@"Local\ReflexCoreControlCenter",out first))
            {
                if(!first)
                {
                    var target=SupervisorEndpoint.ResolveStartingStudio(root);
                    if(initialTab=="LocalMatchPreview")
                    {
                        MessageBox.Show(target==null ? "Close the other Studio window when ready, then open the local preview again."
                            : "The local preview is already open. Select its Studio window.", "ReflexCore local practice");
                        return;
                    }
                    var page=initialTab=="Models"?SupervisorCommand.Models:
                        initialTab=="Shelf"?SupervisorCommand.Shelf:
                        initialTab=="Diagnostics"?SupervisorCommand.Diagnostics:
                        initialTab=="Overview"?SupervisorCommand.Overview:SupervisorCommand.Agent;
                    if(target==null || !target.Request(page))
                        MessageBox.Show("This installation could not reach Studio. If another version is open, close it before trying again.", "ReflexCore Studio");
                    return;
                }
                Application.EnableVisualStyles();Application.SetCompatibleTextRenderingDefault(false);
                using(var endpoint=new SupervisorEndpoint(root,SupervisorRole.Studio))
                using(var controller=new Dashboard(Path.GetFullPath(root),initialTab))
                    controller.ShowStudio(false,endpoint:endpoint);
            }
        }
    }

    internal sealed class QueueListView : ListView
    {
        [System.Runtime.InteropServices.DllImport("uxtheme.dll",CharSet=System.Runtime.InteropServices.CharSet.Unicode)]
        private static extern int SetWindowTheme(IntPtr window,string theme,string subId);
        [System.Runtime.InteropServices.DllImport("user32.dll")]
        private static extern IntPtr SendMessage(IntPtr window,int message,IntPtr wParam,IntPtr lParam);
        protected override void OnHandleCreated(EventArgs e)
        {
            base.OnHandleCreated(e);
            ApplyNativeTheme();
            FillLastColumn();
        }
        protected override void OnSizeChanged(EventArgs e)
        {
            base.OnSizeChanged(e);
            FillLastColumn();
        }
        protected override void OnColumnWidthChanged(ColumnWidthChangedEventArgs e)
        {
            base.OnColumnWidthChanged(e);
            FillLastColumn();
        }
        internal void FillLastColumn()
        {
            if(!IsHandleCreated || Columns.Count<2)return;
            int last=Columns.Count-1;
            int remaining=ClientSize.Width;
            for(int i=0;i<last;i++)remaining-=Columns[i].Width;
            if(remaining>0 && Columns[last].Width!=remaining)Columns[last].Width=remaining;
        }
        protected override void OnBackColorChanged(EventArgs e)
        {
            base.OnBackColorChanged(e);
            if(IsHandleCreated)ApplyNativeTheme();
        }
        private void ApplyNativeTheme()
        {
            string theme=BackColor.GetBrightness()<.5f?"DarkMode_Explorer":"Explorer";
            SetWindowTheme(Handle,theme,null);
            var header=SendMessage(Handle,0x101f,IntPtr.Zero,IntPtr.Zero);
            if(header!=IntPtr.Zero)SetWindowTheme(header,theme,null);
        }
    }
    internal sealed class ThemedTabPage : TabPage
    {
        [DllImport("uxtheme.dll",CharSet=CharSet.Unicode)]
        static extern int SetWindowTheme(IntPtr window,string theme,string subId);

        public ThemedTabPage(string name) : base(name) {}

        protected override void OnHandleCreated(EventArgs e)
        {
            base.OnHandleCreated(e);
            ApplyScrollbarTheme();
        }

        protected override void OnBackColorChanged(EventArgs e)
        {
            base.OnBackColorChanged(e);
            if(IsHandleCreated)ApplyScrollbarTheme();
        }

        void ApplyScrollbarTheme()
        {
            SetWindowTheme(Handle,BackColor.GetBrightness()<.5f?"DarkMode_Explorer":"Explorer",null);
        }
    }

    internal class Dashboard : Form
    {
        readonly string root;
        readonly Label bridgeText, serverText, modelText, apiTestText;
        readonly ReflexTabHost pages;
        readonly ReflexCore.Bridge.QueueStore queue;
        readonly Action refreshQueue;
        ReflexCore.Studio.StudioWindow studio;
        readonly string studioInitialTab;
        readonly ReflexCore.Studio.StudioActions studioActions;
        SupervisorEndpoint studioEndpoint;
        bool supervisorReady;
        readonly bool fixtureQueue;
        sealed class StudioOwner : IWin32Window
        {
            public IntPtr Handle { get; private set; }
            internal StudioOwner(IntPtr handle) { Handle=handle; }
        }
        IWin32Window DialogOwner {
            get {
                if(studio==null)return this;
                var owner=new System.Windows.Interop.WindowInteropHelper(studio).Handle;
                return owner==IntPtr.Zero ? (IWin32Window)this : new StudioOwner(owner);
            }
        }
        internal void ShowStudio(bool test,bool fixtureAdmission=false,bool skillSdk=false,SupervisorEndpoint endpoint=null)
        {
            studioEndpoint=endpoint;
            pages.Parent=null;
            studio=new ReflexCore.Studio.StudioWindow(pages,ReflexThemeCatalog.Load().Name,
                delegate(string name){ReflexThemeCatalog.Save(ReflexThemeCatalog.Find(name));},
                StopOwnedTask,ShellModernizer.CurrentStage,root,studioActions,studioInitialTab=="Overview",test);
            Exception failure=null;
            if(!test && studioInitialTab=="Shelf"){
                EventHandler openShelf=null;
                openShelf=delegate{
                    studio.ContentRendered-=openShelf;
                    studio.ShowShelfWidget();
                };
                studio.ContentRendered+=openShelf;
            }
            if(test)studio.ContentRendered+=delegate{
                try{
                    if(skillSdk)studio.VerifySkillSdkCatalog();
                    else if(fixtureAdmission)studio.VerifyAdmittedFixtureCatalog();
                    else{studio.SelectHostedAgentForTest();VerifyQueueControls();VerifyInlineHandoff();studio.VerifyView();studio.VerifyNativeWorkspaces();VerifyHostedPages();}
                }
                catch(Exception ex){failure=ex;}
                finally{studio.Close();}
            };
            try{studio.ShowDialog();}
            finally{
                try{CloseFileSearch();}
                finally{studio=null;pages.Dispose();}
            }
            if(failure!=null)throw new InvalidOperationException("Studio acceptance failed",failure);
        }
        void VerifyHostedPages()
        {
            studio.Width=Math.Max(studio.MinWidth,900);
            studio.Height=Math.Max(studio.MinHeight,680);
            VerifyHostedPage(1,new[]{"Load model","Unload model","Save settings"},"Basic","Advanced");
            VerifyHostedPage(4,new[]{"Open arena in Chrome","Open game source","Start server","Stop server"});
            VerifyHostedPage(5,new[]{"Save API key","Delete key","Save model","Test API connection"});
            VerifyHostedPage(2,new[]{"Run verified benchmark","Open reports","Live resources","Qwen / bottlenecks"},
                "Benchmark / history","Evidence / decisions");
        }
        void VerifyHostedPage(int index,string[] captions,string firstSection=null,string secondSection=null)
        {
            studio.SelectPage(index);
            studio.UpdateLayout();
            Application.DoEvents();
            var page=pages.SelectedTab;
            if(pages.SelectedIndex!=index || page==null || !page.Visible)
                throw new InvalidOperationException("Hosted Studio page did not open: "+index);
            var buttons=FindHostedControls<ReflexCore.Diagnostics.HostedAction>(page).Where(button=>button.Visible).ToArray();
            foreach(var caption in captions.Concat(firstSection==null?new string[0]:new[]{firstSection,secondSection})){
                var button=buttons.Single(item=>item.Text==caption);
                var bounds=page.RectangleToClient(button.RectangleToScreen(button.ClientRectangle));
                if(!page.ClientRectangle.Contains(bounds) || button.Height<30)
                    throw new InvalidOperationException("Hosted Studio action is clipped: "+caption+" ("+bounds+")");
                if(buttons.Any(other=>other!=button && bounds.IntersectsWith(
                    page.RectangleToClient(other.RectangleToScreen(other.ClientRectangle)))))
                    throw new InvalidOperationException("Hosted Studio actions overlap: "+caption);
            }
            if(index==1){
                buttons.OfType<ThemedModelPicker>().Single().VerifyMenu();
                FindHostedControls<ReflexCore.Diagnostics.HostedScrollPanel>(page).Single(panel=>panel.Visible).VerifyScroll();
            }
            if(firstSection==null)return;
            var first=buttons.Single(button=>button.Text==firstSection);
            var second=buttons.Single(button=>button.Text==secondSection);
            second.PerformClick();
            if(second.AccessibleDescription!="Current section" || first.AccessibleDescription!=null)
                throw new InvalidOperationException("Hosted Studio section selection did not update: "+secondSection);
            first.PerformClick();
        }
        static IEnumerable<T> FindHostedControls<T>(System.Windows.Forms.Control root) where T:System.Windows.Forms.Control
        {
            foreach(System.Windows.Forms.Control child in root.Controls){
                var action=child as T;
                if(action!=null)yield return action;
                foreach(var descendant in FindHostedControls<T>(child))yield return descendant;
            }
        }
        int apiTestBusy=0;
        readonly TextBox keyInput, modelInput;
        readonly System.Windows.Forms.Timer timer;
        readonly Color bg=Color.FromArgb(10,18,22),surface=Color.FromArgb(16,32,33),text=Color.FromArgb(223,246,227),muted=Color.FromArgb(122,164,148),accent=Color.FromArgb(171,255,101);
        string serverStatus="unknown";
        public Dashboard(string project,string initialTab):this(project,initialTab,null){}
        public Dashboard(string project,string initialTab,ReflexCore.Bridge.QueueStore testQueue)
        {
            fixtureQueue=testQueue!=null;
            studioInitialTab=initialTab;
            queue=testQueue ?? new ReflexCore.Bridge.QueueStore(project);
            root=project;Text="REFLEXCORE // CONTROL CENTER";Width=1210;Height=825;MinimumSize=new Size(900,680);StartPosition=FormStartPosition.CenterScreen;
            BackColor=bg;ForeColor=text;Font=new Font("Segoe UI",10);ShowInTaskbar=true;
            string ico=Path.Combine(root,"assets","reflexcore.ico");if(File.Exists(ico)){try{Icon=new Icon(ico);}catch{}}
            var header=new Panel{Dock=DockStyle.Top,Height=98,BackColor=surface};Controls.Add(header);
            var title=new Label{Text="◈  REFLEXCORE",Font=new Font("Consolas",26,FontStyle.Bold),ForeColor=accent,Location=new Point(26,17),AutoSize=true};header.Controls.Add(title);
            header.Controls.Add(new Label{Text="LOCAL AGENT · DEV BRIDGE · GAME LAB",Font=new Font("Consolas",10),ForeColor=muted,Location=new Point(30,66),AutoSize=true});
            var tabs=pages=new ReflexTabHost{Dock=DockStyle.Fill};Controls.Add(tabs);tabs.BringToFront();
            var agent=Page("AGENT",tabs);
            var modelsTab=Page("MODELS",tabs);
            var diagnosticsTab=Page("DIAGNOSTICS",tabs);
            var shared=Page("SHARED CONTROL",tabs);
            var game=Page("CITADEL LAB",tabs);
            var ai=Page("OPENAI API",tabs);
            // Preserve existing functional pages, replace only the window shell.
            // The WPF window hosts these six live WinForms pages in one process.
            modelsTab.Controls.Add(new ModelPanel(root));
            // Embed the original 0.6.1 Measurement Lab without opening an overlapping top-level window.
            var diagnosticView=new ReflexCore.Diagnostics.Dashboard(root){TopLevel=false,MinimumSize=Size.Empty,FormBorderStyle=FormBorderStyle.None,Dock=DockStyle.Fill,ShowInTaskbar=false};
            diagnosticsTab.Controls.Add(diagnosticView);
            tabs.SelectedIndexChanged+=(sender,args)=>{if(tabs.SelectedTab==diagnosticsTab)diagnosticView.Show();};
            diagnosticsTab.Enter+=(sender,args)=>{if(!diagnosticView.Visible)diagnosticView.Show();};
            if(initialTab=="Models")tabs.SelectedTab=modelsTab;
            else if(initialTab=="Diagnostics")tabs.SelectedTab=diagnosticsTab;
            else if(initialTab=="LocalMatchPreview")tabs.SelectedTab=shared;
            else tabs.SelectedTab=agent;
            if(tabs.SelectedTab==diagnosticsTab)diagnosticView.Show();
            agent.Controls.Add(Header("Ask Reflex",18,14));
            var requestLabel=Info("Check which files are present or change file extensions. English or Russian.",18,49,505);
            requestLabel.Height=34;
            agent.Controls.Add(requestLabel);
            var folderRequest=new TextBox{Location=new Point(18,88),Size=new Size(565,42),MaxLength=8192,
                Multiline=true,BorderStyle=BorderStyle.FixedSingle,TabIndex=0,
                AccessibleName="Ask Reflex",AccessibleDescription="Describe a file check or extension change in English or Russian.",
                BackColor=surface,ForeColor=text};
            agent.Controls.Add(folderRequest);
            var previewRequest=AddButton(agent,"Preview task",594,88,173,42,()=>PreviewFolderRequest(folderRequest.Text),true);
            previewRequest.AccessibleDescription="Select a folder and review the task before it runs.";
            previewRequest.TabIndex=1;
            previewRequest.Enabled=false;
            folderRequest.TextChanged+=delegate {previewRequest.Enabled=!String.IsNullOrWhiteSpace(folderRequest.Text);};
            folderRequest.KeyDown+=delegate(object sender,KeyEventArgs args) {
                if(args.KeyCode!=Keys.Enter || args.Modifiers!=Keys.None)return;
                args.SuppressKeyPress=true;
                if(previewRequest.Enabled)previewRequest.PerformClick();
            };
            var examplesLabel=Info("Try an example",18,145,110);
            examplesLabel.Height=26;
            agent.Controls.Add(examplesLabel);
            Action<string,string,int,int> addExample=delegate(string label,string request,int x,int width) {
                AddButton(agent,label,x,140,width,32,()=>{
                    folderRequest.Text=request;
                    folderRequest.Focus();
                    folderRequest.SelectionStart=folderRequest.TextLength;
                },false).AccessibleDescription=request;
            };
            addExample("Check for README","Check README.md.",130,150);
            addExample("Change extensions","Поменяй расширения всех файлов на .log",290,156);
            addExample("Check, then rename","Check README.md, then change .txt to .log.",456,170);

            bridgeText=Info("Bridge: waiting",18,178,748);
            bridgeText.Height=23;
            agent.Controls.Add(bridgeText);
            AddButton(agent,"VERIFY A HANDOFF FOLDER",18,207,260,34,SelectHandoff,false);
            AddButton(agent,"CHANGE FILE EXTENSIONS",288,207,260,34,()=>ShowExtensionRename("",""),false);
            AddButton(agent,"SKILL LIBRARY",558,207,209,34,ShowSkillLibrary,false);

            var executionMode=new CheckBox{Location=new Point(548,12),Size=new Size(219,36),
                Appearance=Appearance.Button,FlatStyle=FlatStyle.Flat,TextAlign=ContentAlignment.MiddleCenter,
                BackColor=surface,ForeColor=text,AccessibleName="Run in background",TabIndex=5};
            executionMode.FlatAppearance.BorderColor=accent;
            executionMode.FlatAppearance.CheckedBackColor=Color.FromArgb(55,62,82);
            agent.Controls.Add(executionMode);
            var backgroundHelp=Info("Keeps your mouse and keyboard free.",548,51,219);
            backgroundHelp.Height=32;
            backgroundHelp.TextAlign=ContentAlignment.TopRight;
            agent.Controls.Add(backgroundHelp);
            string modePath=Path.Combine(root,"data","settings","agent-execution-mode.txt");
            executionMode.Checked=testQueue==null && LoadBackgroundMode(modePath);

            agent.Controls.Add(Header("Demos",18,249));
            var modeHint=Info("",190,249,577);
            modeHint.Height=34;
            agent.Controls.Add(modeHint);
            AddButton(agent,"RUN AGENT DEMO",18,284,222,38,
                ()=>RunTask(executionMode.Checked?"agent-background":"agent-demo"),false);
            var nativeNotepad=AddButton(agent,"NOTEPAD · CREATE FILE",250,284,237,38,()=>RunTask("notepad-save"),false);
            var visualNotepad=AddButton(agent,"NOTEPAD · CHECK WITH MODEL",497,284,270,38,()=>RunTask("notepad-visual"),false);
            Action updateMode=delegate {
                bool background=executionMode.Checked;
                executionMode.Text=background?"Background: On":"Background: Off";
                nativeNotepad.Enabled=visualNotepad.Enabled=!background;
                modeHint.Text=background
                    ?"Background: folder tasks and the owned UIA demo. Notepad requires Active window."
                    :"Notepad tasks may activate their own test window.";
            };
            studioActions=new ReflexCore.Studio.StudioActions{
                Snapshot=ReadStudioQueue, Preview=PreviewFolderRequest, QueueCommand=StudioQueueCommand,
                SupervisorReady=()=>supervisorReady,
                GameTool=OpenGameTool, Skills=ReadStudioSkillCatalog, Handoff=SubmitStudioHandoff, InspectFolder=InspectFolder,
                FileIndex=IsFileIndexEnabled(fixtureQueue,Environment.GetEnvironmentVariable("REFLEXCORE_FILE_INTELLIGENCE_DISABLED"))
                    ? (Func<string,string,CancellationToken,IProgress<string>,string>)RunFileIndex : null,
                Inspect=InspectStudioQueue, Background=()=>executionMode.Checked, SetBackground=value=>executionMode.Checked=value,
                Workflow=action=>{
                    switch(action){
                        case "demo": RunTask(executionMode.Checked?"agent-background":"agent-demo");break;
                        case "handoff": SelectHandoff();break;
                        case "rename": ShowExtensionRename("","");break;
                        case "notepad": if(!executionMode.Checked)RunTask("notepad-save");break;
                        case "visual": if(!executionMode.Checked)RunTask("notepad-visual");break;
                        case "compose": ComposeText();break;
                        case "skills": ShowSkillLibrary();break;
                    }
                }
            };
            updateMode();
            executionMode.CheckedChanged+=delegate {
                updateMode();
                if(testQueue==null && !SaveBackgroundMode(modePath,executionMode.Checked))
                    modeHint.Text+=" Could not save this preference.";
            };
            agent.Controls.Add(Header("Task queue",18,332));
            var jobs=new QueueListView{View=View.Details,FullRowSelect=true,MultiSelect=false,HideSelection=false,
                OwnerDraw=true,BorderStyle=BorderStyle.None,
                Location=new Point(18,369),Size=new Size(748,133),AccessibleName="Task queue"};
            var selectionColor=Color.FromArgb(75,51,92);
            jobs.Tag=new Action<Color,Color,Color>((card,ink,highlight)=>{
                selectionColor=Color.FromArgb((card.R*3+highlight.R)/4,(card.G*3+highlight.G)/4,(card.B*3+highlight.B)/4);
                jobs.Invalidate();
            });
            jobs.DrawColumnHeader+=(sender,args)=>{
                using(var brush=new SolidBrush(jobs.BackColor))args.Graphics.FillRectangle(brush,args.Bounds);
                TextRenderer.DrawText(args.Graphics,args.Header.Text,jobs.Font,Rectangle.Inflate(args.Bounds,-7,0),
                    jobs.ForeColor,TextFormatFlags.VerticalCenter|TextFormatFlags.EndEllipsis);
            };
            jobs.DrawSubItem+=(sender,args)=>{
                var rowColor=args.Item.Selected?selectionColor:jobs.BackColor;
                using(var brush=new SolidBrush(rowColor))args.Graphics.FillRectangle(brush,args.Bounds);
                var cellBounds=Rectangle.Inflate(args.Bounds,-5,0);
                TextRenderer.DrawText(args.Graphics,args.SubItem.Text,jobs.Font,cellBounds,jobs.ForeColor,
                    TextFormatFlags.NoPrefix|TextFormatFlags.VerticalCenter|TextFormatFlags.EndEllipsis|TextFormatFlags.SingleLine);
            };
            jobs.ContextMenuStrip=new ContextMenuStrip();
            jobs.ContextMenuStrip.ShowImageMargin=false;
            jobs.MouseDown+=(sender,args)=>{
                if(args.Button!=MouseButtons.Right)return;
                var row=jobs.GetItemAt(args.X,args.Y);
                jobs.SelectedItems.Clear();
                if(row!=null){row.Selected=true;row.Focused=true;}
            };
            jobs.ContextMenuStrip.Items.Add("Open project folder",null,(sender,args)=>Process.Start("explorer.exe",root));
            jobs.ContextMenuStrip.Items.Add("Refresh queue",null,(sender,args)=>{UpdateStatus();refreshQueue();});
            jobs.Columns.Add("Local time",180);jobs.Columns.Add("Task",235);jobs.Columns.Add("Status",290);
            agent.Controls.Add(jobs);
            var notice=Info("No jobs yet. Choose a task above to get started.",18,556,748);
            agent.Controls.Add(notice);
            Func<ReflexCore.Bridge.QueueEntry> completedSelection=()=>{
                if(jobs.SelectedItems.Count==0)return null;
                string selectedId=(string)jobs.SelectedItems[0].Tag;
                return queue.Snapshot().FirstOrDefault(row=>row.Id==selectedId &&
                    (row.State=="completed" || row.State=="cancelled" || row.State=="failed" || row.State=="interrupted"));
            };
            var erase=jobs.ContextMenuStrip.Items.Add("Delete selected history entry",null,(sender,args)=>{
                try{
                    var entry=completedSelection();
                    if(entry==null || !queue.DeleteHistory(entry.Id,entry.State))return;
                    refreshQueue();
                    notice.Text="History entry deleted.";
                }catch(IOException){notice.Text="Could not delete the history entry.";}
                 catch(UnauthorizedAccessException){notice.Text="Could not delete the history entry.";}
            });
            jobs.ContextMenuStrip.Opening+=delegate{
                jobs.ContextMenuStrip.Renderer=new ReflexCore.Presentation.DarkMenuRenderer(
                    jobs.BackColor,selectionColor,selectionColor,jobs.ForeColor);
                erase.Enabled=completedSelection()!=null;
            };
            Action<string> command=delegate(string action){
                if(jobs.SelectedItems.Count==0){notice.Text="Select a task in the queue.";return;}
                string id=(string)jobs.SelectedItems[0].Tag;
                notice.Text=StudioQueueCommand(id,action);
            };
            AddButton(agent,"CANCEL SELECTED",18,514,182,32,()=>command("cancel"),false);
            AddButton(agent,"APPROVE SELECTED",211,514,182,32,()=>command("approve"),false);
            var resultText=Info("",18,595,748);
            resultText.Height=52;
            agent.Controls.Add(resultText);
            ReflexCore.Bridge.QueueEntry displayedResult=null;
            ReflexCore.Bridge.FolderResultLink resultLink=null;
            var openReport=new Button{Text="Open report",Location=new Point(18,650),Size=new Size(140,32),Enabled=false,Visible=false};
            var continueWorkflow=new Button{Text="Preview next step",Location=new Point(168,650),Size=new Size(165,32),Enabled=false,Visible=false};
            agent.Controls.Add(openReport);agent.Controls.Add(continueWorkflow);
            System.Collections.Generic.List<ReflexCore.Bridge.QueueEntry> visibleRows=null;
            Action showResult=delegate {
                displayedResult=null;resultLink=null;
                openReport.Visible=false;continueWorkflow.Visible=false;
                resultText.Text="";
                if(jobs.SelectedItems.Count==0 || visibleRows==null)return;
                var row=visibleRows.FirstOrDefault(item=>item.Id==(string)jobs.SelectedItems[0].Tag);
                if(row==null)return;
                if(row.Task=="handoff" && row.State=="pending"){
                    var pending=queue.ReadFolderResult(row.Id);
                    if(pending!=null)resultText.Text="Folder: "+pending.folder+Environment.NewLine+"Checklist: "+Path.GetFileName(pending.checklist);
                    return;
                }
                var receipt=row.Receipt;
                if(row.Task=="composition"){
                    resultText.Text=row.State+" · "+(receipt==null?(row.Progress??"Awaiting terminal evidence"):receipt.verification)+Environment.NewLine+
                        "Published copies: "+(receipt!=null && receipt.published_outputs.HasValue?receipt.published_outputs.ToString():"unknown");
                    return;
                }
                if(receipt!=null && receipt.skill!=null){
                    resultText.Text="Saved text verified on disk · "+receipt.skill.adapter+Environment.NewLine+
                        receipt.skill.skill_id+" v"+receipt.skill.skill_version;
                    return;
                }
                if(row.Task=="rename" && row.State=="interrupted"){
                    int? confirmed=ExtensionRename.ConfirmedCount(row.Id);
                    resultText.Text=confirmed.HasValue?"Interrupted · "+confirmed.Value+" confirmed in the journal. Inspect the folder before retrying."
                        :"Interrupted · completion count unavailable. Inspect the folder before retrying.";
                    return;
                }
                if(row.Task=="rename" && receipt!=null && receipt.renamed.HasValue){
                    resultText.Text=receipt.renamed.Value+" files renamed. See Open rename logs for details.";
                    return;
                }
                if(row.Task!="handoff" || receipt==null || receipt.handoff==null)return;
                displayedResult=row;
                resultLink=queue.ReadFolderResult(row.Id);
                bool validReport=resultLink!=null && FolderWorkflow.MatchesReport(resultLink.report,receipt);
                openReport.Visible=openReport.Enabled=validReport;
                continueWorkflow.Visible=continueWorkflow.Enabled=FolderWorkflow.CanContinue(receipt,resultLink,validReport);
                resultText.Text=HandoffEvidence(row,true)+
                    (continueWorkflow.Enabled?Environment.NewLine+"Step 1 complete. Preview step 2 when ready.":"");
            };
            jobs.SelectedIndexChanged+=delegate { showResult(); };
            openReport.Click+=delegate {
                if(displayedResult==null || resultLink==null || !FolderWorkflow.MatchesReport(resultLink.report,displayedResult.Receipt)){
                    showResult();return;
                }
                try{Process.Start(new ProcessStartInfo("notepad.exe",((char)34)+resultLink.report+((char)34)){UseShellExecute=false});}
                catch(System.ComponentModel.Win32Exception){resultText.Text="Could not open this report.";}
            };
            continueWorkflow.Click+=delegate {
                if(displayedResult==null || resultLink==null ||
                    !FolderWorkflow.CanContinue(displayedResult.Receipt,resultLink,FolderWorkflow.MatchesReport(resultLink.report,displayedResult.Receipt))){
                    showResult();return;
                }
                ShowExtensionRename(resultLink.old_extension,resultLink.new_extension,resultLink);
            };
            string lastSnapshot=null;
            var taskTimer=new System.Windows.Forms.Timer{Interval=900};
            refreshQueue=delegate {
                if(!jobs.Visible)return;
                try{
                    var rows=queue.Snapshot();
                    string signature=String.Join("|",rows.Select(row=>row.Id+"/"+row.State+"/"+row.Progress+"/"+row.Verification+"/"+row.Reason).ToArray());
                    if(signature==lastSnapshot)return;
                    string selected=jobs.SelectedItems.Count>0?(string)jobs.SelectedItems[0].Tag:"";
                    string topId=jobs.TopItem==null?null:(string)jobs.TopItem.Tag;
                    jobs.ShowItemToolTips=true;
                    ListViewItem topRow=null;
                    visibleRows=rows;
                    jobs.BeginUpdate();
                    try{
                        jobs.Items.Clear();
                        foreach(var row in rows){
                            DateTime created;
                            string hour=DateTime.TryParseExact(row.Id.Substring(0,17),"yyyyMMddHHmmssfff",
                                System.Globalization.CultureInfo.InvariantCulture,System.Globalization.DateTimeStyles.AssumeUniversal|System.Globalization.DateTimeStyles.AdjustToUniversal,out created)
                                ?created.ToLocalTime().ToString("dd.MM HH:mm:ss"):"—";
                            string task=row.Task=="composition"?"Compose text":row.Task=="uia-background"?"UI Automation (background)":row.Task=="uia"?"UI Automation":row.Task=="notepad"?"Notepad":row.Task=="visual"?"Notepad + model":row.Task=="handoff"?"Verify a handoff folder":row.Task=="rename"?"Change file extensions":"Local task";
                            string state=row.State=="pending"?(row.Task=="composition"?"Pending approval":"Pending"):row.State=="running"?"Running":
                                row.State=="stopping"?"Stopping":row.State=="completed"?(row.Verification=="verified"?"Verified":"Finished without verification"):
                                row.State=="cancelled"?(row.Verification=="unknown"?"Cancelled · effect unknown":
                                    row.Reason=="cancelled_effect_verified"?"Cancelled · effect verified":"Cancelled"):
                                row.State=="interrupted"?"Interrupted":row.Reason=="focus_lost"?"Failed · focus lost":"Failed";
                            if(row.Task=="rename" && row.Receipt!=null && row.Receipt.renamed.HasValue){
                                var receipt=row.Receipt;
                                if(receipt.outcome=="partial")state="Partial";
                                else if(receipt.outcome=="verified")state="Completed";
                                state+=" · "+receipt.renamed.Value+" renamed";
                            }
                            var entry=new ListViewItem(new[]{hour,task,state});entry.Tag=row.Id;entry.ToolTipText="Task ID: "+row.Id;jobs.Items.Add(entry);
                            if(row.Id==selected)entry.Selected=true;
                            if(row.Id==topId)topRow=entry;
                        }
                        if(topRow!=null)jobs.TopItem=topRow;
                        lastSnapshot=signature;
                        notice.Text=rows.Count==0?"No jobs yet. Choose a task above to get started.":
                            "Select a pending task to approve or cancel it.";
                    }finally{jobs.EndUpdate();}
                    jobs.FillLastColumn();
                    showResult();
                }catch(IOException){notice.Text="Refreshing the task queue.";}
            };
            taskTimer.Tick+=delegate{refreshQueue();};
            jobs.VisibleChanged+=delegate{taskTimer.Enabled=jobs.Visible;};
            Disposed+=delegate{taskTimer.Dispose();};

            var arena=HostedSection(game,"Arena");
            HostedLabel(arena,"Open Akvarium 3D in Chrome to choose a mission, agent mode and camera.");
            var arenaActions=HostedActions(arena);
            AddHostedAction(arenaActions,"Open arena in Chrome",OpenGame,true);
            AddHostedAction(arenaActions,"Open game source",()=>Process.Start("explorer.exe",Path.Combine(root,"sandbox","citadel-zero")));
            var server=HostedSection(game,"Local server");
            serverText=HostedLabel(server,"Citadel server: checking");
            var serverActions=HostedActions(server);
            AddHostedAction(serverActions,"Start server",StartServer,true);
            AddHostedAction(serverActions,"Stop server",StopServer,false,true);

            var credentials=HostedSection(ai,"Credentials");
            modelText=HostedLabel(credentials,"API key: checking…");
            HostedLabel(credentials,"API key");
            keyInput=new TextBox{PasswordChar='●',BorderStyle=BorderStyle.None,Dock=DockStyle.Fill,
                AccessibleName="API key",Margin=new Padding(0,0,0,10)};
            var keyField=ReflexCore.Diagnostics.HostedChrome.Field(keyInput);
            keyField.Dock=DockStyle.Top;
            credentials.Controls.Add(keyField);
            var keyButtons=HostedActions(credentials);
            AddHostedAction(keyButtons,"Save API key",SaveKey,true);
            AddHostedAction(keyButtons,"Delete key",DeleteKey,false,true);
            HostedLabel(credentials,"Windows DPAPI protects the locally stored key. Requests go to OpenAI over HTTPS.");
            var model=HostedSection(ai,"Model");
            HostedLabel(model,"Model ID (for example, gpt-4.1-mini)");
            modelInput=new TextBox{Text=LoadModel(),BorderStyle=BorderStyle.None,Dock=DockStyle.Fill,
                AccessibleName="Model ID",Margin=new Padding(0,0,0,10)};
            var modelField=ReflexCore.Diagnostics.HostedChrome.Field(modelInput);
            modelField.Dock=DockStyle.Top;
            model.Controls.Add(modelField);
            AddHostedAction(HostedActions(model),"Save model",SaveModel);
            var connection=HostedSection(ai,"Connection");
            HostedLabel(connection,"The test makes one OpenAI API request and may incur a charge.");
            AddHostedAction(HostedActions(connection),"Test API connection",TestApiConnection,true);
            apiTestText=HostedLabel(connection,"Connection untested.");
            WrapHostedSections(game);
            WrapHostedSections(ai);
            timer=new System.Windows.Forms.Timer();timer.Interval=950;
            timer.Tick+=(sender,args)=>{
                if(studioEndpoint!=null && studio!=null && studioEndpoint.Consume(SupervisorCommand.Exit)){
                    studio.Close();return;
                }
                UpdateStatus();
                if(studioEndpoint!=null && studio!=null){
                    if(studioEndpoint.Consume(SupervisorCommand.Models))studio.RestorePage(tabs.TabPages.IndexOf(modelsTab));
                    if(studioEndpoint.Consume(SupervisorCommand.Diagnostics))studio.RestorePage(tabs.TabPages.IndexOf(diagnosticsTab));
                    if(studioEndpoint.Consume(SupervisorCommand.Agent))studio.RestorePage(tabs.TabPages.IndexOf(agent));
                    if(studioEndpoint.Consume(SupervisorCommand.Overview))studio.RestorePage(8);
                    if(studioEndpoint.Consume(SupervisorCommand.Shelf))studio.ShowShelfWidget();
                }
            };timer.Start();Disposed+=delegate{timer.Dispose();};UpdateStatus();
        }
        static void WrapHostedSections(TabPage page)
        {
            var stack=page.Controls[0];
            page.Controls.Remove(stack);
            page.AutoScroll=false;
            page.Controls.Add(new ReflexCore.Diagnostics.HostedScrollPanel(stack));
        }
        TableLayoutPanel HostedSection(TabPage page,string title)
        {
            if(page.Controls.Count==0){
                page.Padding=new Padding(16,12,16,12);
                var sections=new TableLayoutPanel{Dock=DockStyle.Top,AutoSize=true,AutoSizeMode=AutoSizeMode.GrowAndShrink,ColumnCount=1,RowCount=0};
                sections.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
                page.Controls.Add(sections);
            }
            var stack=(TableLayoutPanel)page.Controls[0];
            var card=new TableLayoutPanel{Dock=DockStyle.Top,AutoSize=true,AutoSizeMode=AutoSizeMode.GrowAndShrink,ColumnCount=1,RowCount=0,
                Padding=new Padding(14,11,14,9),Margin=new Padding(0,0,0,10),BackColor=surface};
            card.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
            card.Tag=new Action<Color,Color,Color>((fill,ink,outline)=>{card.BackColor=fill;card.ForeColor=ink;});
            stack.Controls.Add(card);
            var heading=HostedLabel(card,title);
            heading.Font=new Font(Font.FontFamily,12,FontStyle.Bold);
            return card;
        }
        Label HostedLabel(TableLayoutPanel section,string value)
        {
            var label=new Label{Text=value,AutoSize=true,Dock=DockStyle.Fill,Margin=new Padding(0,0,0,8),BackColor=Color.Transparent};
            section.Controls.Add(label);
            return label;
        }
        static FlowLayoutPanel HostedActions(TableLayoutPanel section)
        {
            var row=new FlowLayoutPanel{Dock=DockStyle.Top,AutoSize=true,AutoSizeMode=AutoSizeMode.GrowAndShrink,
                WrapContents=false,Margin=new Padding(0),BackColor=Color.Transparent};
            section.Controls.Add(row);
            return row;
        }
        void AddHostedAction(FlowLayoutPanel row,string caption,Action action,bool primary=false,bool danger=false)
        {
            var button=new ReflexCore.Diagnostics.HostedAction(caption,primary,danger){AutoSize=true};
            button.Click+=delegate{try{action();}catch(Exception error){MessageBox.Show(error.Message,"ReflexCore",MessageBoxButtons.OK,MessageBoxIcon.Warning);}};
            row.Controls.Add(button);
        }
        void TestApiConnection()
        {
            if(!File.Exists(Path.Combine(root,"data","secrets","openai_key.dpapi")))
                throw new Exception("Save an API key first.");
            if(MessageBox.Show("Send one billable API request containing a small game map?\n\nThe API key stays out of the display and log.",
                "ReflexCore / API test",MessageBoxButtons.YesNo,MessageBoxIcon.Question)!=DialogResult.Yes)return;
            if(Interlocked.CompareExchange(ref apiTestBusy,1,0)!=0)return;
            apiTestText.Text="Sending one OpenAI API test request…";
            ThreadPool.QueueUserWorkItem(delegate(object unused){
                string result;
                try
                {
                    if(!IsServerUp())throw new Exception("The local Citadel server is unavailable. Start it from Citadel Lab.");
                    var req=(HttpWebRequest)WebRequest.Create("http://127.0.0.1:39771/api/plan");
                    req.Method="POST";req.ContentType="application/json";req.Timeout=45000;req.ReadWriteTimeout=45000;
                    req.Headers["Origin"]="http://127.0.0.1:39771";
                    string payload="{\"mission\":\"destroy-core\",\"instructions\":\"Connectivity test. Return a short valid game strategy.\",\"state\":{\"mission\":\"destroy-core\",\"budget\":260,\"buildings\":[{\"type\":\"core\",\"hp\":480},{\"type\":\"tower\",\"hp\":160}]}}";
                    byte[] body=Encoding.UTF8.GetBytes(payload);req.ContentLength=body.Length;
                    using(var stream=req.GetRequestStream())stream.Write(body,0,body.Length);
                    string reply;
                    using(var response=(HttpWebResponse)req.GetResponse())
                    using(var rd=new StreamReader(response.GetResponseStream()))reply=rd.ReadToEnd();
                    if(!Regex.IsMatch(reply,"\"ok\"\\s*:\\s*true") || !Regex.IsMatch(reply,"\"plan\"\\s*:"))
                        throw new Exception("The server received a response without a confirmed OpenAI plan. Check the model, API key, and billing.");
                    result="API request succeeded. Review the returned plan in Citadel.";
                }
                catch(WebException ex){result="API ERROR — "+(ex.Response is HttpWebResponse ? "HTTP "+(int)((HttpWebResponse)ex.Response).StatusCode : "network error")+". Check the API key, model, and billing.";}
                catch(Exception ex){result="API ERROR — "+ex.Message;}
                finally{Interlocked.Exchange(ref apiTestBusy,0);}
                try{if(!IsDisposed&&IsHandleCreated)BeginInvoke((Action)(()=>{apiTestText.Text=result;}));}catch{}
            });
        }
        TabPage Page(string name,TabControl tabs){var p=new ThemedTabPage(name){BackColor=bg,ForeColor=text,AutoScroll=true};tabs.TabPages.Add(p);return p;}
        Label Header(string value,int x,int y){return new Label{Text=value,Font=new Font("Consolas",17,FontStyle.Bold),ForeColor=accent,Location=new Point(x,y),AutoSize=true};}
        Label Info(string value,int x,int y,int width){return new Label{Text=value,Location=new Point(x,y),Width=width,Height=62,ForeColor=muted,Font=new Font("Segoe UI",10),AutoSize=false};}
        Button AddButton(System.Windows.Forms.Control parent,string caption,int x,int y,int w,int h,Action action,bool prominent)
        {
            var b=new Button{Text=caption,Location=new Point(x,y),Size=new Size(w,h),FlatStyle=FlatStyle.Flat,Font=new Font("Segoe UI",10,FontStyle.Bold),BackColor=prominent?Color.FromArgb(36,72,48):surface,ForeColor=prominent?accent:text};
            b.FlatAppearance.BorderColor=prominent?accent:Color.FromArgb(49,90,80);
            b.Click+=(s,e)=>{try{action();}catch(Exception exc){MessageBox.Show(exc.Message,"ReflexCore",MessageBoxButtons.OK,MessageBoxIcon.Warning);}};
            parent.Controls.Add(b);
            return b;
        }
        static bool LoadBackgroundMode(string path)
        {
            try { return File.Exists(path) && File.ReadAllText(path).Trim()=="background"; }
            catch(IOException) { return false; }
            catch(UnauthorizedAccessException) { return false; }
        }
        static bool SaveBackgroundMode(string path,bool background)
        {
            var staging=path+"."+Guid.NewGuid().ToString("N")+".tmp";
            try {
                Directory.CreateDirectory(Path.GetDirectoryName(path));
                File.WriteAllText(staging,background?"background":"active");
                if(File.Exists(path))File.Replace(staging,path,null);
                else File.Move(staging,path);
                return true;
            } catch(IOException) { return false; }
              catch(UnauthorizedAccessException) { return false; }
            finally {
                try { File.Delete(staging); }
                catch(IOException) {}
                catch(UnauthorizedAccessException) {}
            }
        }
        ReflexCore.Studio.StudioQueueRow[] ReadStudioQueue()
        {
            return queue.Snapshot().Select(row=>MapStudioRow(row)).ToArray();
        }

        // A retained report can preserve counts and independently verified
        // effects even when the workflow was cancelled. A completed folder
        // verdict is a separate claim, matching the MCP retained-result gate.
        // This is presentation only; report readback and continuation checks
        // remain independent and unchanged.
        static string HandoffEvidence(ReflexCore.Bridge.QueueEntry row,bool detail)
        {
            var receipt=row.Receipt;
            var summary=receipt==null?null:receipt.handoff;
            if(summary==null)return null;
            // QueueStore validates the retained receipt before exposing a row.
            bool completed=row.Task=="handoff" && row.State=="completed" && row.Verification=="verified" &&
                receipt.task_id==row.Id && receipt.run_id==row.Id && receipt.stage=="handoff" &&
                receipt.outcome=="verified" && receipt.verification=="verified" && receipt.reason=="disk_readback" &&
                receipt.metrics!=null && receipt.metrics.model_calls==0 && summary.IsComplete() &&
                summary.changed==0 && summary.unreadable==0;
            string title=completed?(detail?"":"Folder verdict: ")+(summary.ready?"Ready":"Needs attention"):
                "Recorded folder counts · no completed verdict";
            return title+(detail?" · ":"\n")+summary.present+(detail?" found · ":" present · ")+summary.missing+
                " missing · "+summary.mismatched+(detail?" checksum mismatches · ":" checksums mismatched · ")+
                summary.unreadable+" unreadable · "+summary.changed+" changed";
        }

        static ReflexCore.Studio.StudioQueueRow MapStudioRow(ReflexCore.Bridge.QueueEntry row)
        {
            var receipt=row.Receipt;
            bool pending=row.State=="pending",
                verified=row.State=="completed" && row.Verification=="verified" && receipt!=null && receipt.outcome=="verified";
            bool cancelledEffectVerified=row.State=="cancelled" && row.Reason=="cancelled_effect_verified";
            bool approved=pending && row.ApprovalRecorded;
            string task=row.Task=="composition"?"Compose text":row.Task=="uia-background"?"UI Automation (background)":
                row.Task=="uia"?"UI Automation":row.Task=="notepad"?"Notepad":row.Task=="visual"?"Notepad + model":
                row.Task=="handoff"?"Verify a Handoff Folder":row.Task=="rename"?"Rename Extensions":"Local task";
            string status=pending?(approved || (row.SubmissionMode=="RUN" && row.Task!="handoff" && row.Task!="composition")?"Queued":"Awaiting approval"):
                row.State=="running"?(row.Progress!=null && (row.Progress.Contains("artifact.verify_saved_text") ||
                    row.Progress.Contains("artifact.verify_derived"))?"Verifying":"Executing"):
                row.State=="stopping"?"Stopping":row.State=="completed"?(verified?"Verified":"Completed without verification"):
                row.State=="cancelled"?"Cancelled":row.State=="interrupted"?"Interrupted":"Failed";
            if(receipt!=null && receipt.outcome=="partial")status="Partial";
            if(row.Verification=="unknown")status+=" · effect unknown";
            if(cancelledEffectVerified)status+=" · effect verified";
            DateTime submitted;
            string time=DateTime.TryParseExact(row.Id.Substring(0,17),"yyyyMMddHHmmssfff",
                System.Globalization.CultureInfo.InvariantCulture,System.Globalization.DateTimeStyles.AssumeUniversal |
                System.Globalization.DateTimeStyles.AdjustToUniversal,out submitted)?submitted.ToLocalTime().ToString("dd MMM HH:mm"):"";
            string evidence=verified || cancelledEffectVerified?"Independent verification recorded.":pending?"Awaiting execution. No result yet.":
                row.State=="running" || row.State=="stopping"?"No terminal result yet.":"No independent result available.";
            if(receipt!=null && receipt.handoff!=null){
                evidence=HandoffEvidence(row,false);
            } else if(receipt!=null && receipt.published_outputs.HasValue)evidence+="\n"+receipt.published_outputs.Value+" published copies.";
            else if(receipt!=null && receipt.renamed.HasValue)evidence+="\n"+receipt.renamed.Value+" files renamed.";
            return new ReflexCore.Studio.StudioQueueRow{Id=row.Id,Task=task,Status=status,State=row.State,
                Verification=row.Verification,Evidence=evidence,Progress=row.Progress,Updated=time,Approve=pending && !approved,
                Cancel=pending || row.State=="running"};
        }

        ReflexCore.Studio.StudioQueueRow InspectStudioQueue(string id)
        {
            var row=queue.ExactTask(id);
            if(row==null)return null;
            var item=MapStudioRow(row);
            if(row.Task=="handoff" && row.Receipt!=null && row.Receipt.handoff!=null){
                var link=queue.ReadFolderResult(id);
                item.Report=link!=null && FolderWorkflow.MatchesReport(link.report,row.Receipt);
                item.Continue=FolderWorkflow.CanContinue(row.Receipt,link,item.Report);
                if(!item.Report)item.Evidence+="\nSaved report unavailable or changed. Recorded result only.";
            }
            if(row.Task=="composition" && row.State=="interrupted"){
                string summary=queue.InterruptedOutputSummary(id);
                item.Evidence=summary??"No verified file check at restart. Check the destination before starting again.";
                if(summary!=null)item.Status="Interrupted · review files";
            }
            if(row.Task=="rename" && row.State=="interrupted"){
                int? confirmed=ExtensionRename.ConfirmedCount(id);
                item.Evidence=confirmed.HasValue?confirmed.Value+" changes confirmed by the rename journal.":"Completion count unavailable.";
            }
            return item;
        }

        static string DecisionNotice(QueueDecision decision,string accepted,string changed)
        {
            if(decision==QueueDecision.Busy)return "The task is busy. Nothing was requested. Try again on this task.";
            return decision==QueueDecision.Applied?accepted:changed;
        }

        string StudioQueueCommand(string id,string command)
        {
            if(command=="approve"){
                if(!HasSupervisor())return "This installation's task supervisor is unavailable.";
                try {
                    var check=queue.ReviewHandoff(id);
                    if(check!=null){
                        string review="Check this folder and create a new report?"+Environment.NewLine+Environment.NewLine+
                            "Folder: "+check.Folder+Environment.NewLine+"Checklist: "+check.Checklist+Environment.NewLine+
                            "Report: "+check.Report+Environment.NewLine+"Checklist SHA-256: "+check.ChecklistSha256;
                        if(MessageBox.Show(DialogOwner,review,"Approve folder check",MessageBoxButtons.OKCancel,
                            MessageBoxIcon.Question,MessageBoxDefaultButton.Button2)!=DialogResult.OK)return "Approval cancelled.";
                        if(!HasSupervisor())return "This installation's task supervisor is unavailable.";
                        return DecisionNotice(queue.DecideHandoff(id,check),"Approved this folder check.","The check changed. Review it again.");
                    }
                    var reviewed=queue.ReviewComposition(id);
                    if(reviewed!=null){
                        if(MessageBox.Show(DialogOwner,CompositionReview(reviewed),"Approve composition",MessageBoxButtons.OKCancel,MessageBoxIcon.Question)!=DialogResult.OK)
                            return "Approval cancelled.";
                        if(!HasSupervisor())return "This installation's task supervisor is unavailable.";
                        return DecisionNotice(queue.DecideComposition(id,reviewed),"Approved this composition.","Request changed. Review it again.");
                    }
                    return DecisionNotice(queue.DecideRequest(id,command),"Request sent to the task supervisor.",
                        "This request is unavailable or changed. Cancel an outdated request and submit it again.");
                }catch(IOException){return "Request unavailable or already approved.";}
                 catch(UnauthorizedAccessException){return "Request unavailable or already approved.";}
            }
            if(command=="cancel")return DecisionNotice(queue.DecideRequest(id,command),"Cancellation requested.","The task status has changed.");
            if(command=="report" || command=="continue"){
                var row=queue.ExactTask(id);
                var receipt=row==null || row.Task!="handoff"?null:row.Receipt;
                var link=receipt==null?null:queue.ReadFolderResult(id);
                if(link==null || !FolderWorkflow.MatchesReport(link.report,receipt))return "The verified report is unavailable.";
                if(command=="continue"){
                    if(!FolderWorkflow.CanContinue(receipt,link,true))return "This result cannot continue the workflow.";
                    ShowExtensionRename(link.old_extension,link.new_extension,link);
                }else{
                    try{Process.Start(new ProcessStartInfo("notepad.exe",((char)34)+link.report+((char)34)){UseShellExecute=false});}
                    catch(System.ComponentModel.Win32Exception){return "Could not open this report.";}
                }
                return "";
            }
            return "Unsupported queue command.";
        }

        sealed class TrayReport
        {
            public string schema {get;set;}
            public string owner {get;set;}
            public string state {get;set;}
            public int? pending {get;set;}
            public string issue {get;set;}
            public string last_issue {get;set;}
            public string last_issue_at {get;set;}
            public string status_delay_at {get;set;}
        }

        void UpdateStatus()
        {
            var tray=fixtureQueue?null:SupervisorEndpoint.Resolve(root,SupervisorRole.Tray);
            supervisorReady=fixtureQueue || tray!=null;
            try
            {
                var path=Path.Combine(root,"data","bridge","status.json");string state="waiting for status",jobs="?";
                if(tray!=null && File.Exists(path)){
                    try{
                        TrayReport report=null;
                        using(var file=new FileStream(path,FileMode.Open,FileAccess.Read,FileShare.Read|FileShare.Delete))
                        using(var reader=new StreamReader(file)){
                            if(file.Length<=2048)report=new System.Web.Script.Serialization.JavaScriptSerializer{MaxJsonLength=2048,RecursionLimit=4}.Deserialize<TrayReport>(reader.ReadToEnd());
                        }
                        if(report!=null && report.schema=="reflexcore.bridge.v1" && report.owner==tray.Generation.ToString("N")){
                            if(Regex.IsMatch(report.state??"",@"\A(ready|running|stopping|stopped|completed|failed|error)\z"))state=report.state;
                            if(report.pending>=0)jobs=report.pending.ToString();
                            if(studio!=null)studio.ObserveTrayReport(report.owner,report.issue,report.last_issue,report.last_issue_at,report.status_delay_at);
                        }
                    }catch(IOException){}catch(UnauthorizedAccessException){}catch(ArgumentException){}catch(InvalidOperationException){}
                }
                bridgeText.Text=supervisorReady?"BRIDGE: "+state.ToUpperInvariant()+"       PENDING: "+jobs:
                    "TASK SUPERVISOR UNAVAILABLE FOR THIS INSTALLATION";
                serverStatus=File.Exists(Path.Combine(root,"data","bridge","citadel-server.json"))?File.ReadAllText(Path.Combine(root,"data","bridge","citadel-server.json")):"";
                serverText.Text=serverStatus.Contains("\"running\"")?"Running on 127.0.0.1:39771":"Server stopped";
                modelText.Text=File.Exists(Path.Combine(root,"data","secrets","openai_key.dpapi"))?"API key configured":"API key not configured";
            }catch{}
        }
        string PowerShellExe(){return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.System),@"WindowsPowerShell\v1.0\powershell.exe");}
        static string CompositionReview(string json){
            var value=new System.Web.Script.Serialization.JavaScriptSerializer().Deserialize<ReflexCore.Bridge.CompositionInput>(json);
            var chain=value.goal=="editor.derive_chain";
            return "Editor: "+value.editor+Environment.NewLine+
                "1. Create the source document.   2. Verify the saved text."+Environment.NewLine+
                "3. Append "+new System.Web.Script.Serialization.JavaScriptSerializer().Serialize(value.suffix)+Environment.NewLine+
                "4. Verify and publish: "+value.destination+
                (chain?Environment.NewLine+"5. Append "+new System.Web.Script.Serialization.JavaScriptSerializer().Serialize(value.second_suffix)+Environment.NewLine+
                "6. Verify and publish: "+value.second_destination:"")+Environment.NewLine+Environment.NewLine+
                "Permissions: create source, read and verify, consume snapshot, derive, publish. Existing files are protected."+Environment.NewLine+
                "Graph v1 · 60 seconds · 8192 bytes per copy";
        }
        void ComposeText(){
            var theme=ReflexThemeCatalog.Load();
            using(var dialog=new Form{Text="Compose a text copy",StartPosition=FormStartPosition.CenterParent,ClientSize=new Size(540,290),BackColor=theme.Bg,ForeColor=theme.Text}){
                var rows=new FlowLayoutPanel{Dock=DockStyle.Fill,FlowDirection=FlowDirection.TopDown,WrapContents=false,Padding=new Padding(12)};
                dialog.Controls.Add(rows);
                var editor=new ComboBox{Width=490,DropDownStyle=ComboBoxStyle.DropDownList};
                editor.Items.AddRange(new object[]{"winforms-background","winforms","notepad"});editor.SelectedIndex=0;
                var chain=new CheckBox{Text="Create a second copy from the verified first copy",AutoSize=true};
                var first=new TextBox{Width=490};var second=new TextBox{Width=490,Enabled=false};
                chain.CheckedChanged+=delegate{second.Enabled=chain.Checked;};
                rows.Controls.Add(new Label{Text="Source editor",AutoSize=true});rows.Controls.Add(editor);rows.Controls.Add(chain);
                rows.Controls.Add(new Label{Text="Text to append to the first copy",AutoSize=true});rows.Controls.Add(first);
                rows.Controls.Add(new Label{Text="Additional text for the second copy",AutoSize=true});rows.Controls.Add(second);
                var submit=new Button{Text="Choose destinations and queue for review",Width=490,Height=34,BackColor=theme.Card,ForeColor=theme.Text};
                rows.Controls.Add(submit);
                submit.Click+=delegate{
                    using(var save=new System.Windows.Forms.SaveFileDialog{Filter="Text files (*.txt)|*.txt",Title="Choose a new first copy"}){
                        if(save.ShowDialog(dialog)!=DialogResult.OK)return;
                        var input=new ReflexCore.Bridge.CompositionInput{version=1,goal=chain.Checked?"editor.derive_chain":"editor.derive_copy",editor=(string)editor.SelectedItem,destination=save.FileName,suffix=first.Text};
                        if(chain.Checked){save.Title="Choose a new second copy in the same folder";save.FileName="";if(save.ShowDialog(dialog)!=DialogResult.OK)return;input.second_destination=save.FileName;input.second_suffix=second.Text;}
                        try{queue.SubmitComposition(input);dialog.Close();MessageBox.Show(DialogOwner,"Select the pending composition in Queue & History and choose Approve selected.","Composition queued");}
                        catch(Exception){MessageBox.Show(dialog,"Check both suffixes and select distinct new .txt files in one folder.","Invalid composition");}
                    }
                };
                dialog.ShowDialog(DialogOwner);
            }
        }
        void ShowSkillLibrary()
        {
            var theme=ReflexThemeCatalog.Load();
            var rows=new System.Collections.Generic.Dictionary<string,string>();
            using(var dialog=new Form {Text="Skill library",StartPosition=FormStartPosition.CenterParent,
                ClientSize=new Size(860,480),MinimumSize=new Size(650,390),BackColor=theme.Bg,ForeColor=theme.Text})
            using(var grid=new DataGridView {Dock=DockStyle.Fill,ReadOnly=true,RowHeadersVisible=false,
                AllowUserToAddRows=false,AllowUserToDeleteRows=false,MultiSelect=false,
                AutoSizeColumnsMode=DataGridViewAutoSizeColumnsMode.Fill,EnableHeadersVisualStyles=false,
                SelectionMode=DataGridViewSelectionMode.FullRowSelect,BackgroundColor=theme.Bg,
                GridColor=theme.Track,BorderStyle=BorderStyle.None})
            {
                grid.Columns.Add("skill","Skill ID");
                grid.Columns.Add("version","Version");
                grid.Columns.Add("category","Category");
                grid.Columns.Add("environment","Environment");
                grid.Columns.Add("samples","Verified / samples");
                grid.ColumnHeadersDefaultCellStyle.BackColor=theme.Card;
                grid.ColumnHeadersDefaultCellStyle.ForeColor=theme.Text;
                grid.DefaultCellStyle.BackColor=theme.Bg;
                grid.DefaultCellStyle.ForeColor=theme.Text;
                grid.DefaultCellStyle.SelectionBackColor=theme.Accent;
                grid.DefaultCellStyle.SelectionForeColor=theme.OnAccent;
                grid.AlternatingRowsDefaultCellStyle.BackColor=theme.Card;
                grid.RowTemplate.Height=29;
                var summary=new Label {Dock=DockStyle.Top,Height=40,Padding=new Padding(12,10,8,4),
                    Text="Loading skills and saved movement observations...",ForeColor=theme.Sub};
                var detail=new Label {Dock=DockStyle.Bottom,Height=116,Padding=new Padding(12,8,8,4),BackColor=theme.Card};
                dialog.Controls.Add(grid);
                dialog.Controls.Add(detail);
                var chooseData=new Button {Dock=DockStyle.Right,Width=174,Text="Choose installation",FlatStyle=FlatStyle.Flat,
                    BackColor=theme.Card,ForeColor=theme.Text};
                chooseData.FlatAppearance.BorderColor=theme.Track;
                var header=new Panel {Dock=DockStyle.Top,Height=40};
                summary.Dock=DockStyle.Fill;
                header.Controls.Add(summary);
                header.Controls.Add(chooseData);
                var compose=new Button{Dock=DockStyle.Right,Width=130,Text="Compose text",FlatStyle=FlatStyle.Flat,BackColor=theme.Card,ForeColor=theme.Text};
                compose.Click+=delegate{ComposeText();};header.Controls.Add(compose);
                dialog.Controls.Add(header);
                grid.SelectionChanged+=delegate {
                    detail.Text="";
                    if(grid.SelectedRows.Count!=1)return;
                    var selected=grid.SelectedRows[0];
                    string id=Convert.ToString(selected.Cells["skill"].Value),description;
                    if(rows.TryGetValue(id+"/"+selected.Cells["environment"].Value,out description) ||
                       rows.TryGetValue(id,out description))detail.Text=description;
                };
                Action<string> load=async delegate(string installation) {
                    chooseData.Enabled=false;
                    grid.Rows.Clear();
                    rows.Clear();
                    summary.Text="Loading skills and saved movement observations...";
                    try
                    {
                        string json=await System.Threading.Tasks.Task.Run(()=>ReadSkillRegistry(installation));
                        if(dialog.IsDisposed)return;
                        var serializer=new System.Web.Script.Serialization.JavaScriptSerializer {MaxJsonLength=262144};
                        var report=serializer.Deserialize<SkillLibraryReport>(json);
                        if(report==null || report.skills==null || report.bounded_replay_statistics==null)
                            throw new InvalidDataException();
                        foreach(var skill in report.skills)
                        {
                            rows[skill.id]="Expected effect: "+skill.effect+"   |   Verifier: "+skill.verifier+
                                Environment.NewLine+"Requires: "+String.Join(", ",skill.requires??new string[0])+
                                Environment.NewLine+"Inputs: "+String.Join(", ",skill.inputs??new string[0]);
                            if(skill.bindings!=null){
                                var evidence=new ReflexCore.Bridge.QueueStore(installation).Snapshot();
                                foreach(var binding in skill.bindings){
                                    rows[skill.id+"/"+binding.adapter]=skill.description+" · "+skill.domain+" · "+skill.status+
                                        Environment.NewLine+rows[skill.id]+Environment.NewLine+binding.backend+" v"+binding.adapter_version+
                                        (binding.background?" · supports background saves":" · needs the editor in the foreground");
                                    var count=evidence.Count(e=>e.State=="completed" && e.Receipt!=null && e.Receipt.skill!=null &&
                                        e.Receipt.skill.skill_id==skill.id && e.Receipt.skill.skill_version==skill.version &&
                                        e.Receipt.skill.adapter==binding.adapter && e.Receipt.skill.adapter_version==binding.adapter_version);
                                    grid.Rows.Add(skill.id,skill.version,skill.category,binding.adapter,count+" verified in history");
                                }
                                continue;
                            }
                            bool hasSamples=false;
                            foreach(var item in report.bounded_replay_statistics)
                            {
                                if(item.skill!=skill.id || item.version!=skill.version)continue;
                                grid.Rows.Add(skill.id,skill.version,skill.category,item.environment,
                                    item.verified_one_pulse+" / "+item.trials);
                                hasSamples=true;
                            }
                            if(!hasSamples)grid.Rows.Add(skill.id,skill.version,skill.category,"—","No samples yet");
                        }
                        summary.Text="Select a skill to inspect its requirements, editor support and verification method.";
                    }
                    catch(Exception)
                    {
                        if(!dialog.IsDisposed)summary.Text="Could not read the skill registry. Check the build or try another installation.";
                    }
                    finally { if(!dialog.IsDisposed)chooseData.Enabled=true; }
                };
                chooseData.Click+=delegate {
                    using(var folder=new FolderBrowserDialog {Description="Choose the ReflexCore installation that contains your skill memory.",
                        ShowNewFolderButton=false})
                    {
                        if(folder.ShowDialog(dialog)!=DialogResult.OK)return;
                        if(!File.Exists(Path.Combine(folder.SelectedPath,"data","private","goal-memory-v1.sqlite3")))
                        {
                            MessageBox.Show(dialog,"This folder does not contain ReflexCore skill memory.","Skill library");
                            return;
                        }
                        load(folder.SelectedPath);
                    }
                };
                dialog.Shown+=delegate {load(root);};
                using(var icon=Icon==null?null:(Icon)Icon.Clone())
                {
                    if(icon!=null)dialog.Icon=icon;
                    dialog.ShowDialog();
                }
            }
        }

        ReflexCore.Studio.StudioSkillCatalog ReadStudioSkillCatalog()
        {
            var serializer=new JavaScriptSerializer {MaxJsonLength=262144};
            var report=serializer.Deserialize<SkillLibraryReport>(ReadSkillRegistry(root));
            if(report==null || report.skills==null || report.compositions==null)
                throw new InvalidDataException("Invalid skill registry.");
            return new ReflexCore.Studio.StudioSkillCatalog {
                Admission=report.fixture_admission,
                Experience=report.fixture_experience,
                Packages=report.sdk_packages,
                Skills=report.skills.Take(128).Select(s=>new ReflexCore.Studio.StudioSkill {
                    Name=s.id, Category=s.category, Description=s.description, Version=s.version, Effect=s.effect,
                    Verifier=s.verifier, Inputs=s.inputs, Requirements=s.requires,
                    Adapters=(s.bindings??new SkillLibraryBinding[0]).Select(b=>b.adapter+" · "+b.backend+
                        (b.background?" · background":" · foreground")).ToArray()
                }).ToArray(),
                Flows=report.compositions.Where(f=>f!=null && f.steps!=null &&
                    f.steps.Length>=2 && f.steps.Length<=8 && f.steps.All(step=>step!=null)).Take(8).ToArray()
            };
        }

        string ReadSkillRegistry(string installation)
        {
            var start=new ProcessStartInfo(Path.Combine(root,"target","release","reflexcore.exe"),"learning registry")
            {WorkingDirectory=installation,CreateNoWindow=true,UseShellExecute=false,RedirectStandardOutput=true};
            using(var child=Process.Start(start))
            {
                var output=child.StandardOutput.ReadToEndAsync();
                if(!child.WaitForExit(5000))
                {
                    if(!child.HasExited)child.Kill();
                    throw new TimeoutException();
                }
                if(child.ExitCode!=0)throw new InvalidDataException();
                return output.GetAwaiter().GetResult();
            }
        }

        sealed class SkillLibraryReport
        {
            public ReflexCore.Studio.StudioFixtureAdmission fixture_admission {get;set;}
            public ReflexCore.Studio.StudioFixtureExperience fixture_experience {get;set;}
            public ReflexCore.Studio.StudioSdkCatalog sdk_packages {get;set;}
            public SkillLibraryEntry[] skills {get;set;}
            public ReflexCore.Studio.StudioSkillFlow[] compositions {get;set;}
            public SkillLibrarySample[] bounded_replay_statistics {get;set;}
        }

        sealed class SkillLibraryEntry
        {
            public string description {get;set;}
            public string domain {get;set;}
            public string status {get;set;}
            public SkillLibraryBinding[] bindings {get;set;}
            public string id {get;set;}
            public int version {get;set;}
            public string category {get;set;}
            public string effect {get;set;}
            public string verifier {get;set;}
            public string[] requires {get;set;}
            public string[] inputs {get;set;}
        }

        sealed class SkillLibraryBinding
        {
            public string adapter {get;set;}
            public int adapter_version {get;set;}
            public string backend {get;set;}
            public bool background {get;set;}
        }
        sealed class SkillLibrarySample
        {
            public string skill {get;set;}
            public int version {get;set;}
            public string environment {get;set;}
            public int trials {get;set;}
            public int verified_one_pulse {get;set;}
        }

        [DllImport("user32.dll")]
        static extern bool AllowSetForegroundWindow(int processId);
        readonly HashSet<string> openingWindows=new HashSet<string>();
        void OpenOfflineTool(string file,string arguments)
        {
            string path=Path.Combine(root,"tools",file);
            if(!File.Exists(path))throw new IOException("The selected offline tool is unavailable.");
            bool unique=file=="ReflexCore-SharedControl.ps1" || (arguments=="" && (file=="ReflexCore-ReflexVision.ps1" || file=="ReflexCore-CS16Lobby.ps1"));
            if(unique){lock(openingWindows){if(!openingWindows.Add(file))return;}}
            var settings=new ProcessStartInfo {
                FileName=PowerShellExe(),
                Arguments="-NoProfile -STA -ExecutionPolicy Bypass -File \""+path+"\" "+arguments,
                WorkingDirectory=root,UseShellExecute=false,CreateNoWindow=true,
                RedirectStandardError=true,RedirectStandardOutput=true
            };
            ThreadPool.QueueUserWorkItem(delegate {
                bool failed;
                try{
                    using(var child=Process.Start(settings)){
                        if(unique)AllowSetForegroundWindow(child.Id);
                        child.BeginErrorReadLine();
                        child.BeginOutputReadLine();
                        child.WaitForExit();
                        failed=child.ExitCode!=0;
                    }
                }catch{failed=true;}
                finally{if(unique){lock(openingWindows){openingWindows.Remove(file);}}}
                if(failed && !IsDisposed && IsHandleCreated){
                    try{BeginInvoke((Action)delegate {
                        MessageBox.Show("The local tool could not start. For game capture, check the selected client and its local match.",
                            "ReflexCore",MessageBoxButtons.OK,MessageBoxIcon.Warning);
                    });}catch(InvalidOperationException){}
                }
            });
        }
        void StartServer()
        {
            if(IsServerUp())return;
            string script=Path.Combine(root,"tools","ReflexGame-Server.ps1");
            var psi=new ProcessStartInfo{FileName=PowerShellExe(),Arguments="-NoLogo -NoProfile -ExecutionPolicy Bypass -File \""+script+"\"",WorkingDirectory=root,UseShellExecute=false,CreateNoWindow=true,WindowStyle=ProcessWindowStyle.Hidden};
            Process.Start(psi);for(int i=0;i<25;i++){Thread.Sleep(120);if(IsServerUp())break;}
            if(!IsServerUp())throw new Exception("Game server failed to start. Check data/bridge/citadel-startup-error.txt");
            UpdateStatus();
        }
        bool IsServerUp()
        {
            try{var req=(HttpWebRequest)WebRequest.Create("http://127.0.0.1:39771/health");req.Timeout=350;using(var response=(HttpWebResponse)req.GetResponse())return response.StatusCode==HttpStatusCode.OK;}catch{return false;}
        }
        void StopServer()
        {
            if(!IsServerUp())return;
            string f=Path.Combine(root,"data","bridge","citadel-stop.flag");File.WriteAllText(f,"stop");
            try{var req=(HttpWebRequest)WebRequest.Create("http://127.0.0.1:39771/health");req.Timeout=700;using(var r=req.GetResponse()){} }catch{}
            Thread.Sleep(350);UpdateStatus();
        }
        void OpenGameTool(string operation)
        {
            if(operation!=null && System.Text.RegularExpressions.Regex.IsMatch(operation,
                @"\Alab:[a-f0-9]{32}\.[a-f0-9]{32}\.[a-f0-9]{64}\z"))
            {
                OpenOfflineTool("ReflexCore-SharedControl.ps1","-PracticeBinding "+operation.Substring(4));
                return;
            }
            switch(operation)
            {
                case "lobby": OpenOfflineTool("ReflexCore-CS16Lobby.ps1",""); break;
                case "vision": OpenOfflineTool("ReflexCore-ReflexVision.ps1",""); break;
                case "close-vision": OpenOfflineTool("ReflexCore-ReflexVision.ps1","-Action Stop"); break;
                case "practice": OpenOfflineTool("ReflexCore-CS16Practice.ps1",""); break;
                case "match": OpenOfflineTool("ReflexCore-CS16Practice.ps1","-AutoStart -Match"); break;
                case "replays": OpenOfflineTool("ReflexCore-CS16Practice.ps1","-BrowseReplays"); break;
                case "recordings":
                    string folder=Directory.CreateDirectory(Path.Combine(root,"data","replays","cs16")).FullName;
                    Process.Start("explorer.exe","\""+folder+"\""); break;
                default: throw new InvalidOperationException("Unknown local game tool.");
            }
        }
        void OpenGame()
        {
            StartServer();string chrome="";
            foreach(string path in new string[]{Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles),@"Google\Chrome\Application\chrome.exe"),Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86),@"Google\Chrome\Application\chrome.exe"),Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),@"Google\Chrome\Application\chrome.exe")}){if(File.Exists(path)){chrome=path;break;}}
            if(chrome.Length==0){object p=Registry.GetValue(@"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\chrome.exe","",null);if(p!=null&&File.Exists(Convert.ToString(p)))chrome=Convert.ToString(p);}
            if(chrome.Length>0)Process.Start(chrome,"http://127.0.0.1:39771/");
            else Process.Start("http://127.0.0.1:39771/");
        }
        bool HasSupervisor()
        {
            return fixtureQueue || SupervisorEndpoint.Resolve(root,SupervisorRole.Tray)!=null;
        }
        void StopOwnedTask()
        {
            if(fixtureQueue)return;
            var owner=SupervisorEndpoint.Resolve(root,SupervisorRole.Tray);
            if(owner==null || !owner.Request(SupervisorCommand.Stop))
                MessageBox.Show(DialogOwner,"This installation's task supervisor is unavailable.", "ReflexCore Studio");
        }
        void PreviewFolderRequest(string request)
        {
            string from, to;
            string[] steps;
            if(FolderWorkflow.TryBuild(request,out steps,out from,out to)){
                if(MessageBox.Show(DialogOwner,"1. Verify the required files.\n2. Preview extension changes in the same folder if the result is Ready.",
                    "Review two-step task",MessageBoxButtons.OKCancel,MessageBoxIcon.Information)==DialogResult.OK)
                    SelectHandoff(steps,from,to);
                return;
            }
            if(ExtensionRename.TryParse(request,out from,out to)){
                ShowExtensionRename(from,to);
                return;
            }

            string[] draft;
            var state=HandoffDraft.Build(request,out draft);
            if(state==HandoffDraftState.Draft) SelectHandoff(draft);
            else MessageBox.Show(DialogOwner,state==HandoffDraftState.OutsideScope
                ? "Use relative file paths inside the selected folder."
                : "Specify exact filenames or an extension. Example: Change extensions to .log.",
                "Folder actions");
        }

        void ShowExtensionRename(string source,string destination,ReflexCore.Bridge.FolderResultLink guard=null)
        {
            using(var folder=new FolderBrowserDialog{Description="Select the folder whose files you want to rename"}){
                if(guard==null && folder.ShowDialog(DialogOwner)!=DialogResult.OK)return;
                string selectedFolder=guard==null?folder.SelectedPath:guard.folder;
                using(var dialog=new Form{Text="Change file extensions",StartPosition=FormStartPosition.CenterParent,
                    ClientSize=new Size(640,460),BackColor=BackColor,ForeColor=ForeColor,MinimizeBox=false,MaximizeBox=false}){
                    var settings=new TableLayoutPanel{Dock=DockStyle.Top,Height=86,ColumnCount=2,RowCount=3};
                    settings.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,50));
                    settings.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,50));
                    var from=new TextBox{Dock=DockStyle.Fill,Text=source,AccessibleName="Old extension filter"};
                    var to=new TextBox{Dock=DockStyle.Fill,Text=destination,AccessibleName="New extension"};
                    settings.Controls.Add(new Label{Text="Old extension (optional)",AutoSize=true},0,0);
                    settings.Controls.Add(new Label{Text="New extension",AutoSize=true},1,0);
                    settings.Controls.Add(from,0,1);settings.Controls.Add(to,1,1);
                    var explained=new Label{Text="Only files in this folder are renamed. Contents stay the same.",AutoSize=true};
                    settings.Controls.Add(explained,0,2);settings.SetColumnSpan(explained,2);
                    var list=new ListView{Dock=DockStyle.Fill,View=View.Details,AccessibleName="Proposed renames",
                        BackColor=BackColor,ForeColor=ForeColor};
                    list.Columns.Add("Current filename",300);list.Columns.Add("New filename",300);
                    var status=new Label{Dock=DockStyle.Bottom,Height=44};
                    var actions=new FlowLayoutPanel{Dock=DockStyle.Bottom,Height=40};
                    var inspect=new Button{Text="Preview",AutoSize=true};
                    var apply=new Button{Text="Rename files",AutoSize=true,Enabled=false};
                    var history=new Button{Text="Open rename logs",AutoSize=true};
                    history.Click+=delegate {
                        string directory=ExtensionRename.JournalDirectory;
                        if(!Directory.Exists(directory)){ status.Text="No rename logs yet.";return; }
                        try{Process.Start(new ProcessStartInfo{FileName=directory,UseShellExecute=true});}
                        catch(System.ComponentModel.Win32Exception){status.Text="Could not open the rename log folder."; }
                    };
                    actions.Controls.Add(inspect);actions.Controls.Add(apply);actions.Controls.Add(history);
                    ExtensionRename plan=null;
                    EventHandler reset=delegate { plan=null;apply.Enabled=false;list.Items.Clear();status.Text=""; };
                    from.TextChanged+=reset;to.TextChanged+=reset;
                    inspect.Click+=delegate {
                        reset(this,EventArgs.Empty);
                        try{
                            plan=ExtensionRename.Preview(selectedFolder,from.Text,to.Text);
                            list.Items.AddRange(plan.Entries.Select(entry=>new ListViewItem(new[]{entry.Before,entry.After})).ToArray());
                            apply.Enabled=plan.Entries.Count>0;
                            status.Text=plan.Entries.Count==0?"No files match.":plan.Entries.Count+" files ready to rename.";
                        }catch(ArgumentException error){status.Text=error.Message;}
                         catch(IOException error){status.Text=error.Message;}
                         catch(UnauthorizedAccessException){status.Text="The folder could not be read.";}
                    };
                    apply.Click+=delegate {
                        if(plan==null || MessageBox.Show(dialog,"Rename "+plan.Entries.Count+" files as listed?",
                            "Confirm rename",MessageBoxButtons.YesNo,MessageBoxIcon.Question,MessageBoxDefaultButton.Button2)!=DialogResult.Yes)return;
                        try {
                            queue.SubmitRename(selectedFolder,from.Text,to.Text,plan.Fingerprint(),guard);
                            dialog.Close();
                            refreshQueue();
                        } catch(IOException) { status.Text="Could not queue the rename."; }
                          catch(UnauthorizedAccessException) { status.Text="Could not queue the rename."; }
                    };
                    dialog.Controls.Add(list);dialog.Controls.Add(status);dialog.Controls.Add(actions);dialog.Controls.Add(settings);
                    if(destination.Length>0)dialog.Shown+=delegate { inspect.PerformClick(); };
                    dialog.ShowDialog(DialogOwner);
                }
            }
        }

        void VerifyInlineHandoff()
        {
            string report=Path.Combine(root,"smoke-report.json");
            string checklist=Path.Combine(root,"examples","handoff-checklist.json");
            SubmitStudioHandoff(root,checklist,report);
            var entry=queue.Snapshot().FirstOrDefault(row=>row.Task=="handoff" && row.State=="pending" && row.SubmissionMode=="REVIEW");
            var link=entry==null?null:queue.ReadFolderResult(entry.Id);
            if(entry==null || File.Exists(queue.Marker(entry.Id,"approve")) || link==null || link.report!=report)
                throw new InvalidOperationException("Inline handoff did not wait for approval.");
        }
        string SubmitStudioHandoff(string folder,string checklist,string report)
        {
            if(!Directory.Exists(folder) || !File.Exists(checklist))return "Choose an existing folder and checklist.";
            if(File.Exists(report) || Directory.Exists(report))return "Choose a new report filename.";
            queue.SubmitFolderCheck(new ReflexCore.Bridge.FolderResultLink {
                folder=folder, checklist=checklist, report=report
            },false);
            refreshQueue();
            return "Added to Queue & History for approval.";
        }
        void SelectHandoff() { SelectHandoff(null); }
        void SelectHandoff(string[] draft,string source=null,string destination=null)
        {
            using(var folder=new FolderBrowserDialog { Description="Select the local handoff folder" })
            using(var list=new System.Windows.Forms.OpenFileDialog { Title="Choose a checklist or type a new checklist filename", Filter="JSON checklist|*.json", CheckFileExists=false, DefaultExt="json" })
            using(var output=new System.Windows.Forms.SaveFileDialog { Title="Choose a new report file", Filter="JSON report|*.json", FileName="handoff-report.json", OverwritePrompt=false })
            {
                try{
                    if(folder.ShowDialog(DialogOwner)!=DialogResult.OK)return;
                    string checklist;
                    string modelChecklistDigest=null;
                    if(draft!=null){
                        using(var saveList=new System.Windows.Forms.SaveFileDialog { Title="Save the checklist draft",
                            Filter="JSON checklist|*.json",FileName="handoff-checklist.json",OverwritePrompt=false }){
                            if(saveList.ShowDialog(DialogOwner)!=DialogResult.OK)return;
                            checklist=saveList.FileName;
                            if(File.Exists(checklist)){MessageBox.Show(DialogOwner,"Choose a new checklist filename.");return;}
                        }
                        if(!CreateHandoffChecklist(checklist,draft,destination==null?folder.SelectedPath:null,out modelChecklistDigest))return;
                    }else{
                        if(list.ShowDialog(DialogOwner)!=DialogResult.OK)return;
                        checklist=list.FileName;
                        if(!File.Exists(checklist) && !CreateHandoffChecklist(checklist,null,folder.SelectedPath,out modelChecklistDigest))return;
                    }
                    if(output.ShowDialog(DialogOwner)!=DialogResult.OK)return;
                    if(File.Exists(output.FileName)){MessageBox.Show(DialogOwner,"Choose a new report filename. This file already exists.");return;}
                    string digest=modelChecklistDigest;
                    if(destination!=null){
                        using(var input=File.Open(checklist,FileMode.Open,FileAccess.Read,FileShare.Read))
                        using(var sha=SHA256.Create()){
                            if(input.Length>512*1024)throw new IOException("Checklist exceeds the supported size.");
                            digest=BitConverter.ToString(sha.ComputeHash(input)).Replace("-","");
                        }
                    }
                    queue.SubmitFolderCheck(new ReflexCore.Bridge.FolderResultLink {
                        folder=folder.SelectedPath,checklist=checklist,report=output.FileName,
                        checklist_sha256=digest,old_extension=source,new_extension=destination
                    },modelChecklistDigest==null);
                    refreshQueue();
                }catch(IOException){MessageBox.Show(DialogOwner,"Could not save the checklist or submit the task.");}
                 catch(UnauthorizedAccessException){MessageBox.Show(DialogOwner,"Access was denied. Choose a writable location.");}
            }
        }
        bool CreateHandoffChecklist(string path,string[] initialEntries,string selectedFolder,out string modelChecklistDigest)
        {
            modelChecklistDigest=null;
            bool suggested=false;
            using(var form=new Form{Text="Create handoff checklist",StartPosition=FormStartPosition.CenterParent,ClientSize=new Size(560,460),
                BackColor=BackColor,ForeColor=ForeColor,MinimizeBox=false,MaximizeBox=false}){
                var hint=new Label{Dock=DockStyle.Top,Height=46,Text="Enter one relative file path per line. For a checksum, append | followed by the SHA-256 value."};
                var entries=new TextBox{Multiline=true,Dock=DockStyle.Fill,ScrollBars=ScrollBars.Vertical,AcceptsReturn=true};
                var save=new Button{Text="Save checklist",Dock=DockStyle.Bottom,Height=36,DialogResult=DialogResult.OK};
                var description = new TextBox { Dock=DockStyle.Top, Multiline=true, Height=56, MaxLength=8192 };
                var prompt = new Label { Dock=DockStyle.Top, Height=34,
                    Text="Optional: describe what to check. Example: Check README.md and docs/install.pdf." };
                description.AccessibleName = "Describe what to check";
                entries.AccessibleName = "Review checklist entries";
                if(initialEntries!=null) entries.Lines=initialEntries;
                var draftButton = new Button { Dock=DockStyle.Top, Height=32, Text="Build checklist from text" };
                var status = new Label { Dock=DockStyle.Top, Height=40 };
                draftButton.Click += delegate {
                    string[] draft;
                    var result = HandoffDraft.Build(description.Text, out draft);
                    if (result != HandoffDraftState.Draft) {
                        status.Text = result == HandoffDraftState.OutsideScope
                            ? "Use only relative file paths inside the selected folder."
                            : "Specify the exact filenames. Quote names with spaces and attach each SHA-256 to its file.";
                        return;
                    }
                    if (!String.IsNullOrWhiteSpace(entries.Text) &&
                        MessageBox.Show(form,"Replace the entries in the editor?","Build checklist from text",
                            MessageBoxButtons.YesNo,MessageBoxIcon.Question) != DialogResult.Yes) return;
                    entries.Lines = draft;
                    status.Text = "Review or edit the draft before saving.";
                    entries.Focus();
                };
                form.Controls.Add(entries); form.Controls.Add(save); form.Controls.Add(hint);
                form.Controls.Add(status); form.Controls.Add(draftButton);
                if(selectedFolder!=null) {
                    var suggest=new Button{Dock=DockStyle.Top,Height=32,Text="Suggest files with local model"};
                    CancellationTokenSource pending=null;
                    suggest.Click+=async delegate {
                        if(pending!=null){pending.Cancel();return;}
                        string request=description.Text.Trim();
                        if(request.Length==0 || Encoding.UTF8.GetByteCount(request)>768) {
                            status.Text="Describe the files you need in a short request.";
                            return;
                        }
                        if(!String.IsNullOrWhiteSpace(entries.Text) &&
                            MessageBox.Show(form,"Replace the draft entries if the model returns a suggestion?",
                                "Suggest handoff files",MessageBoxButtons.YesNo,MessageBoxIcon.Question)!=DialogResult.Yes)return;
                        var source=new CancellationTokenSource();
                        pending=source;
                        description.ReadOnly=entries.ReadOnly=true;
                        save.Enabled=draftButton.Enabled=false;
                        suggest.Text="Cancel suggestion";
                        status.Text="Asking Ollama on this PC. Only your request and the filenames are sent.";
                        try {
                            var result=await Task.Run(()=>SuggestHandoffFiles(selectedFolder,request,source.Token));
                            if(form.IsDisposed)return;
                            if(source.IsCancellationRequested)status.Text="Suggestion cancelled.";
                            else if(result==null)status.Text="No suggestion. Check Ollama and choose a folder with up to 16 files, or enter filenames.";
                            else if(result.Failure!=null)status.Text=result.Failure;
                            else {
                                entries.Lines=result.files;
                                suggested=true;
                                status.Text="Review these choices against your request before saving. Model: "+result.model+".";
                                entries.Focus();
                            }
                        } finally {
                            pending=null;
                            source.Dispose();
                            if(!form.IsDisposed) {
                                description.ReadOnly=entries.ReadOnly=false;
                                save.Enabled=draftButton.Enabled=true;
                                suggest.Text="Suggest files with local model";
                            }
                        }
                    };
                    form.FormClosing+=delegate { if(pending!=null)pending.Cancel(); };
                    form.Controls.Add(suggest);
                }
                form.Controls.Add(description); form.Controls.Add(prompt);
                if(form.ShowDialog(DialogOwner)!=DialogResult.OK)return false;
                var files=new System.Collections.Generic.List<object>();
                foreach(var line in entries.Lines.Where(l=>!String.IsNullOrWhiteSpace(l))){
                    var fields=line.Split('|');
                    if(fields.Length>2 || (fields.Length==2 && !Regex.IsMatch(fields[1].Trim(),@"\A[0-9a-fA-F]{64}\z"))){
                        MessageBox.Show(DialogOwner,"Each checksum must have 64 hexadecimal digits.");return false;}
                    files.Add(new {path=fields[0].Trim(),sha256=fields.Length==2?fields[1].Trim():null});
                }
                if(files.Count==0 || files.Count>1024){MessageBox.Show(DialogOwner,"Enter between 1 and 1,024 files.");return false;}
                var json=new System.Web.Script.Serialization.JavaScriptSerializer().Serialize(
                    new {schema="reflexcore.handoff.checklist.v1",name=Path.GetFileNameWithoutExtension(path),files});
                byte[] saved=new UTF8Encoding(false).GetBytes(json);
                using(var stream=new FileStream(path,FileMode.CreateNew,FileAccess.Write,FileShare.None)) {
                    stream.Write(saved,0,saved.Length);
                    stream.Flush();
                }
                if(suggested) {
                    using(var sha=SHA256.Create())modelChecklistDigest=BitConverter.ToString(sha.ComputeHash(saved)).Replace("-","");
                }
                return true;
            }
        }
        sealed class HandoffSuggestion
        {
            public string schema { get; set; }
            public string model { get; set; }
            public string[] files { get; set; }
            public string Failure { get; set; }
        }

        internal static bool IsFileIndexEnabled(bool fixture, string disabled)
        {
            return !fixture && disabled != "1";
        }

        const int FileIndexResponseLimit = 8 * 1024 * 1024;
        const int FileIndexDiagnosticLimit = 1024;
        const int FileIndexRequestLimit = 64 * 1024;
        static readonly Encoding FileSearchUtf8 = new UTF8Encoding(false, true);
        readonly object fileSearchOwner = new object();
        readonly Stopwatch fileSearchIdle = new Stopwatch();
        Process fileSearchWorker;
        Task<string> fileSearchDiagnostics;
        bool fileSearchClosed, fileSearchRetiring;

        ProcessStartInfo FileIndexStart(string command)
        {
            return new ProcessStartInfo(Path.Combine(root,"target","release","reflexcore.exe"),"files "+command)
            {
                WorkingDirectory=root, UseShellExecute=false, CreateNoWindow=true, RedirectStandardInput=true,
                RedirectStandardOutput=true, RedirectStandardError=true, StandardOutputEncoding=Encoding.UTF8,
                StandardErrorEncoding=Encoding.UTF8
            };
        }

        static void ObserveFileSearchFault(Task work)
        {
            // After a timeout, retirement may close a pipe before its reader returns.
            work.ContinueWith(fault=>GC.KeepAlive(fault.Exception), CancellationToken.None,
                TaskContinuationOptions.OnlyOnFaulted|TaskContinuationOptions.ExecuteSynchronously, TaskScheduler.Default);
        }

        string RunFileSearch(byte[] input, CancellationToken cancel, IProgress<string> progress)
        {
            Process worker;
            Task<string> diagnostics;
            lock(fileSearchOwner)
            {
                if(fileSearchClosed)throw new IOException("The file search worker is closed.");
                cancel.ThrowIfCancellationRequested();
                // Replace a worker near its own idle deadline before starting a request.
                if(fileSearchWorker!=null && (fileSearchRetiring || fileSearchWorker.HasExited || fileSearchIdle.Elapsed.TotalSeconds>=25))
                    RetireFileSearchWorker(fileSearchWorker);
                if(fileSearchWorker==null)
                {
                    fileSearchWorker=Process.Start(FileIndexStart("search-session"));
                    if(fileSearchWorker==null)throw new InvalidOperationException("The file search worker could not start.");
                    try
                    {
                        fileSearchDiagnostics=ReadIndexProgress(fileSearchWorker.StandardError,null);
                        ObserveFileSearchFault(fileSearchDiagnostics);
                    }
                    catch{RetireFileSearchWorker(fileSearchWorker);throw;}
                }
                worker=fileSearchWorker;
                diagnostics=fileSearchDiagnostics;
            }

            bool reusable=false;
            using(var request=CancellationTokenSource.CreateLinkedTokenSource(cancel))
            {
                try
                {
                    var token=request.Token;
                    var exchange=Task.Run(()=>ExchangeFileSearch(worker,input,token,progress),token);
                    ObserveFileSearchFault(exchange);
                    if(Task.WaitAny(new Task[]{exchange},20000,cancel)<0)
                        throw new IOException("The file search worker exceeded its time limit.");
                    var reply=exchange.GetAwaiter().GetResult();
                    cancel.ThrowIfCancellationRequested();
                    lock(fileSearchOwner)
                    {
                        if(fileSearchClosed || fileSearchWorker!=worker)
                            throw new IOException("The file search worker closed during a request.");
                        fileSearchIdle.Restart();
                        reusable=true;
                    }
                    if(reply.Item1==(byte)'E')throw new IOException(reply.Item2);
                    return reply.Item2;
                }
                catch(EndOfStreamException closed)
                {
                    // A fatal native timeout can interrupt a frame. Retain the
                    // terminating child's bounded diagnosis, when available.
                    cancel.ThrowIfCancellationRequested();
                    if(Task.WaitAny(new Task[]{diagnostics},250,cancel)>=0 &&
                        diagnostics.Status==TaskStatus.RanToCompletion && !String.IsNullOrWhiteSpace(diagnostics.Result))
                        throw new IOException(diagnostics.Result,closed);
                    throw;
                }
                finally
                {
                    if(!reusable)
                    {
                        request.Cancel();
                        lock(fileSearchOwner)RetireFileSearchWorker(worker);
                    }
                }
            }
        }

        static Tuple<byte,string> ExchangeFileSearch(Process worker, byte[] input, CancellationToken cancel, IProgress<string> progress)
        {
            // The workspace's query slot admits one request at a time.
            cancel.ThrowIfCancellationRequested();
            using(var writer=new BinaryWriter(worker.StandardInput.BaseStream,FileSearchUtf8,true))
            {
                writer.Write((uint)input.Length);
                writer.Write(input);
                writer.Flush();
            }
            using(var reader=new BinaryReader(worker.StandardOutput.BaseStream,FileSearchUtf8,true))
            {
                bool sawPreview=false;
                while(true)
                {
                    byte tag=reader.ReadByte();
                    uint length=reader.ReadUInt32();
                    if(tag!=(byte)'P' && tag!=(byte)'F' && tag!=(byte)'E' ||
                        tag==(byte)'P' && sawPreview || length==0 ||
                        length>(tag==(byte)'E' ? FileIndexDiagnosticLimit : FileIndexResponseLimit))
                        throw new InvalidDataException("The file search worker returned an invalid frame.");
                    byte[] data=reader.ReadBytes((int)length);
                    if(data.Length!=length)throw new EndOfStreamException("The file search worker closed its response.");
                    string message=FileSearchUtf8.GetString(data);
                    cancel.ThrowIfCancellationRequested();
                    if(tag!=(byte)'P')return Tuple.Create(tag,message);
                    sawPreview=true;
                    if(progress!=null)progress.Report(message);
                }
            }
        }

        void RetireFileSearchWorker(Process worker)
        {
            if(worker==null || worker!=fileSearchWorker)return;
            fileSearchRetiring=true;
            if(!worker.HasExited)
            {
                try{worker.Kill();}
                catch(InvalidOperationException){if(!worker.HasExited)throw;}
                catch(System.ComponentModel.Win32Exception){if(!worker.HasExited)throw;}
                if(!worker.WaitForExit(2000))throw new IOException("The file search worker did not stop.");
            }
            fileSearchWorker=null;
            fileSearchDiagnostics=null;
            fileSearchRetiring=false;
            fileSearchIdle.Reset();
            using(worker)
            {
                worker.StandardInput.BaseStream.Dispose();
                worker.StandardOutput.BaseStream.Dispose();
                worker.StandardError.BaseStream.Dispose();
            }
        }

        void CloseFileSearch()
        {
            lock(fileSearchOwner)
            {
                fileSearchClosed=true;
                RetireFileSearchWorker(fileSearchWorker);
            }
        }

        static async Task<string> ReadIndexResponse(StreamReader stream)
        {
            var result = new StringBuilder();
            var buffer = new char[4096];
            int count;
            while((count=await stream.ReadAsync(buffer,0,buffer.Length).ConfigureAwait(false))!=0)
            {
                if(result.Length > FileIndexResponseLimit-count)
                    throw new InvalidDataException("The file index response exceeded the size limit.");
                result.Append(buffer,0,count);
            }
            return result.ToString();
        }

        static async Task<string> ReadIndexProgress(StreamReader stream, IProgress<string> progress)
        {
            var line = new StringBuilder();
            var buffer = new char[4096];
            bool discarded = false;
            string message = null;
            int count;
            while((count=await stream.ReadAsync(buffer,0,buffer.Length).ConfigureAwait(false))!=0)
            {
                for(int start=0; start<count; )
                {
                    int end = Array.IndexOf(buffer,'\n',start,count-start);
                    int length = (end<0 ? count : end)-start;
                    if(!discarded && line.Length > FileIndexDiagnosticLimit-length)
                    {
                        line.Clear();
                        discarded = true;
                    }
                    if(!discarded)line.Append(buffer,start,length);
                    if(end<0)break;
                    if(!discarded)AcceptIndexProgress(line,progress,ref message);
                    line.Clear();
                    discarded = false;
                    start = end+1;
                }
            }
            if(!discarded)AcceptIndexProgress(line,progress,ref message);
            return message;
        }

        static void AcceptIndexProgress(StringBuilder line, IProgress<string> progress, ref string message)
        {
            if(line.Length>0 && line[line.Length-1]=='\r')line.Length--;
            if(line.Length==0)return;
            if(line[0]=='{')
            {
                if(progress!=null)progress.Report(line.ToString());
            }
            else if(line.Length<=FileIndexDiagnosticLimit)
            {
                string text = line.ToString();
                if(!String.IsNullOrWhiteSpace(text))message = text;
            }
        }

        string RunFileIndex(string command, string request, CancellationToken cancel, IProgress<string> progress)
        {
            switch(command)
            {
                case "scan": case "search": case "search-preview": case "scopes": case "storage": case "remove": case "inspect":
                case "agent-scopes": case "agent-search": case "agent-largest-log": case "agent-reveal":
                case "content": case "delta":
                case "monitor": case "watch": break;
                default: throw new ArgumentException("Unsupported file index command.");
            }
            bool watching = command=="watch";
            cancel.ThrowIfCancellationRequested();
            if(command=="search-preview")
            {
                byte[] query=FileSearchUtf8.GetBytes(request);
                if(query.Length>FileIndexRequestLimit)throw new ArgumentException("The file index request exceeded the size limit.");
                return RunFileSearch(query,cancel,progress);
            }
            byte[] input = Encoding.UTF8.GetBytes(request+"\n");
            if(input.Length>FileIndexRequestLimit)throw new ArgumentException("The file index request exceeded the size limit.");
            using(var child=Process.Start(FileIndexStart(command)))
            {
                if(child==null)throw new InvalidOperationException("The file index worker could not start.");
                var output=ReadIndexResponse(child.StandardOutput);
                var errors=ReadIndexProgress(child.StandardError,progress);
                var pipe=child.StandardInput.BaseStream;
                using(cancel.Register(() => { try { pipe.Close(); } catch(IOException){} catch(ObjectDisposedException){} }))
                {
                    try { pipe.Write(input,0,input.Length); pipe.Flush(); }
                    catch(IOException) { if(!cancel.IsCancellationRequested)throw; }
                    catch(ObjectDisposedException) { if(!cancel.IsCancellationRequested)throw; }
                    var timeout=Stopwatch.StartNew();
                    long sampleAt=0, lastSampleMs=0, lastCpuMs=0;
                    bool complete=false;
                    while(!(complete=child.WaitForExit(watching ? 1000 : 100)))
                    {
                        if(cancel.IsCancellationRequested || !watching && timeout.Elapsed.TotalSeconds >= (command=="scan" ? 1800 : 20))
                            break;
                        long now=timeout.ElapsedMilliseconds;
                        if(watching && progress!=null && now>=sampleAt)
                        {
                            sampleAt=now+10000;
                            try
                            {
                                child.Refresh();
                                long cpu=(long)child.TotalProcessorTime.TotalMilliseconds;
                                string percent=lastSampleMs==0 ? "null" :
                                    (100d*(cpu-lastCpuMs)/(now-lastSampleMs)).ToString("F4",CultureInfo.InvariantCulture);
                                progress.Report(String.Format(CultureInfo.InvariantCulture,
                                    "{{\"phase\":\"worker_metrics\",\"worker_cpu_ms\":{0},\"worker_cpu_percent\":{1},\"worker_ram_bytes\":{2}}}",
                                    cpu,percent,child.WorkingSet64));
                                lastSampleMs=now;
                                lastCpuMs=cpu;
                            }
                            catch(InvalidOperationException) { }
                            catch(System.ComponentModel.Win32Exception) { }
                        }
                    }
                    if(!complete)
                    {
                        try { pipe.Close(); } catch(IOException) { } catch(ObjectDisposedException) { }
                        if(!child.WaitForExit(3000))
                        {
                            try { child.Kill(); } catch(InvalidOperationException) { if(!child.HasExited)throw; }
                            if(!child.WaitForExit(2000))
                                throw new IOException("The file index worker did not stop.");
                        }
                        cancel.ThrowIfCancellationRequested();
                        throw new IOException("The file index worker exceeded its time limit.");
                    }
                }
                cancel.ThrowIfCancellationRequested();
                if(!Task.WaitAll(new Task[]{output,errors},2000))
                    throw new IOException("The file index worker did not close its response.");
                if(child.ExitCode!=0)
                    throw new IOException(errors.Result ?? "The file index worker returned an error.");
                return output.Result;
            }
        }

        T RunFolderModel<T>(string command,string folder,string brief,CancellationToken cancel,
            Func<JavaScriptSerializer,string,string,T> read,Func<string,T> failure,
            IProgress<ReflexCore.Studio.FolderInspectionStage> progress=null) where T:class
        {
            try {
                string model="qwen3-vl:2b-instruct";
                string settings=Path.Combine(root,"data","settings","ollama-local.json");
                var json=new JavaScriptSerializer {MaxJsonLength=16384,RecursionLimit=12};
                if(File.Exists(settings) && new FileInfo(settings).Length<=16384) {
                    var config=json.Deserialize<System.Collections.Generic.Dictionary<string,object>>(File.ReadAllText(settings));
                    object value;
                    if(config!=null && config.TryGetValue("model",out value) && value is string &&
                        Regex.IsMatch((string)value,@"\A[A-Za-z0-9_.:/-]{1,128}\z"))model=(string)value;
                }
                string error;
                string result = ReflexCore.Studio.FolderWorker.Request(root, command,
                    json.Serialize(new {folder,brief,model}), cancel, progress, out error);
                if (cancel.IsCancellationRequested) return null;
                if (error != null) return failure(error);
                return result == null ? null : read(json, model, result);
            } catch(IOException) { return null; }
              catch(UnauthorizedAccessException) { return null; }
              catch(System.ComponentModel.Win32Exception) { return null; }
              catch(InvalidOperationException) { return null; }
              catch(ArgumentException) { return null; }
              catch(AggregateException) { return null; }
        }
        HandoffSuggestion SuggestHandoffFiles(string folder,string brief,CancellationToken cancel)
        {
            return RunFolderModel("handoff --suggest-checklist",folder,brief,cancel,(json,model,output)=>{
                var proposal=json.Deserialize<HandoffSuggestion>(output);
                if(proposal==null || proposal.schema!="reflexcore.handoff.suggestion.v1" || proposal.model!=model ||
                    proposal.files==null || proposal.files.Length==0 || proposal.files.Length>16 ||
                    proposal.files.Distinct(StringComparer.OrdinalIgnoreCase).Count()!=proposal.files.Length ||
                    proposal.files.Any(name=>String.IsNullOrWhiteSpace(name) || name.Length>80 ||
                        name.IndexOfAny(Path.GetInvalidFileNameChars())>=0 || name=="." || name==".."))return null;
                return proposal;
            },error=>error=="Error: \"provider admission deferred under measured host pressure\"" ?
                new HandoffSuggestion {Failure="Available memory is too low for the model. Enter filenames or retry after freeing memory."} : null);
        }

        string InspectFolder(string folder,string brief,CancellationToken cancel,
            IProgress<ReflexCore.Studio.FolderInspectionStage> progress)
        {
            return RunFolderModel("handoff --inspect-folder",folder,brief,cancel,
                (json,model,output)=>ReflexCore.Studio.FolderInspectionResult.Display(output,model) ??
                    "Inspection failed. The runtime returned an invalid verification receipt.",
                error=>{
                    if(error.Contains("unsupported folder inspection") || error.Contains("unsupported or ambiguous folder inspection"))
                        return "Unsupported or ambiguous request. Describe an inspection for empty files, exact duplicates or the largest files.";
                    if(error.Contains("inapplicable folder skill") || error.Contains("invalid folder tool plan"))
                        return "Inspection incomplete. The model chose a skill outside the interpreted objective.";
                    if(error.Contains("one MiB"))
                        return "Inspection incomplete. Files of the same size exceed the 1 MiB content comparison limit.";
                    if(error.Contains("deferred under measured host pressure"))
                        return "Local model unavailable because the available memory is too low.";
                    if(error.Contains("smaller handoff folder") || error.Contains("sixteen files"))
                        return "Inspection incomplete. Choose a folder with at most 16 regular files and 128 direct entries.";
                    if(error.Contains("no files to suggest"))
                        return "Inspection incomplete. The selected folder has no regular files to inspect.";
                    if(error.Contains("multiple hard links"))
                        return "Inspection incomplete. Files with multiple hard links are outside this inspection.";
                    if(error.Contains("folder changed") || error.Contains("file changed") || error.Contains("inventory changed"))
                        return "Inspection incomplete. The folder changed before verification finished.";
                    if(error.Contains("inspection stopped") || error.Contains("local model request stopped"))
                        return "Inspection cancelled.";
                    if(error.Contains("local model request timed out") || error.Contains("local model completion unconfirmed"))
                        return "Inspection incomplete. The local model did not return a confirmed result. Check Models.";
                    if(error.Contains("local model identity unavailable") || error.Contains("local model reply unavailable"))
                        return "Local model unavailable. Check Ollama and the selected model in Models.";
                    if(error.Contains("incomplete folder inspection"))
                        return "Inspection incomplete. A required result could not be verified.";
                    return "Inspection failed. Check the local model in Models and verify access to the selected folder.";
                },progress);
        }
        void RunTask(string task)
        {
            queue.Submit(task,true);
            UpdateStatus();
        }
        void VerifyQueueControls()
        {
            var page=pages.TabPages[0];
            var buttons=page.Controls.OfType<Button>().ToDictionary(button=>button.Text);
            var mode=page.Controls.OfType<CheckBox>().Single(input=>input.AccessibleName=="Run in background");
            var field=page.Controls.OfType<TextBox>().Single(input=>input.AccessibleName=="Ask Reflex");
            var demoActions=new[]{buttons["RUN AGENT DEMO"],buttons["NOTEPAD · CREATE FILE"],buttons["NOTEPAD · CHECK WITH MODEL"]};
            var queueList=page.Controls.OfType<ListView>().Single();
            if(demoActions.Any(button=>!button.Visible || button.Bottom>queueList.Top || button.Bottom>page.ClientSize.Height))
                throw new InvalidOperationException("Demo actions must be visible above the queue without scrolling. Page height: "+page.ClientSize.Height+"; queue top: "+queueList.Top+"; action bounds: "+String.Join(", ",demoActions.Select(button=>button.Visible+"/"+button.Bottom).ToArray()));
            if(!mode.Visible || queue.Snapshot().Count!=0 || mode.Top>=buttons["RUN AGENT DEMO"].Top)
                throw new InvalidOperationException("Background toggle must be visible above an empty queue.");
            foreach(var control in new System.Windows.Forms.Control[]{mode,field,buttons["Preview task"],
                buttons["VERIFY A HANDOFF FOLDER"],buttons["CHANGE FILE EXTENSIONS"]})
                if(page.Controls.OfType<Label>().Any(label=>label.Visible && label.Bounds.IntersectsWith(control.Bounds)))
                    throw new InvalidOperationException("A label overlaps an Agent control.");
            if(buttons["Preview task"].Enabled)
                throw new InvalidOperationException("An empty request can be previewed.");
            buttons["Check for README"].PerformClick();
            string[] draft;
            if(!buttons["Preview task"].Enabled || HandoffDraft.Build(field.Text,out draft)!=HandoffDraftState.Draft)
                throw new InvalidOperationException("The file-check example did not populate a usable request.");
            buttons["Change extensions"].PerformClick();
            string from, to;
            if(!ExtensionRename.TryParse(field.Text,out from,out to) || to!=".log")
                throw new InvalidOperationException("The rename example did not populate a usable request.");
            buttons["Check, then rename"].PerformClick();
            if(!FolderWorkflow.TryBuild(field.Text,out draft,out from,out to) || queue.Snapshot().Count!=0)
                throw new InvalidOperationException("The two-step example did not populate a draft without executing it.");
            field.Clear();
            buttons["RUN AGENT DEMO"].PerformClick();
            buttons["NOTEPAD · CREATE FILE"].PerformClick();
            buttons["NOTEPAD · CHECK WITH MODEL"].PerformClick();
            mode.Checked=true;
            if(buttons["NOTEPAD · CREATE FILE"].Enabled || buttons["NOTEPAD · CHECK WITH MODEL"].Enabled)
                throw new InvalidOperationException("Background mode permits a foreground-only task.");
            buttons["RUN AGENT DEMO"].PerformClick();
            mode.Checked=false;
            refreshQueue();
            var jobs=page.Controls.OfType<ListView>().Single();
            if(!buttons["VERIFY A HANDOFF FOLDER"].Visible || !buttons["CHANGE FILE EXTENSIONS"].Visible ||
                !buttons["Preview task"].Visible ||
                !page.Controls.OfType<TextBox>().Any(input=>input.AccessibleName=="Ask Reflex" && input.Visible))
                throw new InvalidOperationException("Folder actions are missing from the Agent page");
            queue.SubmitHandoff(root,Path.Combine(root,"examples","handoff-checklist.json"),Path.Combine(root,"smoke-report.json"));
            refreshQueue();
            if(jobs.Items.Count!=5 || queue.Snapshot().Select(row=>row.Task).Distinct().Count()!=5)
                throw new InvalidOperationException("Queued tasks missing from Studio");
            if(jobs.Columns.Cast<ColumnHeader>().Sum(column=>column.Width)!=jobs.ClientSize.Width)
                throw new InvalidOperationException("Queue header does not fill its viewport");
            jobs.Items[0].Selected=true;
            string id=(string)jobs.Items[0].Tag;
            buttons["APPROVE SELECTED"].PerformClick();
            buttons["CANCEL SELECTED"].PerformClick();
            if(!File.Exists(queue.Marker(id,"approve")) || !File.Exists(queue.Marker(id,"cancel")))
                throw new InvalidOperationException("Selected queue item commands failed");
            if(queue.DeleteHistory(id,"pending"))throw new InvalidOperationException("Active task deletion was allowed");
            if(queue.Snapshot().Single(row=>row.Id==id).State!="stopping" || queue.DeleteHistory(id,"stopping"))
                throw new InvalidOperationException("Pending Stop did not remain an active, non-deletable task.");
            queue.CancelPending();
            refreshQueue();
            jobs.Items.Cast<ListViewItem>().Single(item=>(string)item.Tag==id).Selected=true;
            jobs.ContextMenuStrip.Items.Cast<ToolStripItem>().Single(item=>item.Text=="Delete selected history entry").PerformClick();
            if(queue.Snapshot().Any(row=>row.Id==id))
                throw new InvalidOperationException("Selected queue history deletion failed");
            for(int i=0;i<30;i++)jobs.Items.Add(new ListViewItem("Scroll fixture"));
            ((QueueListView)jobs).FillLastColumn();
            if(jobs.ClientSize.Width>=jobs.Width ||
                jobs.Columns.Cast<ColumnHeader>().Sum(column=>column.Width)!=jobs.ClientSize.Width)
                throw new InvalidOperationException("Queue header does not fill the viewport beside its scrollbar");
        }
        string LoadModel()
        {
            string p=Path.Combine(root,"data","settings","openai_model.txt");return File.Exists(p)?File.ReadAllText(p).Trim():"gpt-4.1-mini";
        }
        void SaveModel()
        {
            string model=modelInput.Text.Trim();if(!Regex.IsMatch(model,@"^[a-zA-Z0-9_.-]{3,64}$"))throw new Exception("Invalid model ID");
            string folder=Path.Combine(root,"data","settings");Directory.CreateDirectory(folder);File.WriteAllText(Path.Combine(folder,"openai_model.txt"),model);
            MessageBox.Show("Model ID saved: "+model,"ReflexCore");
        }
        void SaveKey()
        {
            string key=keyInput.Text.Trim();if(key.Length<15||key.Length>256)throw new Exception("Invalid key length");
            string folder=Path.Combine(root,"data","secrets");Directory.CreateDirectory(folder);
            byte[] raw=Encoding.UTF8.GetBytes(key);
            try{byte[] blob=ProtectedData.Protect(raw,null,DataProtectionScope.CurrentUser);File.WriteAllBytes(Path.Combine(folder,"openai_key.dpapi"),blob);Array.Clear(blob,0,blob.Length);}finally{Array.Clear(raw,0,raw.Length);keyInput.Clear();key=null;}
            MessageBox.Show("API key saved using Windows DPAPI. Only your Windows user can decrypt it.","ReflexCore");UpdateStatus();
        }
        void DeleteKey()
        {
            string path=Path.Combine(root,"data","secrets","openai_key.dpapi");if(File.Exists(path))File.Delete(path);
            keyInput.Clear();UpdateStatus();MessageBox.Show("Local API key file deleted.","ReflexCore");
        }
        protected override void OnFormClosed(FormClosedEventArgs e){timer.Stop();timer.Dispose();base.OnFormClosed(e);}
        protected override void Dispose(bool disposing)
        {
            try{if(disposing)CloseFileSearch();}
            finally{base.Dispose(disposing);}
        }
    }
}
