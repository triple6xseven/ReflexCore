// ReflexCore 0.6.2 | Integrated Ollama management tab. No model text, prompts, tokens or screenshots are logged.
// Accepts only an enumerated local script, typed settings and model IDs returned by local Ollama.
using System;
using System.IO;
using System.Diagnostics;
using System.Drawing;
using System.Text;
using System.Collections.Generic;
using System.Threading.Tasks;
using System.Text.RegularExpressions;
using System.Web.Script.Serialization;
using System.Windows.Forms;

namespace ReflexCore.Control
{
    internal sealed class ThemedModelPicker : ReflexCore.Diagnostics.HostedAction
    {
        readonly ContextMenuStrip menu=new ContextMenuStrip{ShowImageMargin=false,ShowCheckMargin=true};
        internal string SelectedItem {get;private set;}
        internal int ItemCount {get;private set;}
        protected override bool HasMenu {get{return true;}}
        internal ThemedModelPicker():base("No Ollama models")
        {
            AccessibleName="Ollama model";Width=224;Height=34;Enabled=false;
            Disposed+=delegate{menu.Dispose();};
        }
        internal void ReplaceModels(List<string> models,string preferred)
        {
            if(menu.Visible)menu.Close();
            while(menu.Items.Count>0){
                var previous=menu.Items[0];menu.Items.RemoveAt(0);previous.Dispose();
            }
            ItemCount=models.Count;
            SelectModel(models.Contains(preferred)?preferred:models.Count>0?models[0]:null);
            foreach(var model in models){
                var item=new ToolStripMenuItem(model){Checked=model==SelectedItem,AutoSize=true};
                item.Click+=delegate{SelectModel(model);};
                menu.Items.Add(item);
            }
            Enabled=ItemCount>0;
        }
        void SelectModel(string model)
        {
            SelectedItem=model;Text=model??"No Ollama models";
            AccessibleDescription=model;
            foreach(ToolStripMenuItem item in menu.Items)item.Checked=item.Text==model;
        }
        protected override void OnClick(EventArgs e)
        {
            base.OnClick(e);
            if(ItemCount==0)return;
            if(SystemInformation.HighContrast)menu.RenderMode=ToolStripRenderMode.System;
            else menu.Renderer=new ReflexCore.Presentation.DarkMenuRenderer(Surface,BackColor,Highlight,ForeColor);
            menu.Font=Font;
            menu.MinimumSize=new Size(Width,0);
            menu.Show(this,new Point(0,Height+2));
        }
        internal void VerifyMenu()
        {
            var previous=menu.Items.Cast<ToolStripMenuItem>().Select(item=>item.Text).ToList();
            var selection=SelectedItem;
            try{
                ReplaceModels(new List<string>{"fixture:small","fixture:large"},"fixture:small");
                PerformClick();
                if(!menu.Visible || !((ToolStripMenuItem)menu.Items[0]).Checked)
                    throw new InvalidOperationException("The themed model picker did not open with its current selection.");
                menu.Items[1].PerformClick();
                if(SelectedItem!="fixture:large" || Text!=SelectedItem)
                    throw new InvalidOperationException("The themed model picker did not apply the selected model.");
            }finally{ReplaceModels(previous,selection);}
        }
    }

    public sealed class ModelPanel : UserControl
    {
        readonly string root, tool, settings;
        readonly ThemedModelPicker models;
        readonly NumericUpDown minutes;
        readonly Label stage,leaseStatus;
        readonly System.Windows.Forms.Timer leasePollTimer;
        volatile bool leasePollBusy=false;
        readonly Button loadButton,stopButton,allButton,refreshButton,saveButton,benchmarkButton;
        readonly NumericUpDown temp,context,predict,topP,topK,penalty,threads,gpu,seed,keepAlive;
        readonly Color bg=Color.FromArgb(11,19,18), panel=Color.FromArgb(18,35,32), fg=Color.FromArgb(221,244,231), muted=Color.FromArgb(151,187,174), green=Color.FromArgb(143,246,113);
        bool busy;
        volatile int operation=0;
        readonly object modelLaunchGate=new object();
        bool initialSelection;
        string savedModel="qwen3-vl:2b-instruct";
        readonly JavaScriptSerializer json=new JavaScriptSerializer();
        public ModelPanel(string project)
        {
            root=project;tool=Path.Combine(root,"tools","ReflexCore-Models.ps1");settings=Path.Combine(root,"data","settings","ollama-local.json");
            BackColor=bg;ForeColor=fg;Dock=DockStyle.Fill;Font=new Font("Segoe UI",10);
            TableLayoutPanel outer=new TableLayoutPanel{Dock=DockStyle.Fill,ColumnCount=1,RowCount=4,BackColor=bg,Padding=new Padding(14,8,14,8)};
            outer.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
            outer.RowStyles.Add(new RowStyle(SizeType.Absolute,36));outer.RowStyles.Add(new RowStyle(SizeType.AutoSize));
            outer.RowStyles.Add(new RowStyle(SizeType.Percent,100));outer.RowStyles.Add(new RowStyle(SizeType.Absolute,68));
            Controls.Add(outer);
            outer.Controls.Add(new Label{Text="Local models · Ollama",Dock=DockStyle.Fill,ForeColor=fg,
                Font=new Font(Font.FontFamily,12,FontStyle.Bold)},0,0);
            var modelCard=new TableLayoutPanel{Dock=DockStyle.Fill,AutoSize=true,AutoSizeMode=AutoSizeMode.GrowAndShrink,
                ColumnCount=1,RowCount=2,BackColor=panel,Padding=new Padding(12,9,12,3),Margin=new Padding(0,0,0,12)};
            modelCard.Tag=new Action<Color,Color,Color>((card,ink,outline)=>modelCard.BackColor=card);
            modelCard.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
            modelCard.RowStyles.Add(new RowStyle(SizeType.AutoSize));
            modelCard.RowStyles.Add(new RowStyle(SizeType.AutoSize));
            outer.Controls.Add(modelCard,0,1);
            var fields=new FlowLayoutPanel{Dock=DockStyle.Top,AutoSize=true,AutoSizeMode=AutoSizeMode.GrowAndShrink,
                WrapContents=false,Margin=new Padding(0,0,0,5),BackColor=Color.Transparent};
            var commands=new FlowLayoutPanel{Dock=DockStyle.Top,AutoSize=true,AutoSizeMode=AutoSizeMode.GrowAndShrink,
                WrapContents=false,Margin=new Padding(0),BackColor=Color.Transparent};
            modelCard.Controls.Add(fields,0,0);modelCard.Controls.Add(commands,0,1);
            fields.Controls.Add(new Label{Text="Ollama model",ForeColor=fg,AutoSize=true,Margin=new Padding(3,8,7,0),BackColor=Color.Transparent});
            models=new ThemedModelPicker();
            fields.Controls.Add(models);
            fields.Controls.Add(new Label{Text="Minutes",ForeColor=fg,Width=61,Height=30,TextAlign=ContentAlignment.MiddleRight,BackColor=Color.Transparent});
            minutes=new ReflexCore.Diagnostics.Dashboard.ThemedNumericUpDown{Minimum=1,Maximum=240,Value=15,Width=74,BackColor=panel,ForeColor=fg,AccessibleName="Load duration in minutes"};
            fields.Controls.Add(ReflexCore.Diagnostics.HostedChrome.Field(minutes));
            loadButton=MakeModelButton("Load model",()=>Call("Load",true),true);commands.Controls.Add(loadButton);
            stopButton=MakeModelButton("Unload model",()=>Call("Stop",true));commands.Controls.Add(stopButton);
            refreshButton=MakeModelButton("Refresh",()=>Call("List",false));commands.Controls.Add(refreshButton);
            benchmarkButton=MakeModelButton("Test text ×3",()=>Call("Benchmark",false));commands.Controls.Add(benchmarkButton);
            allButton=MakeModelButton("Stop all",()=>{
                if(MessageBox.Show("Stop ReflexCore tasks and unload all local Ollama models?\nThis also unloads models in use by other Ollama clients.","ReflexCore — Confirm Stop All",MessageBoxButtons.YesNo,MessageBoxIcon.Warning)==DialogResult.Yes)EmergencyStop();
            },false,true);commands.Controls.Add(allButton);
            var settingsPane=new Panel{Dock=DockStyle.Fill,BackColor=bg};outer.Controls.Add(settingsPane,0,2);
            var selector=new FlowLayoutPanel{Dock=DockStyle.Top,Height=44,WrapContents=false};
            var sections=new Panel{Dock=DockStyle.Fill};
            settingsPane.Controls.Add(sections);settingsPane.Controls.Add(selector);
            var basic=new Panel{Dock=DockStyle.Fill,BackColor=bg};
            var advanced=new Panel{Dock=DockStyle.Fill,BackColor=bg,Visible=false};
            sections.Controls.Add(advanced);sections.Controls.Add(basic);
            var basicButton=MakeModelButton("Basic",()=>{advanced.Hide();basic.Show();basic.BringToFront();});
            var advancedButton=MakeModelButton("Advanced",()=>{basic.Hide();advanced.Show();advanced.BringToFront();});
            basicButton.SelectAction(true);
            basicButton.Click+=delegate{basicButton.SelectAction(true);advancedButton.SelectAction(false);};
            advancedButton.Click+=delegate{basicButton.SelectAction(false);advancedButton.SelectAction(true);};
            selector.Controls.Add(basicButton);selector.Controls.Add(advancedButton);
            var basicFlow=SettingsFlow();var advancedFlow=SettingsFlow();
            temp=Field(basicFlow,"Temperature",0m,2m,0.05m,2,"Use 0 for repeatable decisions. Higher values increase variety.");
            context=Field(basicFlow,"Context (num_ctx)",512m,8192m,256m,0,"Context size defaults to 2048. At 4096 or more, expect higher RAM and VRAM use.");
            predict=Field(basicFlow,"Output tokens (num_predict)",1m,512m,1m,0,"Maximum response length. A shorter limit may speed up inference or cut off JSON.");
            topP=Field(basicFlow,"Top-p",0.05m,1m,0.05m,2,"Probability cutoff for selecting tokens. It controls response variety.");
            keepAlive=Field(basicFlow,"Keep alive (min)",1m,240m,1m,0,"How long the model stays loaded after a request.");
            topK=Field(advancedFlow,"Top-k",1m,100m,1m,0,"Maximum number of candidates for the next token.");
            penalty=Field(advancedFlow,"Repeat penalty",0.8m,2m,0.05m,2,"Controls how strongly the model avoids repeating tokens. Use 1 to disable.");
            threads=Field(advancedFlow,"CPU threads (0 = auto)",0m,32m,1m,0,"CPU threads for inference. Use 0 for automatic selection.");
            gpu=Field(advancedFlow,"GPU layers (-1 = auto)",-1m,99m,1m,0,"Layers assigned to the GPU. High values may exhaust 4 GB of VRAM.");
            seed=Field(advancedFlow,"Seed (-1 = auto)",-1m,2147483647m,1m,0,"A fixed seed improves repeatability. Use -1 for the default.");
            advancedFlow.Controls.Add(new Label{Text="These settings apply to local Qwen in Shared Control. OpenAI API and Citadel use their own settings.",
                ForeColor=muted,AutoSize=true,Dock=DockStyle.Top,Margin=new Padding(8,12,8,8)});
            basic.Controls.Add(new ReflexCore.Diagnostics.HostedScrollPanel(basicFlow));
            advanced.Controls.Add(new ReflexCore.Diagnostics.HostedScrollPanel(advancedFlow));
            var footer=new TableLayoutPanel{Dock=DockStyle.Fill,ColumnCount=2,RowCount=2};footer.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));footer.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));
            footer.RowStyles.Add(new RowStyle(SizeType.Absolute,30));footer.RowStyles.Add(new RowStyle(SizeType.Absolute,29));outer.Controls.Add(footer,0,3);
            stage=new Label{Text="Checking Ollama status…",Dock=DockStyle.Fill,ForeColor=muted,TextAlign=ContentAlignment.MiddleLeft,AutoEllipsis=true};footer.Controls.Add(stage,0,0);
            leaseStatus=new Label{Text="Checking loaded models through Ollama /api/ps",Dock=DockStyle.Fill,ForeColor=green,TextAlign=ContentAlignment.MiddleLeft,AutoEllipsis=true};footer.Controls.Add(leaseStatus,0,1);
            saveButton=MakeModelButton("Save settings",Save);saveButton.Anchor=AnchorStyles.Right;footer.Controls.Add(saveButton,1,0);footer.SetRowSpan(saveButton,2);
            LoadSettings();
            leasePollTimer=new System.Windows.Forms.Timer{Interval=4000};
            leasePollTimer.Tick+=delegate{PollLease();};leasePollTimer.Start();
            Disposed+=delegate{leasePollTimer.Stop();leasePollTimer.Dispose();};
            HandleCreated+=delegate{if(!initialSelection){initialSelection=true;Call("List",false);}PollLease();};
        }
        static TableLayoutPanel SettingsFlow()
        {
            var stack=new TableLayoutPanel{Dock=DockStyle.Top,AutoSize=true,AutoSizeMode=AutoSizeMode.GrowAndShrink,
                ColumnCount=1,RowCount=0,Padding=new Padding(12,9,12,12),BackColor=Color.Transparent};
            stack.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
            return stack;
        }
        NumericUpDown Field(TableLayoutPanel parent,string title,decimal min,decimal max,decimal step,int decimals,string explanation)
        {
            var line=new Panel{Height=75,Dock=DockStyle.Top,BackColor=panel,Margin=new Padding(3,3,3,7)};
            line.Tag=new Action<Color,Color,Color>((card,ink,outline)=>line.BackColor=card);
            var label=new Label{Text=title,Location=new Point(12,8),Width=310,Height=26,ForeColor=fg,
                AutoEllipsis=true,BackColor=Color.Transparent,Font=new Font("Segoe UI",10,FontStyle.Bold)};
            line.Controls.Add(label);
            var n=new ReflexCore.Diagnostics.Dashboard.ThemedNumericUpDown{Minimum=min,Maximum=max,Increment=step,DecimalPlaces=decimals,
                Width=124,BackColor=panel,ForeColor=fg,AccessibleName=title};
            var field=ReflexCore.Diagnostics.HostedChrome.Field(n);field.Top=5;line.Controls.Add(field);
            var hint=new Label{Text=explanation,Location=new Point(12,40),Width=745,Height=28,ForeColor=muted,
                AutoEllipsis=true,BackColor=Color.Transparent};line.Controls.Add(hint);parent.Controls.Add(line);
            line.Resize+=delegate{
                field.Left=Math.Max(12,line.ClientSize.Width-field.Width-12);
                label.Width=Math.Max(1,field.Left-22);
                hint.Width=Math.Max(1,line.ClientSize.Width-24);
            };
            return n;
        }
        ReflexCore.Diagnostics.HostedAction MakeModelButton(string name,Action click,bool primary=false,bool danger=false)
        {
            var b=new ReflexCore.Diagnostics.HostedAction(name,primary,danger){AutoSize=true};
            b.Click+=delegate{try{click();}catch(Exception){stage.Text="Model action failed. Check the local Ollama service.";}};return b;
        }
        static decimal Get(Dictionary<string,object> raw,string key,decimal fallback,decimal min,decimal max)
        {
            try{object v;if(!raw.TryGetValue(key,out v))return fallback;decimal d=Convert.ToDecimal(v,System.Globalization.CultureInfo.InvariantCulture);return d>=min&&d<=max?d:fallback;}catch{return fallback;}
        }
        void LoadSettings()
        {
            Dictionary<string,object> d=new Dictionary<string,object>();
            try{if(File.Exists(settings)&&new FileInfo(settings).Length<16384)d=json.Deserialize<Dictionary<string,object>>(File.ReadAllText(settings,Encoding.UTF8));}catch{}
            object m;
            if(d.TryGetValue("model",out m)&&m is string&&Regex.IsMatch((string)m,@"^[a-zA-Z0-9_.:/-]{1,128}$"))savedModel=(string)m;
            temp.Value=Get(d,"temperature",0m,0m,2m);context.Value=Get(d,"num_ctx",2048m,512m,8192m);
            predict.Value=Get(d,"num_predict",40m,1m,512m);topP.Value=Get(d,"top_p",0.9m,0.05m,1m);
            topK.Value=Get(d,"top_k",40m,1m,100m);penalty.Value=Get(d,"repeat_penalty",1.1m,.8m,2m);
            threads.Value=Get(d,"num_thread",0m,0m,32m);gpu.Value=Get(d,"num_gpu",-1m,-1m,99m);
            seed.Value=Get(d,"seed",-1m,-1m,2147483647m);keepAlive.Value=Get(d,"keep_alive_minutes",30m,1m,240m);
        }
        void Save()
        {
            string name=SelectedModel();if(name.Length==0)throw new InvalidOperationException("Refresh the list, then select an installed model.");
            var data=new Dictionary<string,object>{{"schema","reflexcore.ollama.settings.v1"},{"model",name},
                {"temperature",(double)temp.Value},{"num_ctx",(int)context.Value},{"num_predict",(int)predict.Value},
                {"top_p",(double)topP.Value},{"top_k",(int)topK.Value},{"repeat_penalty",(double)penalty.Value},
                {"num_thread",(int)threads.Value},{"num_gpu",(int)gpu.Value},{"seed",(int)seed.Value},
                {"keep_alive_minutes",(int)keepAlive.Value}};
            Directory.CreateDirectory(Path.GetDirectoryName(settings));
            string tmp=settings+".reflex-tmp-"+Guid.NewGuid().ToString("N");
            try{
                File.WriteAllText(tmp,json.Serialize(data),new UTF8Encoding(false));
                if(File.Exists(settings)){
                    string bak=tmp+".backup";
                    try{File.Replace(tmp,settings,bak);}finally{if(File.Exists(bak))File.Delete(bak);}
                }else File.Move(tmp,settings);
            }finally{if(File.Exists(tmp))File.Delete(tmp);}
            savedModel=name;stage.Text="Settings saved. Shared Control will use them on its next Qwen request.";
        }
        string SelectedModel()
        {
            string s=models.SelectedItem;
            return s!=null&&s.Length<=128&&Regex.IsMatch(s,@"^[a-zA-Z0-9_.:/-]+$")?s:"";
        }
        void Busy(bool value){busy=value;loadButton.Enabled=stopButton.Enabled=refreshButton.Enabled=benchmarkButton.Enabled=!value;allButton.Enabled=true;}
        void EmergencyStop()
        {
            // STOP must not wait for the current model loading or benchmark request to finish.
            lock(modelLaunchGate){
                ++operation;
                try{
                    string path=Path.Combine(root,"data","bridge");Directory.CreateDirectory(path);
                    File.WriteAllText(Path.Combine(path,"global-stop.signal"),DateTime.UtcNow.ToString("o"));
                }catch{}
            }
            // Let the previous owner observe provider completion and handle cancellation.
            busy=false;
            Call("StopAll",false);
        }
        const int ToolResponseChars=65536;
        // Drain both redirected pipes even after detecting an oversized reply.
        // This keeps the child able to finish, without retaining its logs.
        static async Task<string> ReadToolOutputAsync(TextReader reader)
        {
            var buffer=new char[1024];
            var text=new StringBuilder();
            int count;
            while((count=await reader.ReadAsync(buffer,0,buffer.Length).ConfigureAwait(false))!=0){
                if(text!=null){
                    if(count>ToolResponseChars-text.Length)text=null;
                    else text.Append(buffer,0,count);
                }
            }
            return text==null?null:text.ToString();
        }
        static async Task DrainToolErrorsAsync(TextReader reader)
        {
            var buffer=new char[1024];
            while((await reader.ReadAsync(buffer,0,buffer.Length).ConfigureAwait(false))!=0){}
        }
        void Call(string action,bool requiresModel)
        {
            if(busy)return;
            string model=SelectedModel();if(requiresModel&&model.Length==0){stage.Text="Select an installed local model.";return;}
            int span=(int)minutes.Value;
            Busy(true);int myOperation=++operation;
            stage.Text=action=="Load"?"Loading the model…":action=="StopAll"?"Stopping ReflexCore tasks and unloading models…":action=="Benchmark"?"Testing the saved model with one warmup and three text checks…":"Checking Ollama…";
            Task.Run(delegate{
                string response="";string error="";
                try{
                    if(myOperation!=operation)return; // STOP ALL superseded this request.
                    string script=action=="Benchmark"?Path.Combine(root,"tools","Benchmark-ReflexQwen.ps1"):tool;
                    string args=action=="Benchmark"?" -Runs 3 -Warmups 1":" -Action "+action+(model.Length>0?" -Model \""+model+"\"":"")+" -Minutes "+span;
                    var psi=new ProcessStartInfo{FileName=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.System),@"WindowsPowerShell\v1.0\powershell.exe"),
                        Arguments="-NoProfile -NonInteractive -ExecutionPolicy Bypass -File \""+script+"\""+args,
                        WorkingDirectory=root,UseShellExecute=false,CreateNoWindow=true,RedirectStandardOutput=true,RedirectStandardError=true};
                    using(var p=new Process{StartInfo=psi}){
                        lock(modelLaunchGate){
                            if(myOperation!=operation)return;
                            if(!p.Start())throw new Exception("Tool start failed");
                        }
                        var outTask=ReadToolOutputAsync(p.StandardOutput);var errTask=DrainToolErrorsAsync(p.StandardError);
                        if(!p.WaitForExit(action=="Load"?270000:110000)){
                            try{p.Kill();}catch{}throw new Exception("Timeout");
                        }
                        response=outTask.GetAwaiter().GetResult();errTask.GetAwaiter().GetResult();
                        if(response==null)throw new Exception("Local tool response exceeded size limit");
                        // Failed fixed-model tasks still provide a sanitized result record.
                        if(p.ExitCode!=0 && action!="Benchmark" && action!="Stop" && action!="StopAll")throw new Exception("Local manager returned error code "+p.ExitCode);
                    }
                }catch(Exception ex){error=ex.GetType().Name;}
                if(IsDisposed||!IsHandleCreated)return;
                try{BeginInvoke((Action)(()=>{
                    if(myOperation!=operation)return;
                    Busy(false);
                    if(error.Length>0){stage.Text="Ollama / "+error+" — check that the local server is running.";return;}
                    if(action=="List"||action=="Stop"||action=="Load"||action=="StopAll"||action=="Benchmark"){
                        if(action=="Benchmark"){
                            try{
                                var b=json.Deserialize<Dictionary<string,object>>(response);
                                if(Convert.ToString(b["schema"])!="reflexcore.model.benchmark.v1")throw new Exception();
                                object blocker;
                                b.TryGetValue("blocked",out blocker);
                                if(Object.Equals(b["cancelled"],true))stage.Text="Text test stopped. No further requests will run.";
                                else if(Convert.ToString(blocker)=="admission")stage.Text="Model slot unavailable. Check pending work and available memory.";
                                else if(Convert.ToString(blocker)=="not-local")stage.Text="Choose an installed local GGUF model and save its settings.";
                                else if(Convert.ToString(blocker)=="deadline")stage.Text="The text test reached its time limit. Check model readiness.";
                                else if(blocker!=null)stage.Text="No verified local completion. Check the provider before retrying.";
                                else stage.Text=Convert.ToString(b["model"])+" · verified "+b["success"]+"/"+b["runs"]+" text replies"+
                                    (b["p95_ms"]==null?"":" · p50 "+b["p50_ms"]+" ms · p95 "+b["p95_ms"]+" ms");
                            }catch{stage.Text="Text test unavailable. See Diagnostics.";}
                        }else if(action=="List"){
                            try{
                                var obj=json.Deserialize<Dictionary<string,object>>(response);
                                if(Convert.ToString(obj["schema"])!="reflexcore.models.status.v1")throw new Exception();
                                var installed=obj["installed"] as System.Collections.IEnumerable;
                                var names=new List<string>();
                                if(installed!=null)foreach(object v in installed){string name=v as string;if(name!=null&&Regex.IsMatch(name,@"^[a-zA-Z0-9_.:/-]{1,128}$"))names.Add(name);}
                                models.ReplaceModels(names,savedModel);
                                var loaded=obj["loaded"] as System.Collections.IEnumerable;int count=0;
                                if(loaded!=null)foreach(object v in loaded)count++;
                                object cleanup;
                                obj.TryGetValue("cleanup",out cleanup);
                                string stop=Convert.ToString(cleanup);
                                stage.Text="Ollama · Installed "+models.ItemCount+" · Loaded "+count+
                                    (stop=="pending"?" · Stop requested":stop=="unknown"?" · Cleanup unconfirmed":"");
                            }catch{stage.Text="Invalid response from local Ollama.";}
                        }else{
                            try{
                                var obj=json.Deserialize<Dictionary<string,object>>(response);
                                if(Convert.ToString(obj["schema"])!="reflexcore.models.action.v1")throw new InvalidOperationException();
                                if(action=="Load"){
                                    if(!Equals(obj["verified_loaded"],true))throw new InvalidOperationException();
                                    stage.Text="Model loaded. Unload timer set for "+span+" min.";
                                }else{
                                    string cleanup=Convert.ToString(obj["cleanup"]);
                                    stage.Text=cleanup=="confirmed"?"Model cleanup confirmed.":cleanup=="pending"?
                                        "Cancellation requested. Model cleanup is pending.":"Model cleanup remains unconfirmed.";
                                }
                            }catch{stage.Text="Model action result unavailable.";}
                            PollLease();
                        }
                    }
                }));}catch{}
            });
        }
        // Direct, read-only status polling; avoids launching PowerShell every four seconds.
        // The short-lived loader process is not evidence that Ollama unloaded the model.
        void PollLease()
        {
            if(leasePollBusy||busy||IsDisposed||!IsHandleCreated)return;
            leasePollBusy=true;
            Task.Run(delegate{
                string result="Model load status unknown";
                try{
                    var request=(System.Net.HttpWebRequest)System.Net.WebRequest.Create("http://127.0.0.1:11434/api/ps");
                    request.Proxy=null;request.Method="GET";request.Timeout=1800;request.ReadWriteTimeout=1800;
                    string raw;
                    using(var reply=(System.Net.HttpWebResponse)request.GetResponse())
                    using(var reader=new StreamReader(reply.GetResponseStream(),Encoding.UTF8)){
                        raw=reader.ReadToEnd();
                    }
                    if(raw.Length>524288)throw new InvalidOperationException("metadata too large");
                    var serializer=new JavaScriptSerializer();
                    var ps=serializer.Deserialize<Dictionary<string,object>>(raw);
                    object entries;
                    ps.TryGetValue("models",out entries);
                    var loaded=new HashSet<string>(StringComparer.Ordinal);
                    var items=entries as System.Collections.IEnumerable;
                    if(items!=null)foreach(object entry in items){
                        var d=entry as Dictionary<string,object>;if(d==null)continue;
                        object name; if(!d.TryGetValue("name",out name))d.TryGetValue("model",out name);
                        if(name is string)loaded.Add((string)name);
                    }
                    var leasePath=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"ReflexCore","runtime","model-lease.json");
                    if(File.Exists(leasePath)&&new FileInfo(leasePath).Length<4096){
                        var lease=serializer.Deserialize<Dictionary<string,object>>(File.ReadAllText(leasePath,Encoding.UTF8));
                        object modelValue,expiryValue;
                        if(lease!=null&&lease.TryGetValue("model",out modelValue)&&lease.TryGetValue("until_utc",out expiryValue)){
                            string name=Convert.ToString(modelValue),until=Convert.ToString(expiryValue);
                            DateTimeOffset deadline;
                            if(DateTimeOffset.TryParse(until,System.Globalization.CultureInfo.InvariantCulture,System.Globalization.DateTimeStyles.None,out deadline)){
                                int left=(int)Math.Max(0,Math.Ceiling((deadline-DateTimeOffset.UtcNow).TotalSeconds));
                                if(loaded.Contains(name)&&left>0)result="LOADED · "+name+" · "+(left/60)+"m "+(left%60)+"s remaining · until "+deadline.ToLocalTime().ToString("HH:mm:ss");
                                else if(left>0)result="Timer has "+left+"s left. "+name+" is absent from Ollama /api/ps.";
                                else result="Unload timer expired. Loaded models: "+loaded.Count;
                            }else result="Invalid unload time. Loaded models: "+loaded.Count;
                        }else result="Loaded models: "+loaded.Count+" · No active session recorded";
                    }else result="Loaded models: "+loaded.Count+" · Unload timer inactive";
                }catch(Exception){result="Unable to verify loaded models through Ollama /api/ps";}
                try{if(!IsDisposed&&IsHandleCreated)BeginInvoke((Action)(()=>{leaseStatus.Text=result;leasePollBusy=false;}));
                    else leasePollBusy=false;
                }catch{leasePollBusy=false;}
            });
        }
        public static void SelfTest(string project)
        {
            if(!File.Exists(Path.Combine(project,"tools","ReflexCore-Models.ps1")))throw new Exception("Model control script missing");
            if(!File.Exists(Path.Combine(project,"tools","ReflexCore-Diagnostics.cs")))throw new Exception("Dashboard source missing");
            Console.WriteLine("[ReflexCore] Integrated Models/Diagnostics UI compiled; model guard files present.");
        }
    }
}
