// Compiled only in a generated fixture directory with the actual tray sources.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Threading;
using ReflexCore.Bridge;

internal static class WidgetWriteWorker
{
    static int Main(string[] args)
    {
        string profile=Environment.GetEnvironmentVariable("REFLEXCORE_COMPANION_DIRECTORY");
        if(args.Length!=1 || !File.Exists(Path.Combine(profile,"fixture-owned")))return 3;
        try
        {
            if(args[0]=="hold")
            {
                WidgetPreferences.Merge(Path.Combine(profile,"settings.json"),delegate(Dictionary<string,object> settings){
                    File.WriteAllText(Path.Combine(profile,"ready"),"");
                    // Parent must kill this process while it holds the transaction.
                    Thread.Sleep(30000);
                    throw new TimeoutException("Holder was not stopped.");
                });
            }
            else if(args[0]=="studio")
            {
                var store=Assembly.LoadFrom(Environment.GetEnvironmentVariable("REFLEX_FIXTURE_STUDIO")).GetType("ReflexCore.Studio.WidgetSettings",true);
                store.GetMethod("Save",BindingFlags.Static|BindingFlags.NonPublic).Invoke(null,new object[]{
                    new Dictionary<string,object>{{"fps",42}}, new[]{"fps"}, "settings.json"});
            }
            else if(args[0]=="tray")
            {
                var tray=new CompanionHost(profile,profile,null);
                tray.SetClassicGpuNames(false);
                var field=typeof(CompanionHost).GetField("message",BindingFlags.Instance|BindingFlags.NonPublic);
                if((string)field.GetValue(tray)=="Could not save Classic widget settings.") return 4;
            }
            else return 3;
            return 0;
        }
        catch(TargetInvocationException ex){if(ex.InnerException is IOException)return 4;throw;}
        catch(IOException){return 4;}
    }
}
