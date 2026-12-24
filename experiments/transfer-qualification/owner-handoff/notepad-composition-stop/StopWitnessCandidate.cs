using System;
using System.IO;
using ReflexCore.Bridge;

sealed class Process {
    public static int Starts;
    public bool HasExited;
    public int Id=31415;
    public static Process Start(ProcessStartInfo fake) {
        Starts++;
        return new Process();
    }
}
enum ProcessWindowStyle {Hidden}
sealed class ProcessStartInfo {
    public string FileName, Arguments;
    public bool CreateNoWindow, UseShellExecute;
    public ProcessWindowStyle WindowStyle;
}
sealed class FakeQueue {
    public bool Record=true;
    public bool Request(string id,string action){return Record;}
}
static class QueueIdentity {
   public static string IdOf(string id){return id;}
}
sealed class StopWitness {
  Process active=new Process(), stopHelper;
  FakeQueue queue=new FakeQueue();
  EditorAttempt activeEditor;
  string activeJob="synthetic.job";
  bool cooperativeOnly, cancelled, forceStopStarted, stopTimedOut, exitAfterWorker=true;
  DateTime stopDeadline;
  string state="";
  void Notify(string msg){}
  void SetState(string name,int code,string msg){state=name;}
        internal static bool UsesNotepad(string script,EditorAttempt attempt)
        {
            return script=="notepad-save.ps1" || script=="notepad-visual.ps1" ||
                (script=="compose-text.ps1" && attempt!=null && attempt.Composition!=null &&
                attempt.Composition.editor=="notepad");
        }
  void Assign(string name,EditorAttempt attempt){
    activeEditor=attempt;
                    bool notepad=UsesNotepad(name,activeEditor);
                    cooperativeOnly=notepad || name=="rename-extensions.ps1";
  }
        private void StopJob()
        {
            if (active == null)
            {
                Notify("No supervised job running");
                return;
            }
            if(cancelled)return;
            if(!queue.Request(QueueIdentity.IdOf(activeJob),"cancel"))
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
  static int passed,failed;
  static void Require(bool ok,string reason){if(!ok)throw new Exception(reason);}
  static void Check(string label,string name,EditorAttempt attempt,bool expectCooperative,bool record=true){
    try{
       var w=new StopWitness();
       Process.Starts=0;
       w.Assign(name,attempt);
       w.queue.Record=record;
       w.StopJob();
       if(!record) {
         Require(!w.cancelled, "unrecorded Stop was accepted");
         w.stopDeadline=DateTime.UtcNow.AddSeconds(-1);
         w.PollStop();
         Require(Process.Starts==0 && !w.forceStopStarted,"unrecorded Stop launched escalation");
       } else {
         var wait=(w.stopDeadline-DateTime.UtcNow).TotalMilliseconds;
         // Expire the deadline in the mock: an unresponsive worker is still active.
         w.stopDeadline=DateTime.UtcNow.AddSeconds(-1);
         w.PollStop();
         Console.WriteLine("  cooperative="+w.cooperativeOnly+" initial_wait_ms="+Math.Round(wait)+
             " escalation_requests="+Process.Starts+" force_started="+w.forceStopStarted+
             " timed_out="+w.stopTimedOut+" state="+w.state);
         Require(w.cooperativeOnly==expectCooperative,"wrong cancellation policy for resolved workflow");
         Require(expectCooperative ? wait>29000 && wait<=30000 : wait>0 && wait<=900, "wrong stop budget");
         Require(expectCooperative ? Process.Starts==0 && !w.forceStopStarted && w.stopTimedOut && w.active!=null && !w.exitAfterWorker :
             Process.Starts==1 && w.forceStopStarted && !w.stopTimedOut,"unexpected escalation or execution lane released");
       }
       ++passed;
       Console.WriteLine("PASS "+label);
    } catch(Exception ex){++failed; Console.WriteLine("FAIL "+label+": "+ex.Message);}
  }
  static EditorAttempt Composition(string adapter,bool chain){
     // Represent the same post-approval typed object passed by QueueStore.ClaimComposition.
     // The real Windows path validator is not exercised on Mono/Linux.
     return EditorAttempt.ForComposition(new CompositionInput{
        version=1,goal=chain?"editor.derive_chain":"editor.derive_copy",editor=adapter,
        destination=@"C:\owned\a.txt",suffix="a",second_destination=chain?@"C:\owned\b.txt":null,
        second_suffix=chain?"b":null
     });
  }
  static int Main(){
    Check("direct Notepad", "notepad-save.ps1", EditorAttempt.ForScript("notepad-save.ps1"),true);
    Check("visual Notepad", "notepad-visual.ps1", EditorAttempt.ForScript("notepad-visual.ps1"),true);
    Check("approved Notepad copy","compose-text.ps1",Composition("notepad",false),true);
    Check("approved Notepad chain","compose-text.ps1",Composition("notepad",true),true);
    Check("approved owned foreground WinForms copy","compose-text.ps1",Composition("winforms",false),false);
    Check("approved owned background WinForms chain","compose-text.ps1",Composition("winforms-background",true),false);
    Check("existing background agent","agent-background.ps1",EditorAttempt.ForScript("agent-background.ps1"),false);
    Check("handoff folder verification","verify-handoff.ps1",null,false);
    Check("cooperative extension rename","rename-extensions.ps1",null,true);
    Check("unrecorded Stop cannot escalate","compose-text.ps1",Composition("notepad",true),true,false);
    Console.WriteLine("SUMMARY passed="+passed+" failed="+failed);
    return failed==0?0:1;
  }
}
