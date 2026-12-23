// Deliberately offline App Server fixture. It accepts a fixed protocol, records
// method names only, and runs on synthetic fixture messages only.
using System;
using System.IO;
using System.Threading;
using System.Web.Script.Serialization;
using System.Collections.Generic;

static class ManagedUsageFixture
{
    static readonly JavaScriptSerializer Wire = new JavaScriptSerializer();
    static void Send(object message) { Console.WriteLine(Wire.Serialize(message)); }
    static void Main()
    {
        if (!File.Exists("offline.fixture")) return;
        File.AppendAllText("events.txt", "start\n");
        var mode = File.ReadAllText("offline.fixture");
        // A redirected console can inherit an OEM code page even when
        // Windows PowerShell writes a UTF-8 preamble on the input pipe.
        using (var input = new StreamReader(Console.OpenStandardInput(), new System.Text.UTF8Encoding(false, true), true))
            Respond(input, mode);
    }

    static void Respond(TextReader input, string mode)
    {
        var thread = new { id="fixture-9", cwd=Environment.CurrentDirectory };
        string line;
        while ((line = input.ReadLine()) != null)
        {
            Dictionary<string, object> rpc;
            try { rpc = Wire.Deserialize<Dictionary<string,object>>(line); }
            catch (ArgumentException) { Environment.ExitCode = 2; return; }
            var method = (string)rpc["method"];
            File.AppendAllText("events.txt", method + "\n");
            if (method == "initialized") continue;
            var id = rpc["id"];
            switch (method)
            {
                case "initialize":
                    Send(new {id, result=new {ready=true}});
                    break;
                case "thread/start":
                case "thread/read":
                case "thread/resume":
                    if (method == "thread/start") Send(new {method="thread/started", @params=new {thread}});
                    Send(new {id, result=new {thread}});
                    break;
                case "turn/start":
                    var turn=new {id="owned",status="completed"};
                    if (mode.StartsWith("preack-", StringComparison.Ordinal))
                    {
                        // Same thread; the unrelated ID even differs only in case.
                        Send(new {method="turn/completed", @params=new {threadId=thread.id,
                            turn=new {id="OWNED", status="failed", error=new {codexErrorInfo="usageLimitExceeded"}}}});
                        Send(new {method="turn/plan/updated", @params=new {threadId=thread.id,turnId=turn.id,
                            plan=new[] {new {status="completed"},new {status="inProgress"}}}});
                        Send(new {method="thread/tokenUsage/updated", @params=new {threadId=thread.id,turnId=turn.id,
                            tokenUsage=new {total=new {totalTokens=17}}}});
                        if (mode == "preack-rejected") {Send(new {id,error=new {code=-1}});break;}
                        if (mode == "preack-terminal") Send(new {method="turn/completed", @params=new {threadId=thread.id,turn}});
                        Send(new {id, result=new {turn}});
                        if (mode != "preack-terminal") Send(new {method="turn/completed", @params=new {threadId=thread.id,turn}});
                        break;
                    }
                    Send(new {id, result=new {turn}});
                    Send(new {method="thread/tokenUsage/updated", @params=new {threadId=thread.id,turnId=turn.id,
                        tokenUsage=new {total=new {totalTokens=17}}}});
                    Send(new {method="turn/completed", @params=new {threadId=thread.id,turn}});
                    break;
                case "account/rateLimits/read":
                    if (mode == "error") { Send(new {id,error=new {code=-1}}); break; }
                    if (mode == "delay")
                    {
                        File.WriteAllText("awaiting","fixture");
                        for (var i=0; i<500 && !File.Exists("release"); i++) Thread.Sleep(20);
                    }
                    var window = new {usedPercent=30,windowDurationMins=300,resetsAt=1928374650};
                    if (mode == "slots")
                    {
                        // Deliberately identical windows; values, duration and array position cannot identify a slot.
                        var pair = new {limitId="pair", primary=window, secondary=window};
                        var solo = new {limitId="solo", primary=new {usedPercent=999}, secondary=window};
                        Send(new {id,result=new {rateLimitsByLimitId=new {pair,solo}}});
                        break;
                    }
                    var bucket = new {limitId="mock",primary=window,secondary=new {usedPercent=999},ignored="omit"};
                    Send(new {id,result=new {rateLimits=bucket}});
                    break;
                default: throw new InvalidOperationException();
            }
        }
    }
}
