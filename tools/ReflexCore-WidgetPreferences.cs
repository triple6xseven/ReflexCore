using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;

namespace ReflexCore.Bridge
{
    // Compiled into Studio and the tray; source-only Windows renderers use
    // this same code. No model, desktop UI, or long-running helper is needed.
    public static class WidgetPreferences
    {
        private const int MaxBytes = 16 * 1024;
        private static readonly UTF8Encoding Utf8 = new UTF8Encoding(false, true);

        internal static Dictionary<string, object> ReadStored(string path)
        {
            using(var stream=new FileStream(path,FileMode.Open,FileAccess.Read,FileShare.ReadWrite|FileShare.Delete))
            using(var reader=new StreamReader(stream,Utf8))
            {
                long length=stream.Length;
                if(length>MaxBytes) throw new IOException("Widget settings are too large.");
                var buffer=new char[length+1];
                try
                {
                    int count=reader.ReadBlock(buffer,0,buffer.Length);
                    if(count>length || reader.Peek()>=0) throw new IOException("Widget settings changed during the read.");
                    string raw=new string(buffer,0,count).Trim();
                    if(raw.Length<2 || raw[0]!='{' || raw[raw.Length-1]!='}') throw new IOException("Expected a complete settings object.");
                    var result=Serializer().DeserializeObject(raw) as Dictionary<string,object>;
                    if(result==null) throw new IOException("Expected a settings object.");
                    return result;
                }
                catch(ArgumentException error){throw new IOException("Could not read the existing widget settings.",error);}
                catch(InvalidOperationException error){throw new IOException("Could not read the existing widget settings.",error);}
            }
        }

        private static JavaScriptSerializer Serializer(){return new JavaScriptSerializer{MaxJsonLength=MaxBytes,RecursionLimit=12};}

        private static FileStream Acquire(string path)
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path));
            var watch=Stopwatch.StartNew();
            while(true)
            {
                try
                {
                    // Stable, zero-byte coordination file. Never unlink it: all writers
                    // must lock the same file even when processes start or exit together.
                    var f=new FileStream(path+".lock",FileMode.OpenOrCreate,FileAccess.ReadWrite,FileShare.None);
                    try {f.Lock(0,1); return f;} catch {f.Dispose(); throw;}
                }
                catch(IOException)
                {
                    if(watch.ElapsedMilliseconds>=180) throw;
                    Thread.Sleep(8);
                }
            }
        }

        internal static void Merge(string path,Action<Dictionary<string,object>> change)
        {
            bool widget=String.Equals(Path.GetFileName(path),"settings.json",StringComparison.OrdinalIgnoreCase);
            using(widget ? Acquire(path) : null)
            {
                bool replace=true;
                Dictionary<string,object> merged;
                try {merged=ReadStored(path);}
                catch(FileNotFoundException){merged=new Dictionary<string,object>();replace=false;}
                catch(DirectoryNotFoundException){merged=new Dictionary<string,object>();replace=false;}
                change(merged);
                string json;
                try {json=Serializer().Serialize(merged);}
                catch(ArgumentException e){throw new IOException("Could not serialize widget settings.",e);}
                catch(InvalidOperationException e){throw new IOException("Could not serialize widget settings.",e);}
                catch(System.Reflection.TargetInvocationException e)
                {
                    if(!(e.InnerException is InvalidOperationException)) throw;
                    throw new IOException("Could not serialize widget settings.",e);
                }
                Write(path,json,replace);
            }
        }

        internal static void Write(string path,string value,bool replace)
        {
            string folder=Path.GetDirectoryName(path);
            if(Utf8.GetByteCount(value)>MaxBytes) throw new IOException("Widget settings are too large.");
            Directory.CreateDirectory(folder);
            string pending=Path.Combine(folder,".widget-"+Guid.NewGuid().ToString("N")+".tmp");
            try
            {
                File.WriteAllText(pending,value,Utf8);
                if(replace && File.Exists(path))
                {
                    try {File.Replace(pending,path,null);}
                    catch(FileNotFoundException){File.Move(pending,path);}
                }
                else File.Move(pending,path); // Do not replace a document created after our read.
            }
            finally {if(File.Exists(pending))File.Delete(pending);}
        }

        // Narrow command for the Godot menu: fixed filename and keys, no
        // shell, no arbitrary path from argv, and no UI on error.
        public static int RendererChange(string key,string token)
        {
            object value;
            switch(key)
            {
                case "mode":
                    if(Array.IndexOf(new[]{"stationary","taskbar","windows","roam","follow","hover"},token)<0) return 2;
                    value=token;
                    break;
                case "bubble": case "magic": case "clickthrough":
                case "stockings": case "midnight_stockings": case "custom_stockings":
                    if(token!="true" && token!="false")return 2;
                    value=token=="true";
                    break;
                default: return 2;
            }
            string folder=Environment.GetEnvironmentVariable("REFLEXCORE_COMPANION_DIRECTORY");
            if(String.IsNullOrEmpty(folder) || !Path.IsPathRooted(folder) || !Directory.Exists(folder))return 2;
            try {Merge(Path.Combine(folder,"settings.json"),delegate(Dictionary<string,object> s){s[key]=value;}); return 0;}
            catch(IOException){return 1;}
            catch(UnauthorizedAccessException){return 1;}
        }
    }
}
