using System; using System.IO; using System.Text; using System.Diagnostics; using System.Threading.Tasks; using System.Collections.Generic;
public static class BoundedDescendantFixture {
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

  public static object Run(string child) {
    var result = new List<object>();
    foreach(var mode in new[]{"direct","descendant"}) foreach(bool after in new[]{false,true}) {
      var info = new ProcessStartInfo("/usr/bin/python3") {UseShellExecute=false,RedirectStandardOutput=true,RedirectStandardError=true};
      info.ArgumentList.Add(child); info.ArgumentList.Add(mode);
      var clock = Stopwatch.StartNew();
      using(var proc=Process.Start(info)) {
        Task<string> outTask=after?ReadToolOutputAsync(proc.StandardOutput):proc.StandardOutput.ReadToEndAsync();
        Task errTask=after?DrainToolErrorsAsync(proc.StandardError):proc.StandardError.ReadToEndAsync();
        if(!proc.WaitForExit(250)){proc.Kill(); throw new Exception("test parent missed 250ms budget");}
        var exitMs=clock.Elapsed.TotalMilliseconds;
        // Observe production's GetResult sequence, bounded by the outer fixture timeout.
        string response=outTask.GetAwaiter().GetResult(); errTask.GetAwaiter().GetResult();
        var completeMs=clock.Elapsed.TotalMilliseconds;
        if(response.Trim()!="ok" || proc.ExitCode!=0) throw new Exception("changed output");
        if((mode=="descendant" && completeMs<600) || (mode=="direct" && completeMs>250)) throw new Exception("counterexample not reproduced");
        result.Add(new {mode, after, wait_budget_ms=250, parent_exit_ms=exitMs, drained_ms=completeMs,response=response.Trim()});
      }
    }
    return result;
  }
}
