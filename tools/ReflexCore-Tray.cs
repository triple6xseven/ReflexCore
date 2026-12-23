using System;
using System.IO;
using System.Diagnostics;
using System.Drawing;
using System.Windows.Forms;
using System.Runtime.InteropServices;
using System.Threading;
using System.Text.RegularExpressions;
using System.Globalization;
using System.Collections.Generic;
using System.Management;

namespace ReflexCore.Bridge
{
    public static class TrayHost
    {
        public static void RecoverQueue(QueueStore queue)
        {
            queue.Recover(ReflexCore.Control.ExtensionRename.InspectPublishedText);
        }
        public static void SelfTest(string root)
        {
            if(CompanionStateMachine.Resolve("Vision thinking")!=CompanionMood.Thinking ||
               CompanionStateMachine.Resolve("Step verified")!=CompanionMood.Success ||
               CompanionStateMachine.Resolve("Error")!=CompanionMood.Warning)
                throw new InvalidOperationException("Companion state mapping failed.");
            WindowSurfaces.SelfTest();
            int gesture;
            bool middle;
            if(!CompanionHost.ParseDragMarker("17:m",false,out gesture,out middle) || gesture!=17 || !middle ||
                !CompanionHost.ParseDragMarker("18:p",true,out gesture,out middle) || gesture!=18 || middle ||
                !CompanionHost.ParseDragMarker("19",true,out gesture,out middle) || gesture!=19 || !middle ||
                CompanionHost.ParseDragMarker("7:x",false,out gesture,out middle))
                throw new InvalidOperationException("Invalid companion drag marker contract.");
            if (!File.Exists(Path.Combine(root, "Cargo.toml")))
                throw new Exception("Cargo.toml missing");
            if (!File.Exists(Path.Combine(root, "tools", "ReflexCore-Tray.cs")))
                throw new Exception("Tray source missing");
            if (!Directory.Exists(Path.Combine(root, "tasks")))
                throw new Exception("Tasks directory missing");
            if (TrayWindow.Value("{\"schema\":\"reflexcore.activity.v1\"}", "schema") != "reflexcore.activity.v1")
                throw new Exception("Tray activity schema parser regression");
            if (TrayWindow.Value("{\"source\":\"shared_control\"}", "source") != "shared_control")
                throw new Exception("Tray activity source parser regression");
            if (TrayWindow.Value("{\"source\":\"vision_loop\"}", "source") != "vision_loop")
                throw new Exception("Tray VisionLoop source parser regression");
            if(TrayWindow.TokensPerSecond("{\"last_tps\":31.2}")!=31.2) throw new Exception("Tray throughput parse regression");
            if(TrayWindow.TokensPerSecond("{\"last_tps\":100000}")!=0) throw new Exception("Tray throughput bounds regression");
            if(TrayWindow.TokensPerSecond("{\"last_tps\":1000}")!=1000 ||
               TrayWindow.TokensPerSecond("{\"last_tps\":10e2}")!=0)
                throw new Exception("Tray throughput numeric regression");
            DateTime at=new DateTime(2026,1,1,0,0,3,DateTimeKind.Utc);
            if(!TrayWindow.ActivityVisible("citadel_rust",at,at.AddSeconds(5)) ||
               TrayWindow.ActivityVisible("citadel_rust",at,at.AddSeconds(7)) ||
               !TrayWindow.ActivityVisible("vision_loop",at,at.AddSeconds(7)))
                throw new Exception("Activity display expiry regression");
            bool precise;
            DateTime legacy=TrayWindow.ModelSampleTime("{}",at,out precise);
            if(legacy!=at || precise || !ActivityHud.ThroughputText(31.2,legacy,at,false).Contains("activity 0s ago"))
                throw new Exception("Legacy throughput timestamp regression");
            DateTime measured=TrayWindow.ModelSampleTime("{\"last_tps_utc\":\"2026-01-01T00:00:01Z\"}",at,out precise);
            if(!precise || measured!=at.AddSeconds(-2) ||
               !ActivityHud.ThroughputText(31.2,measured,at,true).Contains("last reply 2s ago"))
                throw new Exception("Precise throughput timestamp regression");
            if(!ActivityHud.ThroughputText(31.2,at.AddSeconds(-66),at,true).Contains("no recent sample") ||
               !ActivityHud.ThroughputText(31.2,at.AddSeconds(11),at,true).Contains("no recent sample"))
                throw new Exception("Throughput age bounds regression");
            if(!TrayWindow.CaptureSignalActive(at.AddSeconds(-1),at) ||
               TrayWindow.CaptureSignalActive(at.AddSeconds(-16),at) ||
               TrayWindow.CaptureSignalActive(at.AddSeconds(1),at))
                throw new Exception("HUD capture marker age bounds regression");
            Console.WriteLine("[ReflexCore] Tray/HUD C# compiled and self-test passed.");
        }

        [STAThread]
        public static void Run(string root)
        {
            bool restart=false;
            bool created;
            using (Mutex mutex = new Mutex(true, @"Local\ReflexCoreAgentTray", out created))
            {
                if (!created) return;
                Application.EnableVisualStyles();
                Application.SetCompatibleTextRenderingDefault(false);
                using(var tray=new TrayWindow(root))
                {
                    Application.Run(tray);
                    restart=tray.RestartRequested;
                }
            }
            if(restart)
            {
                string ps=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.System),@"WindowsPowerShell\v1.0\powershell.exe");
                string entry=Path.Combine(root,"tools","Start-ReflexCore.ps1");
                using(var launch=Process.Start(new ProcessStartInfo{
                    FileName=ps,Arguments="-NoProfile -ExecutionPolicy Bypass -File \""+entry+"\"",
                    WorkingDirectory=root,UseShellExecute=false,CreateNoWindow=true})){}
            }
        }
    }

    internal sealed class SilentToast : Form
    {
        private Label label;
        private System.Windows.Forms.Timer hideTimer;

        protected override bool ShowWithoutActivation { get { return true; } }
        protected override CreateParams CreateParams
        {
            get
            {
                CreateParams cp = base.CreateParams;
                cp.ExStyle |= 0x08000000 | 0x00000080; // NOACTIVATE, TOOLWINDOW
                return cp;
            }
        }

        public SilentToast()
        {
            Width = 320;
            Height = 77;
            FormBorderStyle = FormBorderStyle.None;
            StartPosition = FormStartPosition.Manual;
            ShowInTaskbar = false;
            TopMost = true;
            BackColor = Color.FromArgb(20, 25, 20);
            label = new Label();
            label.Dock = DockStyle.Fill;
            label.TextAlign = ContentAlignment.MiddleCenter;
            label.ForeColor = Color.LimeGreen;
            label.BackColor = BackColor;
            label.Font = new Font("Segoe UI", 10, FontStyle.Bold);
            Controls.Add(label);
            hideTimer = new System.Windows.Forms.Timer();
            hideTimer.Interval = 3700;
            hideTimer.Tick += delegate(object sender, EventArgs e) { hideTimer.Stop(); Hide(); };
        }

        public void Display(string message)
        {
            label.Text = "ReflexCore\n" + message;
            Rectangle area = Screen.PrimaryScreen.WorkingArea;
            Location = new Point(area.Right - Width - 14, area.Bottom - Height - 14);
            Show();
            hideTimer.Stop();
            hideTimer.Start();
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                if (hideTimer != null) hideTimer.Dispose();
            }
            base.Dispose(disposing);
        }
    }

    // Light WinForms overlay owned by the already running tray process.
    // No browser, GPU renderer, network requests, raw prompt or screenshot data.
    internal sealed partial class ActivityHud : Form
    {
        private readonly Label stageLabel, speedLabel, hostLabel, gpuLabel;
        private readonly ResourceCounters resources = new ResourceCounters();
        private readonly object gpuLock = new object();
        private long nextHostSample, nextGpuSample;
        private bool gpuBusy, releasing;
        private bool hostMetric=true,gpuMetric=true,ollamaMetric=true;
        private bool gpuNames=true;
        private volatile TimestampedGpu gpuSample;
        private TimestampedGpu displayedGpuSample;

        private sealed class TimestampedGpu
        {
            public ResourceCounters.GpuReading[] Readings;
            public long Ticks;
        }

        protected override bool ShowWithoutActivation { get { return true; } }
        protected override CreateParams CreateParams
        {
            get { CreateParams cp=base.CreateParams; cp.ExStyle|=0x08000000|0x00000080; if(clickThrough)cp.ExStyle|=0x20; return cp; }
        }
        public ActivityHud()
        {
            FormBorderStyle=FormBorderStyle.None;
            Text="ReflexCore Live Status";
            ClientSize=new Size(368,132); TopMost=true;
            StartPosition=FormStartPosition.Manual; ShowInTaskbar=false;
            BackColor=Color.FromArgb(14,24,27); Opacity=0.94;
            var header=new Label { Text="REFLEXCORE  /  LIVE STATUS", Left=12, Top=7, Width=344, Height=20,
                ForeColor=Color.FromArgb(94,237,150), Font=new Font("Consolas",9,FontStyle.Bold) };
            stageLabel=new Label { Text="Idle", Left=12, Top=29, Width=344, Height=23, AutoEllipsis=true,
                ForeColor=Color.FromArgb(224,241,228), Font=new Font("Segoe UI",10,FontStyle.Regular) };
            hostLabel=Metric("CPU —    RAM —",55);
            gpuLabel=new GpuColumnsLabel { Text="GPU —  |  VRAM —  |  Shared —", Left=12, Top=79,
                Width=344, Height=22, ForeColor=hostLabel.ForeColor, Font=hostLabel.Font };
            speedLabel=Metric("Ollama — tok/s  \u00b7  no recent sample",103);
            Controls.AddRange(new System.Windows.Forms.Control[] {header,stageLabel,hostLabel,gpuLabel,speedLabel});
            Reposition();
        }

        private sealed class GpuColumnsLabel : Label
        {
            protected override void OnPaint(PaintEventArgs e)
            {
                int firstDivider=ClientSize.Width*43/100;
                int secondDivider=ClientSize.Width*73/100;
                int gap=Math.Max(6,Font.Height/2);
                var flags=TextFormatFlags.NoPadding|TextFormatFlags.SingleLine|
                    TextFormatFlags.EndEllipsis|TextFormatFlags.NoPrefix;
                int y=0;
                foreach(string row in Text.Split(new[]{Environment.NewLine},StringSplitOptions.None))
                {
                    var fields=row.Split(new[]{"  |  "},3,StringSplitOptions.None);
                    if(fields.Length!=3)continue;
                    TextRenderer.DrawText(e.Graphics,fields[0],Font,new Rectangle(0,y,Math.Max(0,firstDivider-gap),Font.Height),ForeColor,flags);
                    TextRenderer.DrawText(e.Graphics,"|",Font,new Point(firstDivider,y),ForeColor,flags);
                    TextRenderer.DrawText(e.Graphics,fields[1],Font,new Rectangle(firstDivider+gap,y,Math.Max(0,secondDivider-firstDivider-2*gap),Font.Height),ForeColor,flags);
                    TextRenderer.DrawText(e.Graphics,"|",Font,new Point(secondDivider,y),ForeColor,flags);
                    TextRenderer.DrawText(e.Graphics,fields[2],Font,new Rectangle(secondDivider+gap,y,Math.Max(0,ClientSize.Width-secondDivider-gap),Font.Height),ForeColor,flags);
                    y+=Font.Height;
                }
            }
        }

        private static Label Metric(string value,int top)
        {
            return new Label { Text=value, Left=12, Top=top, Width=344, Height=22,
                ForeColor=Color.FromArgb(172,218,205), Font=new Font("Segoe UI",9,FontStyle.Regular) };
        }

        public void Reposition()
        {
            if(positioned)
            {
                Rectangle screen=Screen.FromPoint(Location).WorkingArea;
                Location=new Point(Math.Max(screen.Left,Math.Min(Left,screen.Right-Width)),
                    Math.Max(screen.Top,Math.Min(Top,screen.Bottom-Height)));
                return;
            }
            Rectangle a=Screen.PrimaryScreen.WorkingArea;
            Location=new Point(a.Right-Width-12,a.Top+35);
        }
        public void RefreshStatus(string label) { stageLabel.Text=label; }

        public void RefreshThroughput(double tps,DateTime measuredUtc,DateTime now,bool precise)
        {
            speedLabel.Text=ThroughputText(tps,measuredUtc,now,precise);
        }

        internal static string ThroughputText(double tps,DateTime measuredUtc,DateTime now,bool precise)
        {
            double age=(now-measuredUtc).TotalSeconds;
            return tps>0 && age>=-10 && age<=65
                ? String.Format(CultureInfo.InvariantCulture,"Ollama {0:0.0} tok/s  \u00b7  {1} {2:0}s ago",
                    tps,precise?"last reply":"activity",Math.Max(0,Math.Floor(age)))
                : "Ollama — tok/s  \u00b7  no recent sample";
        }

        public void RefreshResources()
        {
            if (!Visible && !feedWhenHidden) return;
            long now=Stopwatch.GetTimestamp();
            if(now>=nextHostSample)
            {
                nextHostSample=now+Stopwatch.Frequency;
                double? cpu=resources.ReadCpuPercent();
                var ram=resources.ReadMemory();
                string cpuText=cpu.HasValue?cpu.Value.ToString("0",CultureInfo.InvariantCulture)+"%":"—";
                string ramText=ram==null?"—":FormatGib(ram.UsedBytes,ram.TotalBytes);
                hostLabel.Text=(resources.CpuIsProcessorGroup?"CPU group ":"CPU ")+cpuText+"    RAM "+ramText;
            }
            if(now>=nextGpuSample)
            {
                nextGpuSample=now+3*Stopwatch.Frequency;
                RequestGpuSample();
            }
            var current=gpuSample;
            if(current!=null && now-current.Ticks>12*Stopwatch.Frequency) current=null;
            if(current==displayedGpuSample) return;
            displayedGpuSample=current;
            RenderGpuSample();
        }

        private void RenderGpuSample()
        {
            var rows=new List<string>();
            if(displayedGpuSample!=null)
                foreach(var gpu in displayedGpuSample.Readings)
                    rows.Add(GpuText(gpu,gpuNames?gpu.Name:"GPU "+(rows.Count+1).ToString(CultureInfo.InvariantCulture)));
            if(rows.Count==0) rows.Add("GPU —  |  VRAM —  |  Shared —");
            gpuLabel.Text=String.Join(Environment.NewLine,rows.ToArray());
            gpuLabel.Height=22+20*(rows.Count-1);
            LayoutClassic();
        }

        private static string GpuText(ResourceCounters.GpuReading gpu,string name)
        {
            string load=gpu.UtilizationPercent.HasValue?gpu.UtilizationPercent.Value.ToString(CultureInfo.InvariantCulture)+"%":"—";
            string vram=gpu.UsedBytes.HasValue && gpu.TotalBytes.HasValue
                ?String.Format(CultureInfo.InvariantCulture,"{0}/{1} MiB",gpu.UsedBytes.Value>>20,gpu.TotalBytes.Value>>20):"—";
            string shared=gpu.SharedBytes.HasValue?(gpu.SharedBytes.Value>>20).ToString(CultureInfo.InvariantCulture)+" MiB":"—";
            return name+" "+load+"  |  VRAM "+vram+"  |  Shared "+shared;
        }

        private static string FormatGib(ulong used,ulong total)
        {
            const double bytesPerGib=1024*1024*1024;
            return String.Format(CultureInfo.InvariantCulture,"{0:0.0}/{1:0.0} GiB",used/bytesPerGib,total/bytesPerGib);
        }

        private void RequestGpuSample()
        {
            lock(gpuLock)
            {
                if(gpuBusy || releasing) return;
                gpuBusy=true;
            }
            ThreadPool.QueueUserWorkItem(delegate(object unused) {
                try
                {
                    var readings=resources.ReadAdapters();
                    gpuSample=new TimestampedGpu {Readings=readings,Ticks=Stopwatch.GetTimestamp()};
                }
                catch
                {
                    gpuSample=null;
                }
                finally
                {
                    bool dispose;
                    lock(gpuLock)
                    {
                        gpuBusy=false;
                        dispose=releasing;
                    }
                    if(dispose) resources.Dispose();
                }
            });
        }

        protected override void Dispose(bool disposing)
        {
            if(disposing)
            {
                bool dispose=false;
                lock(gpuLock)
                {
                    if(!releasing)
                    {
                        releasing=true;
                        dispose=!gpuBusy;
                    }
                }
                if(dispose) ThreadPool.QueueUserWorkItem(delegate(object unused) {resources.Dispose();});
            }
            base.Dispose(disposing);
        }
    }

    internal sealed class TrayWindow : Form
    {
        private const int HotkeyId = 0x5243;
        private const int WmHotkey = 0x0312;
        private readonly string root;
        private readonly string bridge;
        private readonly string pending;
        private readonly string running;
        private readonly string statusPath;
        private readonly SupervisorEndpoint supervisor;
        private readonly NotifyIcon icon;
        private readonly SilentToast toast;
        private readonly ActivityHud hud;
        private readonly ToolStripMenuItem hudMenu;
        private bool hudEnabled=true;
        private readonly CompanionHost companionHost;
        private readonly string captureSignalPath;
        private static readonly TimeSpan CaptureSignalLifetime=TimeSpan.FromSeconds(15);
        private readonly ContextMenuStrip menu;
        private readonly ToolStripMenuItem statusMenu;
        private readonly ToolStripMenuItem activityMenu;
        private readonly string activityPath;
        private string lastActivityStage="";
        private string lastActivitySource="";
        private DateTime lastActivityWriteUtc, activeStageUtc, modelSampleUtc;
        private double modelRate;
        private bool modelSampleTimePrecise;
        private readonly System.Windows.Forms.Timer tick;
        private Process active;
        private string activeJob;
        // A consumed hotkey/supervisor pulse is not a recorded Stop. Retain only the
        // exact claim whose cancellation was blocked; never carry it to the next job.
        private string pendingStopClaim;
        private long nextRecoveryCheck;
        private bool recoveryAllowsLaunch=true;
        // Claim of a launch which did not start a process, awaiting its
        // terminal publication. Never use the active worker fields for it.
        private string failedStartClaim;
        private EditorAttempt activeEditor;
        private readonly QueueStore queue;
        private bool cooperativeOnly;
        private bool cancelled, forceStopStarted, stopTimedOut;
        private DateTime stopDeadline;
        private Process stopHelper;
        private bool hotkeyRegistered, emergencyHotkeyRegistered;
        private bool exiting, exitAfterWorker;
        private DateTime shutdownUntil, lastEmergencyStopUtc;
        private SupervisorEndpoint.Target closingStudio;
        private bool shutdownRestart;
        internal bool RestartRequested {get;private set;}
        private string currentState;
        private int lastPending = -1;
        private int currentCode = -1;
        private bool statusDirty = true;
        private string pollIssue = "none", lastIssue = "none", lastIssueAt = "", statusDelayAt = "";
        private int publishFailures, retryTicks;
        private readonly DateTime sessionStartedUtc;

        [DllImport("user32.dll", SetLastError = true)]
        private static extern bool RegisterHotKey(IntPtr hwnd, int id, uint modifiers, uint key);
        [DllImport("user32.dll")]
        private static extern bool UnregisterHotKey(IntPtr hwnd, int id);
        [DllImport("user32.dll")]
        private static extern bool AllowSetForegroundWindow(int processId);

        private readonly bool isolated;
        public TrayWindow(string rootPath,bool isolated=false)
        {
            this.isolated=isolated;
            root = Path.GetFullPath(rootPath);
            bridge = Path.Combine(root, "data", "bridge");
            pending = Path.Combine(bridge, "pending");
            running = Path.Combine(bridge, "running");
            statusPath = Path.Combine(bridge, "status.json");
            Directory.CreateDirectory(pending);
            Directory.CreateDirectory(running);
            queue=new QueueStore(root);TrayHost.RecoverQueue(queue);
            sessionStartedUtc = DateTime.UtcNow;
            activityPath = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                "ReflexCore", "runtime", "activity.json");
            currentState = "ready";
            captureSignalPath = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"ReflexCore","runtime","hud-capture.signal");

            ShowInTaskbar = false;
            WindowState = FormWindowState.Minimized;
            FormBorderStyle = FormBorderStyle.FixedToolWindow;
            Text = "ReflexCore Bridge";

            toast = new SilentToast();
            hud = new ActivityHud();
            var menuRenderer=ReflexCore.Presentation.DarkMenuRenderer.ForTray();
            menu = new ContextMenuStrip{Renderer=menuRenderer};
            statusMenu = new ToolStripMenuItem("Status: ready");
            statusMenu.Enabled = false;
            activityMenu = new ToolStripMenuItem("Activity: idle");
            activityMenu.Enabled = false;
            hudMenu=new ToolStripMenuItem("Hide Classic widget");
            hudMenu.Click += delegate { ToggleHud(); };
            menu.Items.Add(hudMenu);
            menu.Items.Add("Open Studio", null, delegate(object s, EventArgs e) {
                string native = Path.Combine(root, "ui", "bin", "Release", "net48", "ReflexCore.StudioHost.exe");
                if (File.Exists(native))
                {
                    using (Process.Start(new ProcessStartInfo(native, "\"" + root.TrimEnd(Path.DirectorySeparatorChar) + "\"")
                        { WorkingDirectory=root, UseShellExecute=false })) { }
                    return;
                }
                string center = Path.Combine(root, "tools", "ReflexCore-ControlCenter.ps1");
                string ps = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.System), @"WindowsPowerShell\v1.0\powershell.exe");
                Process.Start(new ProcessStartInfo { FileName=ps, Arguments="-NoProfile -ExecutionPolicy Bypass -File \"" + center + "\"",WorkingDirectory=root,UseShellExecute=false,CreateNoWindow=true });
            });
            menu.Items.Add("Open Shelf", null, delegate { OpenShelf(); });
            if(!isolated)
            {
                hud.ConfigureClassicWidget();
                companionHost=new CompanionHost(root,bridge,hud);
                var companionMenu=new ToolStripMenuItem("Show ReflexCompanion 3D");
                companionMenu.Click+=delegate {
                    if(companionHost.CompanionRequested)companionHost.Hide3D();
                    else companionHost.Show3D();
                };
                menu.Opening+=delegate {
                    companionMenu.Text=companionHost.CompanionRequested?"Hide ReflexCompanion 3D":"Show ReflexCompanion 3D";
                };
                menu.Items.Insert(1,companionMenu);
                var classicMenu=new ContextMenuStrip{Renderer=menuRenderer};
                var gpuNamesOption=new ToolStripMenuItem("Show graphics card names");
                gpuNamesOption.Click+=delegate{companionHost.SetClassicGpuNames(!hud.ClassicGpuNames);};
                var clickOption=new ToolStripMenuItem("Click through");
                clickOption.Click+=delegate{companionHost.SetClassicClickThrough(!hud.ClassicClickThrough);};
                classicMenu.Items.AddRange(new ToolStripItem[]{gpuNamesOption,clickOption,new ToolStripSeparator(),
                    new ToolStripMenuItem("Hide Classic widget",null,(s,e)=>SetHudVisible(false))});
                classicMenu.Opening+=delegate{
                    gpuNamesOption.Checked=hud.ClassicGpuNames;
                    clickOption.Checked=hud.ClassicClickThrough;
                };
                hud.ContextMenuStrip=classicMenu;
                hud.Disposed+=delegate{classicMenu.Dispose();};
                var widgetOptions=new ToolStripMenuItem("Widget");
                widgetOptions.DropDown.Renderer=menuRenderer;
                widgetOptions.DropDownOpening+=delegate {
                    while(widgetOptions.DropDownItems.Count>0)widgetOptions.DropDownItems[0].Dispose();
                    var entries=widgetOptions.DropDownItems;
                    if(companionHost.Running)
                    {
                        entries.Add("Restart 3D",null,(s,e)=>companionHost.Restart3D());
                    }
                    var input=new ToolStripMenuItem("3D mouse interaction"){Checked=companionHost.MouseInteractionEnabled()};
                    input.Click+=(s,e)=>{
                        try
                        {
                            bool enabled=companionHost.ToggleMouseInteraction();
                            toast.Display(enabled?"3D mouse interaction enabled":"3D mouse interaction disabled");
                        }
                        catch(IOException){toast.Display("Could not save the 3D mouse setting");}
                        catch(UnauthorizedAccessException){toast.Display("Could not save the 3D mouse setting");}
                    };
                    entries.Add(input);
                    var classic=new ToolStripMenuItem("Classic options");
                    classic.DropDown.Renderer=menuRenderer;
                    hud.AddClassicActions(classic.DropDownItems,companionHost.SetClassicClickThrough);
                    entries.Add(classic);
                };
                widgetOptions.DropDownItems.Add("Settings");
                menu.Items.Add(widgetOptions);
            }
            menu.Items.Add("Stop task · Ctrl+Alt+P", null, delegate(object s, EventArgs e) { StopJob(); });
            var toolsMenu=new ToolStripMenuItem("More");
            toolsMenu.DropDown.Renderer=menuRenderer;
            toolsMenu.DropDownItems.Add("Run next eligible job", null, delegate(object s, EventArgs e) { StartPending(true); });
            toolsMenu.DropDownItems.Add("Stop all · Reflex + Ollama", null, delegate(object s, EventArgs e) {
                // Immediate local signal for Shared Control, then async unload local Ollama models.
                try{
                    File.WriteAllText(Path.Combine(bridge,"global-stop.signal"),TimeUtc());
                    StopAllJobs();
                    string ps=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.System),@"WindowsPowerShell\v1.0\powershell.exe");
                    string manager=Path.Combine(root,"tools","ReflexCore-Models.ps1");
                    Process.Start(new ProcessStartInfo{FileName=ps,Arguments="-NoProfile -NonInteractive -ExecutionPolicy Bypass -File \""+manager+"\" -Action StopAll",
                        WorkingDirectory=root,UseShellExecute=false,CreateNoWindow=true});
                }catch{SetState("error",-1,"Stop-all failed; review supervised tasks");}
            });
            toolsMenu.DropDownItems.Add("Open ReflexCore folder", null, delegate(object s, EventArgs e) {
                Process.Start("explorer.exe", root);
            });
            toolsMenu.DropDownItems.Add("Emergency stop · Ctrl+Alt+F10", null, delegate { EmergencyStopAgents(); });
            menu.Items.Add(toolsMenu);
            menu.Items.Add(new ToolStripSeparator());
            menu.Items.Add("Restart",null,(s,e)=>RequestShutdown(true));
            menu.Items.Add("Exit",null,(s,e)=>RequestShutdown(false));

            icon = new NotifyIcon();
            icon.ContextMenuStrip = menu;
            icon.Icon = SystemIcons.Information;
            icon.Text = "ReflexCore | ready";
            icon.Visible = !isolated;
            string dragonIcon = Path.Combine(root,"assets","reflexcore.ico");
            if(File.Exists(dragonIcon)) { try { icon.Icon = new Icon(dragonIcon); } catch(Exception) {} }
            icon.MouseDoubleClick += delegate(object s, MouseEventArgs e) {
                string center = Path.Combine(root, "tools", "ReflexCore-ControlCenter.ps1");
                string ps = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.System), @"WindowsPowerShell\v1.0\powershell.exe");
                Process.Start(new ProcessStartInfo {
                    FileName = ps,
                    Arguments = "-NoProfile -ExecutionPolicy Bypass -File \"" + center + "\"",
                    WorkingDirectory = root,
                    UseShellExecute = false,
                    CreateNoWindow = true
                });
            };
icon.MouseClick += delegate(object s, MouseEventArgs e) {
                if (e.Button != MouseButtons.Left) return;
                string center = Path.Combine(root, "tools", "ReflexCore-ControlCenter.ps1");
                string ps = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.System), @"WindowsPowerShell\v1.0\powershell.exe");
                Process.Start(new ProcessStartInfo {
                    FileName = ps,
                    Arguments = "-NoProfile -ExecutionPolicy Bypass -File \"" + center + "\"",
                    WorkingDirectory = root,
                    UseShellExecute = false,
                    CreateNoWindow = true
                });
            };

            // Force creation of a Win32 handle to receive WM_HOTKEY while hidden.
            IntPtr hwnd = Handle;
            hotkeyRegistered = !isolated && RegisterHotKey(hwnd, HotkeyId, 0x4003u, 0x50u); // ALT+CTRL+NOREPEAT, P
            if(!isolated)RegisterHotKey(hwnd,7814,0x4003u,0x48u); // Ctrl+Alt+H
            emergencyHotkeyRegistered = !isolated && RegisterHotKey(hwnd, 7815, 0x4003u, 0x79u);
            supervisor = new SupervisorEndpoint(root, SupervisorRole.Tray);
            PublishStatus();
            if(!isolated)SetHudVisible(companionHost.ClassicPreferred);

            tick = new System.Windows.Forms.Timer();
            tick.Interval = 450;
            tick.Tick += delegate { PollBridge(); };
            if(!isolated)tick.Start();
            if (!hotkeyRegistered) Notify("Ctrl+Alt+P unavailable; use tray Stop");
        }

        private void OpenShelf()
        {
            try
            {
                var owner = SupervisorEndpoint.Resolve(root, SupervisorRole.Studio);
                if (owner != null)
                {
                    if (!owner.Request(SupervisorCommand.Shelf)) Notify("Reopen Studio to use Shelf");
                    return;
                }
                string native = Path.Combine(root, "ui", "bin", "Release", "net48", "ReflexCore.StudioHost.exe");
                if (!isolated && File.Exists(native))
                {
                    using (Process.Start(new ProcessStartInfo(native, "\"" + root.TrimEnd(Path.DirectorySeparatorChar) + "\" Shelf")
                        { WorkingDirectory=root, UseShellExecute=false })) { }
                    return;
                }
            }
            catch (System.ComponentModel.Win32Exception) { }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
            Notify("Shelf needs the installed Studio host");
        }

        protected override void SetVisibleCore(bool value)
        {
            base.SetVisibleCore(false);
        }

        protected override void WndProc(ref Message m)
        {
            if(m.Msg==WmHotkey && m.WParam.ToInt32()==7815){EmergencyStopAgents();return;}
            if(m.Msg==WmHotkey && m.WParam.ToInt32()==7814){ToggleHud();return;}
            if (m.Msg == WmHotkey && m.WParam.ToInt32() == HotkeyId)
            {
                StopJob();
                return;
            }
            base.WndProc(ref m);
        }

        private void ToggleHud()
        {
            SetHudVisible(!hudEnabled);
        }

        private void SetHudVisible(bool visible)
        {
            if(companionHost!=null && companionHost.ClassicPreferred!=visible)companionHost.RememberClassic(visible);
            hudEnabled=visible;
            hudMenu.Text=hudEnabled?"Hide Classic widget":"Show Classic widget";
            if(hudEnabled)hud.Show();else hud.Hide();
        }

        private static string TimeUtc()
        {
            return DateTime.UtcNow.ToString("yyyy-MM-ddTHH:mm:ss.fffZ", System.Globalization.CultureInfo.InvariantCulture);
        }

        private int PendingCount()
        {
            return Directory.GetFiles(pending, "*.job").Length;
        }

        private void PollBridge()
        {
            string phase = "shutdown";
            try
            {
                if (CheckShutdown()) return;
                phase = "queue";
                Pump();
                if (exiting) return;
                phase = "activity";
                PollActivity();
                SetIssue("none");
            }
            catch (Exception) { SetIssue(phase); }
            finally { if (!exiting) PublishStatus(); }
        }

        private void SetIssue(string issue)
        {
            if (pollIssue == issue) return;
            pollIssue = issue;
            statusDirty = true;
            if (issue == "none") return;
            lastIssue = issue;
            lastIssueAt = TimeUtc();
            if (issue == "queue") Notify("Queue check failed. Retrying automatically.");
            else if (issue == "shutdown") Notify("Could not confirm Studio shutdown");
        }

        // Status is an observation. A busy reader must never abort a launched worker,
        // change its result, or cause another write inside an exception handler.
        private void PublishStatus()
        {
            if (!statusDirty) return;
            if (retryTicks > 0) { retryTicks--; return; }
            try
            {
                string count;
                try { count = PendingCount().ToString(CultureInfo.InvariantCulture); }
                catch (IOException) { count = "null"; SetIssue("queue"); }
                catch (UnauthorizedAccessException) { count = "null"; SetIssue("queue"); }
                string json = "{\"schema\":\"reflexcore.bridge.v1\",\"state\":\"" + currentState +
                    "\",\"at_utc\":\"" + TimeUtc() + "\",\"exit_code\":" + currentCode.ToString(CultureInfo.InvariantCulture) +
                    ",\"pending\":" + count + ",\"owner\":\"" + supervisor.Generation.ToString("N") +
                    "\",\"issue\":\"" + pollIssue + "\",\"last_issue\":\"" + lastIssue +
                    "\",\"last_issue_at\":\"" + lastIssueAt + "\",\"status_delay_at\":\"" + statusDelayAt +
                    "\",\"hotkey_registered\":" + (hotkeyRegistered ? "true" : "false") + "}";
                SupervisorEndpoint.Publish(statusPath, json);
                statusDirty = false;
                publishFailures = 0;
            }
            catch (Exception)
            {
                if (publishFailures == 0) statusDelayAt = TimeUtc();
                if (publishFailures == 2) Notify("Tray status delayed. Check the queue in Studio.");
                publishFailures = Math.Min(3, publishFailures + 1);
                retryTicks = publishFailures == 1 ? 0 : publishFailures == 2 ? 2 : 10;
            }
        }

        private void Notify(string message)
        {
            if (isolated || String.IsNullOrEmpty(message)) return;
            try { toast.Display(message); }
            catch (Exception) { if (pollIssue == "none") SetIssue("activity"); }
        }

        private void SetState(string state, int code, string notification)
        {
            currentState = state;
            currentCode = code;
            statusDirty = true;
            try
            {
                icon.Text = "ReflexCore | " + state;
                statusMenu.Text = "Status: " + state;
                if (state == "running") icon.Icon = SystemIcons.Application;
                else if (state == "failed" || state == "error") icon.Icon = SystemIcons.Error;
                else if (state == "stopped") icon.Icon = SystemIcons.Warning;
                else icon.Icon = SystemIcons.Information;
                string dragon = Path.Combine(root,"assets","reflexcore.ico");
                if (File.Exists(dragon)) icon.Icon = new Icon(dragon);
            }
            catch (Exception) { if (pollIssue == "none") SetIssue("activity"); }
            Notify(notification);
        }

        // Never render raw strings from another process into the UI.
        // This intentionally accepts ONLY a small finite set of safe status enums.
        private static string StageText(string stage)
        {
            switch(stage)
            {
                case "ready": return "Ready";
                case "observing": return "Observing";
                case "capturing": return "Capturing";
                case "thinking": return "Thinking";
                case "deciding": return "Choosing action";
                case "awaiting_effect": return "Waiting for effect";
                case "executing": return "Executing";
                case "verifying": return "Verifying";
                case "verified": return "Effect verified";
                case "human_override": return "Operator override";
                case "completed": return "Goal completed";
                case "failed": return "Failed or rejected";
                case "stopped": return "Stopped";
                default: return "";
            }
        }
        internal static string Value(string json,string key)
        {
            Match match=Regex.Match(json,"\""+Regex.Escape(key)+"\"\\s*:\\s*\"([a-z0-9_.-]{1,40})\"");
            return match.Success?match.Groups[1].Value:"";
        }
        internal static double TokensPerSecond(string json)
        {
            Match match=Regex.Match(json,"\"last_tps\"\\s*:\\s*(\\d{1,4}(?:\\.\\d{1,2})?)\\s*(?=[,}])");
            if(!match.Success)return 0;
            double v;
            return double.TryParse(match.Groups[1].Value,NumberStyles.AllowDecimalPoint,
                CultureInfo.InvariantCulture,out v)&&v<=1000? v:0;
        }

        private static bool Fresh(DateTime measuredUtc,DateTime now)
        {
            double age=(now-measuredUtc).TotalSeconds;
            return age>=-10 && age<=65;
        }

        internal static bool ActivityVisible(string source,DateTime measuredUtc,DateTime now)
        {
            return Fresh(measuredUtc,now) &&
                (source!="citadel_rust" || now-measuredUtc<=TimeSpan.FromSeconds(6));
        }

        private static DateTime ActivityTime(string json,string field)
        {
            Match stamp=Regex.Match(json,"\""+field+"\"\\s*:\\s*\"(\\d{4}-\\d{2}-\\d{2}T\\d{2}:\\d{2}:\\d{2}(?:\\.\\d{1,7})?(?:Z|\\+00:00))\"");
            DateTimeOffset at;
            return stamp.Success && DateTimeOffset.TryParse(stamp.Groups[1].Value,CultureInfo.InvariantCulture,
                DateTimeStyles.AssumeUniversal,out at)?at.UtcDateTime:DateTime.MinValue;
        }

        internal static DateTime ModelSampleTime(string json,DateTime activityUtc,out bool precise)
        {
            // Legacy VisionLoop records carry only at_utc. New producers may provide actual measurement time.
            precise=Regex.IsMatch(json,"\"last_tps_utc\"\\s*:");
            return precise?ActivityTime(json,"last_tps_utc"):activityUtc;
        }

        internal static bool CaptureSignalActive(DateTime writtenUtc,DateTime now)
        {
            return writtenUtc<=now && now-writtenUtc<=CaptureSignalLifetime;
        }

        private void PollActivity()
        {
            var now=DateTime.UtcNow;
            // A terminated capture worker can leave its marker behind.
            bool capturing=CaptureSignalActive(File.GetLastWriteTimeUtc(captureSignalPath),now);
            if(capturing || !hudEnabled) { if(hud.Visible) hud.Hide(); }
            else if(!hud.Visible){ hud.Reposition(); hud.Show(); }
            hud.RefreshResources();
            if(!ActivityVisible(lastActivitySource,activeStageUtc,now) && lastActivityStage!="")
            {
                lastActivityStage="";lastActivitySource="";
                activityMenu.Text="Activity: idle";
                icon.Text="ReflexCore | "+currentState;
                hud.RefreshStatus("Idle");
            }
            if(File.Exists(activityPath))
            {
                try
                {
                    var file= new FileInfo(activityPath);
                    var written=file.LastWriteTimeUtc;
                    if(written!=lastActivityWriteUtc && file.Length<=2048)
                    {
                        string json=File.ReadAllText(activityPath);
                        if(RenderActivity(json,now)) lastActivityWriteUtc=written;
                    }
                }
                catch(IOException) {} // A producer may be replacing the activity file.
                catch(UnauthorizedAccessException) {}
            }
            if(hud.Visible||hud.feedWhenHidden) hud.RefreshThroughput(modelRate,modelSampleUtc,now,modelSampleTimePrecise);
            if(companionHost!=null)companionHost.Update(lastPending<0?0:lastPending,currentState,capturing,SetHudVisible);
        }

        private bool RenderActivity(string json,DateTime now)
        {
            if(json.Length>2048||Value(json,"schema")!="reflexcore.activity.v1")return false;
            DateTime at=ActivityTime(json,"at_utc");
            string source=Value(json,"source");
            if(!ActivityVisible(source,at,now))return at!=DateTime.MinValue;
            if(source!="citadel_rust"&&source!="shared_control"&&source!="vision_loop")return false;
            string stage=Value(json,"stage");
            string label=StageText(stage);
            if(label.Length==0)return false;
            string origin=source=="shared_control"?"Shared Control":source=="vision_loop"?"VisionLoop":"Citadel";
            if(source=="vision_loop")
            {
                double rate=TokensPerSecond(json);
                bool precise;
                DateTime measured=ModelSampleTime(json,at,out precise);
                if(rate>0 && measured>=modelSampleUtc && Fresh(measured,now))
                {
                    modelRate=rate;
                    modelSampleUtc=measured;
                    modelSampleTimePrecise=precise;
                }
            }
            activeStageUtc=at;
            activityMenu.Text=origin+" — "+label;
            hud.RefreshStatus(origin+" — "+label);
            icon.Text="ReflexCore | "+label;
            bool changed=(stage!=lastActivityStage || source!=lastActivitySource);
            lastActivityStage=stage;lastActivitySource=source;
            bool showProgressToast=source!="citadel_rust" && (stage=="thinking"||stage=="awaiting_effect"||stage=="verified");
            if(changed && (showProgressToast||
                           stage=="failed"||stage=="completed"||stage=="human_override"))
            {
                string message=origin+": "+label;
                toast.Display(message);
                if(companionHost!=null && companionHost.WindowsNotificationsEnabled)
                {
                    try {icon.ShowBalloonTip(2200,"ReflexCore",message,ToolTipIcon.Info);}catch{}
                }
            }
            return true;
        }

        private string[] Jobs()
        {
            string[] jobs = Directory.GetFiles(pending, "*.job");
            Array.Sort(jobs, StringComparer.OrdinalIgnoreCase);
            return jobs;
        }

        private bool RetireFailedStart()
        {
            string terminal=queue.FinishUnstarted(failedStartClaim);
            if(terminal==null)return false;
            failedStartClaim=null;
            if(terminal=="cancelled")SetState("stopped",-1,"Task cancelled before launch");
            else if(terminal=="failed")SetState("failed",-1,"Invalid job; no task executed");
            else SetState("error",-1,"Could not find the failed claim; no task executed");
            return true;
        }

        private void StartPending(bool manualRun)
        {
            if (active != null) return;
            if(failedStartClaim!=null && !RetireFailedStart())return;
            if(queue.HasDeferredRecovery){
                long now=Stopwatch.GetTimestamp();
                if(manualRun || now>=nextRecoveryCheck){
                    recoveryAllowsLaunch=queue.RetryDeferredRecovery(ReflexCore.Control.ExtensionRename.InspectPublishedText);
                    nextRecoveryCheck=now+Stopwatch.Frequency;
                }
                if(!recoveryAllowsLaunch)return;
            }
            foreach (string path in Jobs())
            {
                try
                {
                    if(queue.Requested(path,"cancel")){queue.Finish(path,"cancelled");continue;}
                    var info=new FileInfo(path);
                    if((info.Attributes&FileAttributes.ReparsePoint)!=0 || info.Length>256)
                        throw new InvalidDataException("Invalid job file");
                    string[] lines = File.ReadAllLines(path);
                    if (lines.Length != 2) throw new Exception("Invalid job manifest");
                    bool auto = lines[0] == "RUN";
                    if(!auto && lines[0]!="REVIEW")throw new InvalidDataException("Invalid queue mode");
                    string name = lines[1];
                    bool reviewed=queue.Requested(path,"approve");
                    // Run next may resume an older RUN job. It never grants a missing review.
                    if(!auto && !reviewed)continue;
                    if(auto && !manualRun && !reviewed && File.GetCreationTimeUtc(path)<sessionStartedUtc)continue;
                    if(String.Equals(name,"compose-text.ps1",StringComparison.OrdinalIgnoreCase) &&
                        (name!="compose-text.ps1" || auto || !reviewed))continue;
                    if(String.Equals(name,"verify-handoff.ps1",StringComparison.OrdinalIgnoreCase) &&
                        (name!="verify-handoff.ps1" || !reviewed))continue;
                    if (!Regex.IsMatch(name, @"^[a-zA-Z0-9_-]{1,70}\.ps1$"))
                        throw new Exception("Invalid task name");
                    string tasks = Path.Combine(root, "tasks");
                    string script = Path.GetFullPath(Path.Combine(tasks, name));
                    if (!script.StartsWith(tasks + Path.DirectorySeparatorChar, StringComparison.OrdinalIgnoreCase))
                        throw new Exception("Task path outside project");
                    if (!File.Exists(script)) throw new Exception("Task script missing");
                    FileAttributes attr = File.GetAttributes(script);
                    if ((attr & FileAttributes.ReparsePoint) != 0) throw new Exception("Symlink task disallowed");
                    string moved = Path.Combine(running, Path.GetFileName(path));
                    File.Move(path, moved);
                    activeJob = moved;
                    pendingStopClaim = null;
                    cancelled = false;
                    forceStopStarted = false;
                    stopTimedOut = false;
                    cooperativeOnly=name=="notepad-save.ps1" || name=="notepad-visual.ps1" || name=="rename-extensions.ps1";
                    ProcessStartInfo psi = new ProcessStartInfo();
                    psi.FileName = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.System),
                        @"WindowsPowerShell\v1.0\powershell.exe");
                    string file=Path.GetFileName(moved);
                    if(!Regex.IsMatch(file,@"\A[a-zA-Z0-9_-]{1,100}\.job\z"))throw new InvalidDataException("Invalid job filename");
                    psi.Arguments = "-NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File \""
                        +Path.Combine(root,"tools","ReflexCore-QueuedWorker.ps1")+"\" -Manifest "+file;
                    psi.EnvironmentVariables["REFLEXCORE_CLAIM_SCRIPT"]=name;
                    psi.EnvironmentVariables.Remove("REFLEXCORE_HANDOFF_APPROVAL");
                    if(name=="verify-handoff.ps1"){
                        psi.EnvironmentVariables["REFLEXCORE_HANDOFF_APPROVAL"]=queue.ClaimHandoff(moved);
                        var epoch=new DateTime(1970,1,1,0,0,0,DateTimeKind.Utc);
                        var submitted=DateTime.ParseExact(file.Substring(0,17),"yyyyMMddHHmmssfff",
                            System.Globalization.CultureInfo.InvariantCulture,System.Globalization.DateTimeStyles.AssumeUniversal|System.Globalization.DateTimeStyles.AdjustToUniversal);
                        psi.EnvironmentVariables["REFLEX_HANDOFF_SUBMIT_US"]=((submitted-epoch).Ticks/10).ToString();
                        psi.EnvironmentVariables["REFLEX_HANDOFF_LAUNCH_US"]=((DateTime.UtcNow-epoch).Ticks/10).ToString();
                    }
                    psi.WorkingDirectory = root;
                    activeEditor=name=="compose-text.ps1"?queue.ClaimComposition(moved):EditorAttempt.ForScript(name);
                    psi.EnvironmentVariables.Remove("REFLEXCORE_EDITOR_RUN");
                    if(activeEditor!=null)psi.EnvironmentVariables["REFLEXCORE_EDITOR_RUN"]=activeEditor.RunId;
                    psi.UseShellExecute = false;
                    psi.CreateNoWindow = true;
                    psi.WindowStyle = ProcessWindowStyle.Hidden;
                    psi.RedirectStandardOutput = true;
                    psi.RedirectStandardError = true;
                    var launch=new Process();
                    try{
                        launch.StartInfo = psi;
                        launch.OutputDataReceived += delegate(object s, DataReceivedEventArgs e) { /* Discard private output. */ };
                        launch.ErrorDataReceived += delegate(object s, DataReceivedEventArgs e) { /* Discard private output. */ };
                        if(!launch.Start())throw new Exception("Task process could not start");
                        active=launch;
                    }finally{if(active!=launch)launch.Dispose();}
                    // Windows can transfer the caller's foreground permission to this worker only.
                    // The editor still has to observe its exact document in the foreground.
                    if(name=="notepad-save.ps1" || name=="notepad-visual.ps1" || (activeEditor!=null && activeEditor.Composition!=null && activeEditor.Composition.editor=="notepad"))AllowSetForegroundWindow(active.Id);
                    active.BeginOutputReadLine();
                    active.BeginErrorReadLine();
                    SetState("running", -1, "Agent started (Ctrl+Alt+P stops)");
                    return;
                }
                catch (Exception)
                {
                    if(active!=null){
                        // A process already exists (for example setup of its
                        // output streams failed). Do not archive its claim or
                        // remove its evidence first. Use the normal scoped
                        // Stop/exit path, including cooperative-only tasks.
                        pendingStopClaim=activeJob;
                        StopJob();
                        return;
                    }
                    failedStartClaim=activeJob??path;
                    activeJob=null;
                    activeEditor=null;
                    if(!RetireFailedStart()){
                        SetState("error",-1,"Task did not start; terminal publication will be retried");
                        return;
                    }
                }
            }
        }

        private void StopJob()
        {
            if (active == null)
            {
                Notify("No supervised job running");
                return;
            }
            if(cancelled)return;
            var decision=queue.DecideRequest(QueueStore.IdOf(activeJob),"cancel");
            if(decision==QueueDecision.Busy)
            {
                if(pendingStopClaim!=activeJob)Notify("Task is busy; retrying Stop for this task");
                pendingStopClaim=activeJob;
                return;
            }
            pendingStopClaim=null;
            if(decision!=QueueDecision.Applied)
            {
                Notify("Cancellation was not recorded");
                return;
            }
            cancelled = true;
            // Notepad can share a Windows process with private tabs. Its worker stops cooperatively.
            stopDeadline = DateTime.UtcNow.AddMilliseconds(cooperativeOnly ? 30000 : 900);
            SetState("stopping", -1, "Stop requested; waiting for worker cleanup");
        }

        private void PollStop()
        {
            if(!cancelled || stopTimedOut || DateTime.UtcNow<stopDeadline || active.HasExited)return;
            if(!cooperativeOnly && !forceStopStarted){
                forceStopStarted=true;
                stopDeadline=DateTime.UtcNow.AddSeconds(3);
                try {
                    stopHelper=Process.Start(new ProcessStartInfo {
                        FileName=Path.Combine(Environment.SystemDirectory,"taskkill.exe"),
                        Arguments="/PID "+active.Id.ToString()+" /T /F",
                        CreateNoWindow=true,UseShellExecute=false,WindowStyle=ProcessWindowStyle.Hidden
                    });
                    return;
                } catch(System.ComponentModel.Win32Exception) { }
            }
            stopTimedOut=true;
            exitAfterWorker=false;
            SetState("error",-1,"Stop cleanup timed out; the queue is held while the worker is active");
        }

        private void EmergencyStopAgents()
        {
            try {
                string signal = Path.Combine(bridge,"global-stop.signal");
                File.WriteAllText(signal,TimeUtc());
                lastEmergencyStopUtc = File.GetLastWriteTimeUtc(signal);
            }
            catch (IOException) { SetState("error",-1,"Could not broadcast emergency stop"); }
            catch (UnauthorizedAccessException) { SetState("error",-1,"Could not broadcast emergency stop"); }
            StopAllJobs();
        }

        private void StopAllJobs()
        {
            // These manifests belong to this tray supervisor only. Do not touch other Windows processes.
            foreach(string file in Jobs()){
                try{queue.Finish(file,"cancelled");}catch(IOException){}
            }
            if(active!=null)StopJob();
            else SetState("stopped",-1,"All supervised Reflex tasks stopped");
        }
        private void Pump()
        {
            if(pendingStopClaim!=null && pendingStopClaim==activeJob && active!=null)StopJob();
            var stopAt = File.GetLastWriteTimeUtc(Path.Combine(bridge,"global-stop.signal"));
            if (stopAt >= sessionStartedUtc && stopAt > lastEmergencyStopUtc)
            {
                lastEmergencyStopUtc = stopAt;
                StopAllJobs();
            }
            if (supervisor.Consume(SupervisorCommand.Stop)) StopJob();
            if (supervisor.Consume(SupervisorCommand.Exit))
            {
                RequestShutdown(false);
                return;
            }
            queue.CancelPending();
            if (active != null)
            {
                if(pendingStopClaim==null && !active.HasExited && !cancelled && queue.Requested(activeJob,"cancel"))StopJob();
                // Do not race a retained operator stop against this same process's
                // terminal publication if the worker exited while the mutex was busy.
                if(pendingStopClaim!=null && pendingStopClaim==activeJob)return;
                if(cancelled && !active.HasExited && !queue.Requested(activeJob,"cancel"))
                    queue.Request(QueueStore.IdOf(activeJob),"cancel");
                PollStop();
                if (active.HasExited)
                {
                    int code = active.ExitCode;
                    if(stopHelper!=null){stopHelper.Dispose();stopHelper=null;}
                    bool verified=false;
                    string terminal=code==0?"completed":"failed";
                    if(activeJob!=null)
                        terminal=queue.FinishWorker(activeJob,activeEditor,code,cancelled,forceStopStarted||stopTimedOut,out verified);
                    if(terminal==null)return; // A concurrent queue decision owns the lock. Retry on the next tick.
                    active.Dispose();
                    active=null;
                    activeEditor=null;
                    activeJob = null;
                    if (terminal=="cancelled") SetState("stopped", -1, "Agent stopped; see the task receipt");
                    else if (terminal=="completed") SetState("completed", code, verified?"Agent result verified":"Agent finished without verification");
                    else SetState("failed", code, "Agent failed (exit code " + code.ToString() + ")");
                    if(exitAfterWorker)ExitTray();
                }
                return;
            }
            int count = PendingCount();
            if (count != lastPending)
            {
                if (!isolated && count > lastPending && count > 0 && lastPending >= 0)
                    Notify("New local task queued");
                lastPending = count;
                statusDirty = true;
            }
            StartPending(false);
        }

        private void RequestShutdown(bool restartApplication)
        {
            if(exiting || shutdownUntil!=default(DateTime))return;
            shutdownRestart=restartApplication;
            closingStudio=SupervisorEndpoint.Resolve(root,SupervisorRole.Studio);
            if(closingStudio==null)
            {
                RestartRequested=shutdownRestart;
                ExitTray();
                return;
            }
            if(!closingStudio.Request(SupervisorCommand.Exit))
            {
                closingStudio=null;
                Notify("Studio ownership changed. Try again.");
                return;
            }
            shutdownUntil=DateTime.UtcNow.AddSeconds(6);
        }
        private bool CheckShutdown()
        {
            if(shutdownUntil==default(DateTime))return false;
            if(!closingStudio.IsLive())
            {
                RestartRequested=shutdownRestart;
                shutdownUntil=default(DateTime);
                closingStudio=null;
                ExitTray();
            }
            else if(DateTime.UtcNow>=shutdownUntil)
            {
                closingStudio.WithdrawExit();
                shutdownUntil=default(DateTime);
                closingStudio=null;
                Notify("Studio did not close. Try again after closing its dialog.");
            }
            return true;
        }
        private void ExitTray()
        {
            if (exiting) return;
            if (active != null) {
                exitAfterWorker=true;
                StopJob();
                return;
            }
            exiting = true;
            tick.Stop();
            if (stopHelper != null) stopHelper.Dispose();
            if (hotkeyRegistered) UnregisterHotKey(Handle, HotkeyId);
            if(emergencyHotkeyRegistered)UnregisterHotKey(Handle,7815);
            if(!isolated)UnregisterHotKey(Handle,7814);
            icon.Visible = false;
            icon.Dispose();
            if(companionHost!=null)companionHost.Dispose();
            hud.Close();hud.Dispose();
            toast.Close();
            toast.Dispose();
            menu.Dispose();
            Close();
            Application.ExitThread();
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                if (tick != null) tick.Dispose();
                if (supervisor != null) supervisor.Dispose();
            }
            base.Dispose(disposing);
        }
    }
}
