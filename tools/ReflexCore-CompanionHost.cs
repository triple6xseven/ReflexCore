using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Web.Script.Serialization;
using System.Windows.Forms;

namespace ReflexCore.Bridge
{
    // Windows makes a transparent window transparent to every mouse button.
    // Route physical right and middle clicks using the renderer hit test.
    internal sealed class RightClickRouter : IDisposable
    {
        private delegate IntPtr MouseHook(int code,IntPtr message,IntPtr data);
        [StructLayout(LayoutKind.Sequential)] private struct Point { public int X,Y; }
        [StructLayout(LayoutKind.Sequential)] private struct Rect { public int Left,Top,Right,Bottom; }
        [DllImport("user32.dll")] private static extern IntPtr SetWindowsHookEx(int id,MouseHook callback,IntPtr module,uint thread);
        [DllImport("kernel32.dll",CharSet=CharSet.Unicode)] private static extern IntPtr GetModuleHandle(string name);
        [DllImport("user32.dll")] private static extern bool UnhookWindowsHookEx(IntPtr hook);
        [DllImport("user32.dll")] private static extern IntPtr CallNextHookEx(IntPtr hook,int code,IntPtr message,IntPtr data);
        [DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr window);
        [DllImport("user32.dll")] private static extern int GetWindowLong(IntPtr window,int index);
        [DllImport("user32.dll")] private static extern int SetWindowLong(IntPtr window,int index,int value);
        [DllImport("user32.dll")] private static extern bool SetLayeredWindowAttributes(IntPtr window,uint key,byte alpha,uint flags);
        [DllImport("user32.dll")] private static extern bool GetWindowRect(IntPtr window,out Rect rect);
        [DllImport("user32.dll")] private static extern IntPtr WindowFromPoint(Point point);
        [DllImport("user32.dll")] private static extern IntPtr GetAncestor(IntPtr window,uint flags);
        [DllImport("user32.dll")] private static extern IntPtr GetWindow(IntPtr window,uint direction);
        [DllImport("user32.dll")] private static extern bool ScreenToClient(IntPtr window,ref Point point);
        [DllImport("user32.dll")] private static extern bool PostMessage(IntPtr window,uint message,IntPtr wParam,IntPtr lParam);

        private readonly MouseHook callback;
        private readonly bool rectangularWidget;
        private IntPtr hook, pressedTarget;
        private IntPtr middleTarget;
        internal Func<int,int,bool> RendererHit;
        internal Action<bool> ClassicDrag;
        private bool attempted;
        internal IntPtr Target;
        internal bool Ready {get{return hook!=IntPtr.Zero && Target!=IntPtr.Zero;}}
        internal bool OwnsMiddle(IntPtr renderer){return renderer!=IntPtr.Zero && middleTarget==renderer;}
        internal RightClickRouter(bool rectangularWidget=false){this.rectangularWidget=rectangularWidget;callback=Handle;}
        internal void Start()
        {
            if(attempted)return;
            attempted=true;
            hook=SetWindowsHookEx(14,callback,GetModuleHandle(null),0);
        }

        private IntPtr Handle(int code,IntPtr message,IntPtr data)
        {
            const int down=0x204,up=0x205;
            long button=message.ToInt64();
            if(code>=0 && (button==0x207 || button==0x208) && (Marshal.ReadInt32(data,12)&1)==0)
            {
                var point=new Point{X=Marshal.ReadInt32(data),Y=Marshal.ReadInt32(data,4)};
                if(button==0x208 && middleTarget!=IntPtr.Zero)
                {
                    if(rectangularWidget)ClassicDrag(false);else Send(middleTarget,0x208,point);
                    middleTarget=IntPtr.Zero;
                    return new IntPtr(1);
                }
                if(button==0x207 && Ready && HitTarget(Target,point) && (rectangularWidget || Send(Target,0x207,point)))
                {
                    middleTarget=Target;
                    if(rectangularWidget)ClassicDrag(true);
                    return new IntPtr(1);
                }
            }
            if(code>=0 && (message.ToInt64()==down || message.ToInt64()==up))
            {
                // MSLLHOOKSTRUCT starts with POINT and has flags after mouseData.
                if((Marshal.ReadInt32(data,12)&1)==0)
                {
                    var point=new Point{X=Marshal.ReadInt32(data),Y=Marshal.ReadInt32(data,4)};
                    if(message.ToInt64()==up && pressedTarget!=IntPtr.Zero)
                    {
                        if(rectangularWidget)
                            PostMessage(pressedTarget,0x7b,pressedTarget,new IntPtr((point.X&0xffff)|(point.Y<<16)));
                        else Send(pressedTarget,up,point);
                        pressedTarget=IntPtr.Zero;
                        return new IntPtr(1);
                    }
                    if(message.ToInt64()==down && Ready && HitTarget(Target,point) && (rectangularWidget || Send(Target,down,point)))
                    {
                        pressedTarget=Target;
                        return new IntPtr(1);
                    }
                }
            }
            return CallNextHookEx(hook,code,message,data);
        }

        private bool HitTarget(IntPtr window,Point point)
        {
            if(!rectangularWidget && !InWorkArea(point.X,point.Y))return false;
            Rect rect;
            if(!IsWindowVisible(window) || (rectangularWidget && (GetWindowLong(window,-20)&0x20)==0) ||
                !GetWindowRect(window,out rect) || point.X<rect.Left || point.X>=rect.Right ||
                point.Y<rect.Top || point.Y>=rect.Bottom)return false;
            var foregroundHit=GetAncestor(WindowFromPoint(point),2);
            for(var above=GetWindow(window,3);above!=IntPtr.Zero;above=GetWindow(above,3))
                if(above==foregroundHit)return false;
            if(rectangularWidget)return true;
            return RendererHit!=null && RendererHit(point.X,point.Y);
        }

        internal static bool InWorkArea(int x,int y)
        {
            var point=new System.Drawing.Point(x,y);
            return Screen.FromPoint(point).WorkingArea.Contains(point);
        }

        internal static void ApplyPassthrough(IntPtr window,bool through)
        {
            const int layered=0x80000, transparent=0x20;
            if(window==IntPtr.Zero)return;
            int current=GetWindowLong(window,-20);
            int desired=(current|layered)&~transparent;
            if(through)desired|=transparent;
            if(current==desired)return;
            SetWindowLong(window,-20,desired);
            if((current&layered)==0 && !SetLayeredWindowAttributes(window,0,255,2))
                SetWindowLong(window,-20,current);
        }

        private static bool Send(IntPtr window,uint message,Point point)
        {
            if(!ScreenToClient(window,ref point))return false;
            int position=(point.X&0xffff)|(point.Y<<16);
            return PostMessage(window,message,new IntPtr(message==0x204?2:message==0x207?16:0),new IntPtr(position));
        }

        public void Dispose()
        {
            if(hook!=IntPtr.Zero){UnhookWindowsHookEx(hook);hook=IntPtr.Zero;}
        }
    }

    internal sealed class CompanionHost : IDisposable
    {
        internal static readonly string DirectoryPath=Environment.GetEnvironmentVariable("REFLEXCORE_COMPANION_DIRECTORY") ?? Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"ReflexCore","companion3d");
        private readonly string root, commandPath;
        private readonly ActivityHud hud;
        private readonly JavaScriptSerializer json=new JavaScriptSerializer{MaxJsonLength=16384,RecursionLimit=10};
        private Process child;
        private WindowSurfaces surfaces;
        private DateTime settingsTime;
        private long settingsLength=-1;
        private long nextUpdate,stopDeadline;
        private bool restart,started,classicPreferred=true,companionPreferred,appStart;
        private int watchedGesture;
        private long gestureCheck;
        internal bool ClassicPreferred {get{return classicPreferred;}}
        internal bool WindowsNotificationsEnabled {get;private set;}
        private string statusSnapshot;
        private string message="Stopped";
        private string mode="taskbar";
        private bool physics=true;
        private bool fullscreenOverlay;
        private bool leftClickThrough;
        private readonly RightClickRouter rightClickRouter=new RightClickRouter();
        private readonly RightClickRouter classicRightClickRouter=new RightClickRouter(true);
        internal bool CompanionRequested {get{return companionPreferred;}}
        internal bool Running {get{return child!=null && !child.HasExited;}}

        internal void Show3D()
        {
            try
            {
                RememberCompanion(true);
                Start();
            }
            catch(IOException){message="Could not start Godot.";}
            catch(UnauthorizedAccessException){message="Could not start Godot.";}
            catch(System.ComponentModel.Win32Exception){message="Could not start Godot.";}
        }

        internal void Hide3D()
        {
            try{RememberCompanion(false);restart=false;Stop();}
            catch(IOException){message="Could not control the 3D renderer.";}
            catch(UnauthorizedAccessException){message="Could not control the 3D renderer.";}
        }

        internal CompanionHost(string project,string bridge,ActivityHud widget)
        {
            root=project;hud=widget;commandPath=Path.Combine(bridge,"widget-command.txt");
            var settings=ReadSettings("settings.json");
            WindowsNotificationsEnabled=Boolean(settings,"windows_notifications",false);
            appStart=Boolean(settings,"app_start",false);
            var saved=ReadSettings("widget-visibility.json");
            var previous=ReadSettings("host-status.json");
            object messageValue;
            bool previousSession=previous.TryGetValue("message",out messageValue) && !Object.Equals(messageValue,"Tray stopped");
            classicPreferred=Boolean(saved,"classic",!previousSession||Boolean(previous,"classic_visible",true));
            companionPreferred=Boolean(saved,"companion",appStart || previousSession && Boolean(previous,"running",false));
            if(Boolean(saved,"app_start",appStart)!=appStart)companionPreferred=appStart;
        }

        private string InBridge(string name){return Path.Combine(DirectoryPath,name);}
        private static bool Boolean(Dictionary<string,object> settings,string key,bool fallback)
        {
            object value;
            return settings.TryGetValue(key,out value) && value is bool?(bool)value:fallback;
        }
        private Dictionary<string,object> ReadSettings(string name)
        {
            var file=new FileInfo(InBridge(name));
            try
            {
                if(file.Exists && file.Length<=16384)
                    return json.Deserialize<Dictionary<string,object>>(File.ReadAllText(file.FullName)) ?? new Dictionary<string,object>();
            }
            catch(IOException){} catch(UnauthorizedAccessException){} catch(ArgumentException){} catch(InvalidOperationException){}
            return new Dictionary<string,object>();
        }
        internal void RememberClassic(bool visible)
        {
            classicPreferred=visible;
            SaveVisibility();
        }
        private void RememberCompanion(bool visible)
        {
            companionPreferred=visible;
            SaveVisibility();
        }
        private void SaveVisibility()
        {
            try{WriteText("widget-visibility.json",json.Serialize(new{classic=classicPreferred,companion=companionPreferred,app_start=appStart}));}
            catch(IOException){} catch(UnauthorizedAccessException){}
        }
        private void RefreshSettings()
        {
            var file=new FileInfo(InBridge("settings.json"));
            if(!file.Exists || file.Length>16384)
            {
                WindowsNotificationsEnabled=false;
                leftClickThrough=false;
                settingsLength=-1;
                return;
            }
            if(file.LastWriteTimeUtc==settingsTime && file.Length==settingsLength)return;
            WindowsNotificationsEnabled=false;
            var settings=json.Deserialize<Dictionary<string,object>>(File.ReadAllText(file.FullName));
            if(settings==null)return;
            settingsTime=file.LastWriteTimeUtc;
            settingsLength=file.Length;
            WindowsNotificationsEnabled=Boolean(settings,"windows_notifications",false);
            object opacityValue, behavior;
            double opacity=.94;
            if(settings.TryGetValue("classic_opacity",out opacityValue) &&
                (opacityValue is double || opacityValue is decimal || opacityValue is int))
                opacity=Math.Max(.4,Math.Min(1,Convert.ToDouble(opacityValue)));
            if(settings.TryGetValue("mode",out behavior) && behavior is string)mode=(string)behavior;
            physics=Boolean(settings,"physics",true);
            fullscreenOverlay=Boolean(settings,"top",true) && Boolean(settings,"fullscreen_overlay",false);
            leftClickThrough=Boolean(settings,"clickthrough",false);
            hud.SetClassicClickThrough(Boolean(settings,"classic_clickthrough",hud.ClassicClickThrough));
            hud.ConfigureClassic(opacity,Boolean(settings,"classic_host",true),
                Boolean(settings,"classic_gpu",true),Boolean(settings,"classic_ollama",true),
                Boolean(settings,"classic_gpu_names",true));
            bool revised=Boolean(settings,"app_start",false);
            if(revised!=appStart){appStart=revised;RememberCompanion(appStart);}
        }

        internal void Update(int pending,string queueState,bool capture,Action<bool> classicVisibility)
        {
            try
            {
                RefreshSettings();
                if(!started)
                {
                    started=true;
                    SaveVisibility();
                    if(companionPreferred)Start();
                }
                if(child!=null && child.HasExited)
                {
                    if(stopDeadline==0)
                    {
                        if(child.ExitCode==0)RememberCompanion(false);
                        message=child.ExitCode==0?"Stopped":"3D renderer exited. See runtime status.";
                    }
                    else message="Stopped";
                    child.Dispose();child=null;stopDeadline=0;
                    if(surfaces!=null){surfaces.Dispose();surfaces=null;}
                    if(restart){restart=false;Start();}
                }
                ReadCommand(classicVisibility);
                ReadClassicRequest(classicVisibility);
                classicRightClickRouter.ClassicDrag=hud.RouteClassicDrag;
                rightClickRouter.RendererHit=RendererHit;
                classicRightClickRouter.Target=hud.Visible && hud.ClassicClickThrough?hud.Handle:IntPtr.Zero;
                if(classicRightClickRouter.Target!=IntPtr.Zero)classicRightClickRouter.Start();
                rightClickRouter.Target=IntPtr.Zero;
                if(Running)
                {
                    child.Refresh();
                    rendererWindow=child.MainWindowHandle;
                    if(leftClickThrough)
                    {
                        rightClickRouter.Target=rendererWindow;
                        rightClickRouter.Start();
                    }
                }
                long now=Stopwatch.GetTimestamp();
                if(Running && stopDeadline!=0 && now>=stopDeadline)
                {
                    // This is the exact renderer started by the tray. Its PNG/VRM assets stay intact.
                    child.Kill();
                    message="Stopping 3D renderer";
                }
                hud.feedWhenHidden=Running && !capture;
                if(now<nextUpdate)return;
                nextUpdate=now+Stopwatch.Frequency/2;
                var classic=hud.ClassicVisible;
                string status=json.Serialize(new {
                    schema="reflexcore.companion.host.v1",classic_visible=classic,running=Running,
                    message=message,right_click_ready=rightClickRouter.Ready
                });
                if(status!=statusSnapshot || !File.Exists(InBridge("host-status.json")))
                {
                    WriteText("host-status.json",status);
                    statusSnapshot=status;
                }
                if(!Running)return;
                bool pause=capture||(!fullscreenOverlay && WindowSurfaces.ForegroundFullscreen(child.Id));
                WriteText("live.json",json.Serialize(hud.CompanionSnapshot(pending,queueState,!classic,pause,
                    new int[0][],null)));
            }
            catch(IOException){} catch(UnauthorizedAccessException){}
            catch(ArgumentException){} catch(InvalidOperationException){}
            catch(System.ComponentModel.Win32Exception){message="Could not control the 3D renderer.";}
        }

        private void ReadCommand(Action<bool> classicVisibility)
        {
            if(!File.Exists(commandPath))return;
            string claimed=commandPath+".claimed-"+Guid.NewGuid().ToString("N");
            File.Move(commandPath,claimed);
            string action;
            try
            {
                using(var file=File.OpenRead(claimed))
                using(var reader=new StreamReader(file))
                    action=file.Length<=128?reader.ReadToEnd().Trim():"";
            }
            finally{File.Delete(claimed);}
            switch(action)
            {
                case "start-3d":
                    Show3D();break;
                case "restart-3d":
                    Restart3D();break;
                case "stop-3d":Hide3D();break;
                case "show-classic":classicVisibility(true);break;
                case "hide-classic":classicVisibility(false);break;
                case "reset-classic-position":hud.ResetWidgetPosition();break;
                case "reset-3d-position":
                    if(Running)WriteText("reset-position.flag","1");
                    else if(File.Exists(InBridge("position.json")))File.Delete(InBridge("position.json"));
                    break;
            }
        }

        internal void Restart3D()
        {
            RememberCompanion(true);
            if(Running){restart=true;Stop();}
            else Start();
        }

        private void ReadClassicRequest(Action<bool> classicVisibility)
        {
            const string name="classic-visibility-request.json";
            if(!Running || !File.Exists(InBridge(name)))return;
            var request=ReadSettings(name);
            if(request.Count==0)return;
            File.Delete(InBridge(name));
            object pid,visible;
            if(request.TryGetValue("pid",out pid) && pid is int && (int)pid==child.Id &&
                request.TryGetValue("visible",out visible) && visible is bool)
                classicVisibility((bool)visible);
        }

        internal bool MouseInteractionEnabled()
        {
            return !Boolean(ReadSettings("settings.json"),"clickthrough",false);
        }
        internal bool ToggleMouseInteraction()
        {
            return !SetWidgetSetting("clickthrough",null);
        }

        internal void SetClassicClickThrough(bool enabled)
        {
            try
            {
                SetWidgetSetting("classic_clickthrough",enabled);
                hud.SetClassicClickThrough(enabled);
            }
            catch(IOException){message="Could not save Classic widget settings.";}
            catch(UnauthorizedAccessException){message="Could not save Classic widget settings.";}
        }

        internal void SetClassicGpuNames(bool enabled)
        {
            try {SetWidgetSetting("classic_gpu_names",enabled);}
            catch(IOException){message="Could not save Classic widget settings.";}
            catch(UnauthorizedAccessException){message="Could not save Classic widget settings.";}
        }

        private bool SetWidgetSetting(string key,bool? enabled)
        {
            bool next=false;
            WidgetPreferences.Merge(InBridge("settings.json"),delegate(Dictionary<string,object> settings)
            {
                next=enabled ?? !Boolean(settings,key,false);
                settings[key]=next;
            });
            return next;
        }

        private static void PreferHighPerformanceGpu(string executable)
        {
            try
            {
                using (var preferences = Microsoft.Win32.Registry.CurrentUser.CreateSubKey(
                    @"Software\Microsoft\DirectX\UserGpuPreferences"))
                {
                    if (preferences != null && preferences.GetValue(executable) == null)
                        preferences.SetValue(executable, "GpuPreference=2;", Microsoft.Win32.RegistryValueKind.String);
                }
            }
            catch (UnauthorizedAccessException) {}
            catch (System.Security.SecurityException) {}
            catch (IOException) {}
        }

        private void Start()
        {
            if(child!=null)
            {
                // Studio can request a preview before the previous child has exited.
                if(stopDeadline!=0||child.HasExited)restart=true;
                return;
            }
            string project=Path.Combine(root,"companion3d");
            string configured=InBridge("runtime-exe.txt");
            string bundled=Path.Combine(root,"runtime","Godot.exe");
            string executable=File.Exists(bundled)?bundled:null;
            if(!File.Exists(Path.Combine(project,"project.godot")))
            {message="Godot runtime is not configured.";return;}
            if(executable==null)
            {
                if(!File.Exists(configured)||new FileInfo(configured).Length>2048)
                {message="Godot runtime is not configured.";return;}
                executable=File.ReadAllText(configured).Trim();
            }
            if(executable.IndexOf('"')>=0 || !Path.IsPathRooted(executable) ||
                !Path.GetFileName(executable).StartsWith("Godot",StringComparison.OrdinalIgnoreCase) ||
                !Path.GetExtension(executable).Equals(".exe",StringComparison.OrdinalIgnoreCase) ||
                !File.Exists(executable)){message="Godot executable is unavailable.";return;}
            foreach(string name in new[]{"stop.flag","status.json","mouse-menu.txt","mouse-hit.txt","drag-active.txt","drag-release.txt"})
                if(File.Exists(InBridge(name)))File.Delete(InBridge(name));
            if (!File.Exists(Path.Combine(root, "portable.flag")))
                PreferHighPerformanceGpu(executable);
            var start=new ProcessStartInfo {
                FileName=executable,Arguments="--quiet --resolution 1x1 --position -32000,-32000 --path \""+project+"\" -- \""+DirectoryPath+"\"",
                WorkingDirectory=project,UseShellExecute=false,CreateNoWindow=true
            };
            child=Process.Start(start);
            message=child==null?"Could not start Godot.":"3D renderer started.";
            if(child!=null)
            {
                WriteText("surfaces.json","{\"edges\":[]}");
                watchedGesture=0;
                surfaces=new WindowSurfaces(child.Id,snapshot=>WriteText("surfaces.json",json.Serialize(snapshot)),
                    ()=>physics||mode=="windows"||mode=="roam",CheckRendererInput);
            }
        }

        [DllImport("user32.dll")] private static extern short GetAsyncKeyState(int key);
        [DllImport("user32.dll")] private static extern int GetSystemMetrics(int index);
        private IntPtr rendererWindow;

        private bool PointerInMenu(int x,int y)
        {
            try{
                var file=new FileInfo(InBridge("mouse-menu.txt"));
                if(!file.Exists || file.Length>96)return false;
                var values=File.ReadAllText(file.FullName).Split(',');
                int pid,left,top,width,height;
                return values.Length==5 && Int32.TryParse(values[0],out pid) && Running && pid==child.Id &&
                    Int32.TryParse(values[1],out left) && Int32.TryParse(values[2],out top) &&
                    Int32.TryParse(values[3],out width) && Int32.TryParse(values[4],out height) &&
                    width>0 && width<=4096 && height>0 && height<=4096 &&
                    (long)x-left>=0 && (long)x-left<width && (long)y-top>=0 && (long)y-top<height;
            }catch(IOException){return false;}catch(UnauthorizedAccessException){return false;}
        }

        private void CheckRendererInput()
        {
            if(!Running)return;
            var point=Cursor.Position;
            bool through=!RightClickRouter.InWorkArea(point.X,point.Y) ||
                (!PointerInMenu(point.X,point.Y) && (leftClickThrough ||
                    (!File.Exists(InBridge("drag-active.txt")) && !RendererHit(point.X,point.Y))));
            RightClickRouter.ApplyPassthrough(rendererWindow,through);
            CheckGesture();
        }

        private bool RendererHit(int x,int y)
        {
            try {
                var file=new FileInfo(InBridge("mouse-hit.txt"));
                if(!file.Exists || file.Length>96 || (DateTime.UtcNow-file.LastWriteTimeUtc).TotalMilliseconds>250)return false;
                var values=File.ReadAllText(file.FullName).Split(',');
                int pid,px,py;
                return values.Length==3 && Int32.TryParse(values[0],out pid) && Running && pid==child.Id
                    && Int32.TryParse(values[1],out px) && Int32.TryParse(values[2],out py)
                    && Math.Abs((long)x-px)<=2 && Math.Abs((long)y-py)<=2;
            }catch(IOException){return false;}catch(UnauthorizedAccessException){return false;}
        }

        internal static bool ParseDragMarker(string marker,bool legacyMiddle,out int token,out bool middle)
        {
            middle=legacyMiddle;
            if(marker.EndsWith(":m",StringComparison.Ordinal) || marker.EndsWith(":p",StringComparison.Ordinal))
            {
                middle=marker[marker.Length-1]=='m';
                marker=marker.Substring(0,marker.Length-2);
            }
            return Int32.TryParse(marker,System.Globalization.NumberStyles.None,
                System.Globalization.CultureInfo.InvariantCulture,out token) && token>0;
        }

        private void CheckGesture()
        {
            long now=Stopwatch.GetTimestamp();
            if(now<gestureCheck)return;
            gestureCheck=now+Stopwatch.Frequency/12;
            try
            {
                string active=InBridge("drag-active.txt");
                if(!File.Exists(active)||new FileInfo(active).Length>24)return;
                int token;
                bool middle;
                if(!ParseDragMarker(File.ReadAllText(active),leftClickThrough,out token,out middle) || token==watchedGesture)return;
                // A swallowed hook down is not guaranteed to appear in GetAsyncKeyState.
                // The router owns the physical up for a routed middle press.
                if(middle && rightClickRouter.OwnsMiddle(rendererWindow))return;
                int primary=middle?4:GetSystemMetrics(23)!=0?2:1;
                if((GetAsyncKeyState(primary)&0x8000)!=0)return;
                WriteText("drag-release.txt",token.ToString(System.Globalization.CultureInfo.InvariantCulture));
                watchedGesture=token;
            }
            catch(IOException){} catch(UnauthorizedAccessException){}
        }
        private void Stop()
        {
            if(!Running)return;
            File.WriteAllText(InBridge("stop.flag"),"stop");
            stopDeadline=Stopwatch.GetTimestamp()+4*Stopwatch.Frequency;
            message="Stopping 3D renderer";
        }

        private void WriteText(string name,string contents)
        {
            Directory.CreateDirectory(DirectoryPath);
            string path=InBridge(name),temporary=path+".next";
            File.WriteAllText(temporary,contents);
            if(File.Exists(path))File.Replace(temporary,path,null);
            else File.Move(temporary,path);
        }

        public void Dispose()
        {
            rightClickRouter.Dispose();
            classicRightClickRouter.Dispose();
            if(surfaces!=null){surfaces.Dispose();surfaces=null;}
            try
            {
                if(child!=null){Stop();if(!child.WaitForExit(900))child.Kill();}
                WriteText("host-status.json",json.Serialize(new {
                    schema="reflexcore.companion.host.v1",classic_visible=false,running=false,message="Tray stopped"
                }));
            }
            catch(InvalidOperationException){} catch(IOException){} catch(UnauthorizedAccessException){}
            catch(System.ComponentModel.Win32Exception){}
            finally{if(child!=null)child.Dispose();child=null;}
        }
    }

    // Pure geometry: retain only the last successfully published values.
    // The renderer still gets the existing ordered array-of-eight-integers wire shape.
    internal static class CompanionGeometry
    {
        internal struct Edge
        {
            private readonly int x,y,width,height,id,left,top,focused;
            internal Edge(int x,int y,int width,int height,int id,int left,int top,int focused)
            {
                this.x=x;this.y=y;this.width=width;this.height=height;
                this.id=id;this.left=left;this.top=top;this.focused=focused;
            }
            internal bool Same(Edge other)
            {
                return x==other.x&&y==other.y&&width==other.width&&height==other.height&&
                    id==other.id&&left==other.left&&top==other.top&&focused==other.focused;
            }
            internal int[] Wire(){return new[]{x,y,width,height,id,left,top,focused};}
        }

        internal static bool PublishIfChanged(ref Edge[] previous,List<Edge> edges,Action<object> publish)
        {
            if(previous!=null && previous.Length==edges.Count)
            {
                int i=0;
                for(;i<previous.Length;i++)if(!previous[i].Same(edges[i]))break;
                if(i==previous.Length)return false;
            }
            // No alias to scan or wire arrays: update only after successful publication.
            var candidate=edges.ToArray();
            var wire=new List<int[]>(candidate.Length);
            foreach(var edge in candidate)wire.Add(edge.Wire());
            publish(new{edges=wire});
            previous=candidate;
            return true;
        }

        internal struct Segment
        {
            internal readonly int Left,Right;
            internal Segment(int left,int right){Left=left;Right=right;}
        }

        internal static List<Segment> Exposed(int left,int right,int y,List<System.Drawing.Rectangle> covers)
        {
            var segments=new List<Segment>{new Segment(left,right)};
            foreach(var other in covers)
            {
                // Keep the edge and a small title/seat clearance strip visible.
                if(other.Top>y+10||other.Bottom<=y-65)continue;
                for(int i=segments.Count-1;i>=0;i--)
                {
                    var range=segments[i];
                    if(other.Right<=range.Left||other.Left>=range.Right)continue;
                    segments.RemoveAt(i);
                    if(other.Left-range.Left>=94)segments.Add(new Segment(range.Left,other.Left));
                    if(range.Right-other.Right>=94)segments.Add(new Segment(other.Right,range.Right));
                }
            }
            return segments;
        }
    }

    // Same visible / non-cloaked filter as the existing Rust observer. This boundary returns
    // DWM geometry and transient support IDs. It does not read caption text or emit handles.
    internal sealed class WindowSurfaces : IDisposable
    {
        [StructLayout(LayoutKind.Sequential)] private struct Rect {public int Left,Top,Right,Bottom;}
        private delegate bool Visit(IntPtr hwnd,IntPtr ignored);
        [DllImport("user32.dll")] private static extern bool EnumWindows(Visit visit,IntPtr ignored);
        [DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr hwnd);
        [DllImport("user32.dll")] private static extern bool IsIconic(IntPtr hwnd);
        [DllImport("user32.dll")] private static extern IntPtr GetForegroundWindow();
        [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr hwnd,out uint pid);
        [DllImport("user32.dll",CharSet=CharSet.Unicode)] private static extern int GetWindowTextLength(IntPtr hwnd);
        [DllImport("dwmapi.dll",EntryPoint="DwmGetWindowAttribute")]
        private static extern int DwmInt(IntPtr hwnd,uint attribute,out uint value,uint length);
        [DllImport("dwmapi.dll",EntryPoint="DwmGetWindowAttribute")]
        private static extern int DwmRect(IntPtr hwnd,uint attribute,out Rect value,uint length);

        internal static bool ForegroundFullscreen(int excludedPid)
        {
            var active=GetForegroundWindow();
            uint pid;Rect frame;
            if(active==GetShellWindow() || (IsZoomed(active) && (GetWindowLong(active,-16)&0x00C00000)!=0) ||
                GetWindowThreadProcessId(active,out pid)==0 || pid==excludedPid ||
                GetWindowTextLength(active)==0 || DwmRect(active,9,out frame,16)!=0)return false;
            var bounds=System.Drawing.Rectangle.FromLTRB(frame.Left,frame.Top,frame.Right,frame.Bottom);
            var screen=Screen.FromRectangle(bounds).Bounds;
            return bounds.Left<=screen.Left+1 && bounds.Top<=screen.Top+1 &&
                bounds.Right>=screen.Right-1 && bounds.Bottom>=screen.Bottom-1;
        }

        private const uint LocationChange=0x800B, Show=0x8002, Reorder=0x8004;
        private const int ExStyle=-20, ToolWindow=0x80, AppWindow=0x40000, NoActivate=0x08000000;
        private delegate void WinEvent(IntPtr hook,uint kind,IntPtr hwnd,int objectId,int childId,uint thread,uint time);
        [DllImport("user32.dll")] private static extern IntPtr SetWinEventHook(uint first,uint last,IntPtr module,WinEvent callback,uint process,uint thread,uint flags);
        [DllImport("user32.dll")] private static extern bool UnhookWinEvent(IntPtr hook);
        [DllImport("user32.dll")] private static extern IntPtr GetShellWindow();
        [DllImport("user32.dll")] private static extern bool IsZoomed(IntPtr hwnd);
        [DllImport("user32.dll")] private static extern int GetWindowLong(IntPtr hwnd,int index);
        [DllImport("user32.dll")] private static extern int SetWindowLong(IntPtr hwnd,int index,int value);
        [DllImport("user32.dll")] private static extern bool SetWindowPos(IntPtr hwnd,IntPtr after,int x,int y,int width,int height,uint flags);

        private readonly int renderer;
        private readonly uint host;
        private readonly Action<object> publish;
        private readonly Func<bool> enabled;
        private readonly Timer timer=new Timer{Interval=40};
        private readonly WinEvent callback;
        private readonly List<IntPtr> hooks=new List<IntPtr>();
        private readonly Dictionary<IntPtr,int> ids=new Dictionary<IntPtr,int>();
        private int nextId;
        private bool dirty=true;
        private int ticks;
        private CompanionGeometry.Edge[] lastGeometry;
        private IntPtr styled;

        internal WindowSurfaces(int renderer,Action<object> publish,Func<bool> enabled,Action gesture=null)
        {
            this.renderer=renderer;this.publish=publish;this.enabled=enabled;
            using(var own=Process.GetCurrentProcess())host=(uint)own.Id;
            callback=OnEvent;
            hooks.Add(SetWinEventHook(3,3,IntPtr.Zero,callback,0,0,2)); // foreground
            hooks.Add(SetWinEventHook(Show,Reorder,IntPtr.Zero,callback,0,0,2));
            hooks.Add(SetWinEventHook(LocationChange,LocationChange,IntPtr.Zero,callback,0,0,2));
            timer.Tick+=(sender,args)=>{if(gesture!=null)gesture();Refresh();};
            timer.Start();
        }

        private void OnEvent(IntPtr hook,uint kind,IntPtr hwnd,int objectId,int childId,uint thread,uint time)
        {
            if(objectId!=0||childId!=0||hwnd==IntPtr.Zero)return;
            uint pid;
            GetWindowThreadProcessId(hwnd,out pid);
            if(pid!=renderer)dirty=true;
        }

        private void Refresh()
        {
            if(!dirty && ++ticks<16)return;
            dirty=false;ticks=0;
            try
            {
                var edges=Scan(enabled());
                CompanionGeometry.PublishIfChanged(ref lastGeometry,edges,publish);
            }
            catch(IOException){dirty=true;}
            catch(UnauthorizedAccessException){}
        }

        [ComImport,Guid("56FDF344-FD6D-11D0-958A-006097C9A090")]
        private class ShellTaskbar {}
        [ComImport,Guid("56FDF342-FD6D-11D0-958A-006097C9A090"),InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        private interface ITaskbarList
        {
            void HrInit();
            void AddTab(IntPtr hwnd);
            void DeleteTab(IntPtr hwnd);
        }

        private void StyleOverlay(IntPtr hwnd)
        {
            int current=GetWindowLong(hwnd,ExStyle);
            int desired=(current|ToolWindow|NoActivate)&~AppWindow;
            if(desired!=current)
            {
                SetWindowLong(hwnd,ExStyle,desired);
                SetWindowPos(hwnd,IntPtr.Zero,0,0,0,0,0x37); // frame changed without moving or activating the overlay
            }
            if(styled!=hwnd||desired!=current)
            {
                try
                {
                    var shell=(ITaskbarList)new ShellTaskbar();
                    try {shell.HrInit();shell.DeleteTab(hwnd);styled=hwnd;}
                    finally {Marshal.ReleaseComObject(shell);}
                }
                catch(COMException){}
            }
        }

        private List<CompanionGeometry.Edge> Scan(bool collect)
        {
            var edges=new List<CompanionGeometry.Edge>();
            var covers=new List<System.Drawing.Rectangle>(64);
            var present=new HashSet<IntPtr>();
            var active=GetForegroundWindow();
            var monitors=Screen.AllScreens;
            int visited=0;
            EnumWindows((hwnd,ignored)=>{
                uint pid,cloaked;Rect frame;
                if(++visited>160)return false;
                GetWindowThreadProcessId(hwnd,out pid);
                if(!IsWindowVisible(hwnd)||IsIconic(hwnd))return true;
                if(pid==renderer)
                {
                    if(GetWindowTextLength(hwnd)>0 && DwmRect(hwnd,9,out frame,16)==0 && frame.Bottom-frame.Top>=250)
                        StyleOverlay(hwnd);
                    return true;
                }
                if(!collect || pid==host || (GetWindowLong(hwnd,ExStyle)&0x20)!=0 ||
                    (DwmInt(hwnd,14,out cloaked,4)==0&&cloaked!=0) ||
                    DwmRect(hwnd,9,out frame,16)!=0)return true;

                var bounds=System.Drawing.Rectangle.FromLTRB(frame.Left,frame.Top,frame.Right,frame.Bottom);
                if(bounds.Width<1||bounds.Height<1)return true;
                if(bounds.Width>=140 && bounds.Height>=90 && GetWindowTextLength(hwnd)>0 && !IsZoomed(hwnd))
                {
                    int id;
                    if(!ids.TryGetValue(hwnd,out id)){id=++nextId;ids.Add(hwnd,id);}
                    present.Add(hwnd);
                    foreach(var monitor in monitors)
                    {
                        var area=monitor.WorkingArea;
                        if(bounds.Top<=area.Top+12||bounds.Top>=area.Bottom-25)continue;
                        int left=Math.Max(bounds.Left,area.Left),right=Math.Min(bounds.Right,area.Right);
                        if(right-left<94)continue;
                        foreach(var segment in CompanionGeometry.Exposed(left,right,bounds.Top,covers))
                        {
                            if(edges.Count==48)break;
                            edges.Add(new CompanionGeometry.Edge(segment.Left,bounds.Top,segment.Right-segment.Left,
                                Math.Min(bounds.Height,area.Bottom-bounds.Top),id,bounds.Left,bounds.Top,hwnd==active?1:0));
                        }
                    }
                }
                covers.Add(bounds);
                return true;
            },IntPtr.Zero);
            foreach(var hwnd in new List<IntPtr>(ids.Keys))
                if(!present.Contains(hwnd))ids.Remove(hwnd);
            return edges;
        }

        internal static void SelfTest()
        {
            var covers=new List<System.Drawing.Rectangle>{new System.Drawing.Rectangle(320,20,200,200)};
            var edges=CompanionGeometry.Exposed(100,900,150,covers);
            if(edges.Count!=2 || !edges.Exists(edge=>edge.Left==100&&edge.Right==320) ||
                !edges.Exists(edge=>edge.Left==520&&edge.Right==900))
                throw new InvalidOperationException("Companion partial occlusion failed.");
            covers.Add(new System.Drawing.Rectangle(90,140,840,180));
            if(CompanionGeometry.Exposed(100,900,150,covers).Count!=0)
                throw new InvalidOperationException("Companion complete occlusion failed.");
            CompanionGeometry.Edge[] previous=null;
            var empty=new List<CompanionGeometry.Edge>();
            int publications=0;
            Action<object> publish=value=>publications++;
            if(!CompanionGeometry.PublishIfChanged(ref previous,empty,publish) ||
                CompanionGeometry.PublishIfChanged(ref previous,empty,publish) || publications!=1)
                throw new InvalidOperationException("Companion geometry publication coalescing failed.");
        }

        public void Dispose()
        {
            timer.Dispose();
            foreach(var hook in hooks)if(hook!=IntPtr.Zero)UnhookWinEvent(hook);
        }
    }
}
