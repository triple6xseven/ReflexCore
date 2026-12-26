using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.Http;
using System.Net.Http.Headers;
using System.Runtime.Serialization.Json;
using System.Xml;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Web.Script.Serialization;

namespace ReflexCore.SharedControl
{
    // One transport for the Shared Control navigation and observation callers.
    public static class SharedProvider
    {
        const int RequestBytes = 3 * 1024 * 1024;
        static readonly Encoding Utf8 = new UTF8Encoding(false,true);
        const int ResponseBytes = 128 * 1024;
        static readonly HttpClient client=CreateClient();
        static HttpClient CreateClient()
        {
            var handler=new HttpClientHandler{UseProxy=false,AllowAutoRedirect=false};
            var http=new HttpClient(handler);
            http.Timeout=Timeout.InfiniteTimeSpan;
            return http;
        }

        static Process Reserve(string root,string model,string owner,CancellationToken stop)
        {
            if(!System.Text.RegularExpressions.Regex.IsMatch(model,@"\A[A-Za-z0-9][A-Za-z0-9_.:/-]{0,127}\z"))
                throw new InvalidOperationException("Invalid local model name");
            stop.ThrowIfCancellationRequested();
            var info=new ProcessStartInfo(Path.Combine(root,"target","release","reflexcore.exe"),
                "neural-campaign shared-pipe "+owner+" "+model) {
                WorkingDirectory=root,UseShellExecute=false,CreateNoWindow=true,
                RedirectStandardInput=true,RedirectStandardOutput=true
            };
            var worker=Process.Start(info);
            if(worker==null)throw new InvalidOperationException("Managed provider admission unavailable");
            try {
                var ready=worker.StandardOutput.ReadLineAsync();
                if(!ready.Wait(5000,stop) || ready.Result!="reserved")
                    throw new InvalidOperationException("Managed provider admission unavailable");
                return worker;
            } catch {
                // This caller never reached HTTP.
                try { CloseReservation(worker,true); }
                catch { }
                throw;
            }
        }

        static void CloseReservation(Process worker,bool ended)
        {
            using(worker) {
                try {
                    // Only '1' can release the reservation. Send an explicit negative
                    // receipt on interruption so a second open writer cannot delay it.
                    var pipe=worker.StandardInput.BaseStream;
                    pipe.WriteByte(ended ? (byte)'1' : (byte)'0');
                    pipe.Flush();
                } finally { worker.StandardInput.Close(); }
                if(!worker.WaitForExit(5000))
                    throw new TimeoutException("Managed provider finalization timed out");
                if(worker.ExitCode!=0)
                    throw new InvalidOperationException("Managed provider finalization failed");
            }
        }

        static ArraySegment<byte> ReadResponse(HttpResponseMessage response,int maxBytes,CancellationToken stop)
        {
            if(response.StatusCode!=HttpStatusCode.OK)
                throw new InvalidOperationException("Local Ollama returned HTTP "+(int)response.StatusCode);
            if(response.Content.Headers.ContentLength>maxBytes)
                throw new InvalidOperationException("Local Ollama response size rejected");
            using(var abort=stop.Register(response.Dispose))
            using(var body=response.Content.ReadAsStreamAsync().GetAwaiter().GetResult()) {
                var bytes=new byte[maxBytes+1];
                int count=0;
                while(count<bytes.Length) {
                    int read=body.ReadAsync(bytes,count,bytes.Length-count,stop).GetAwaiter().GetResult();
                    if(read==0)break;
                    count+=read;
                }
                stop.ThrowIfCancellationRequested();
                if(count>maxBytes)throw new InvalidOperationException("Local Ollama response size rejected");
                return new ArraySegment<byte>(bytes,0,count);
            }
        }

        static bool JsonSpace(byte b) { return b==' ' || b=='\t' || b=='\n' || b=='\r'; }

        // The framework's JSON reader can stop at the first closing root even
        // when there are more bytes. Check the whole frame without allocating
        // another copy of a multi-MiB image request. The reader checks members.
        static bool SingleRoot(ArraySegment<byte> json)
        {
            var bytes=json.Array;
            int pos=json.Offset,end=pos+json.Count,depth=0;
            while(pos<end && JsonSpace(bytes[pos]))pos++;
            if(pos==end || bytes[pos]!='{')return false;
            bool quoted=false;
            for(;pos<end;pos++) {
                byte c=bytes[pos];
                if(quoted) {
                    if(c=='\\')pos++;
                    else if(c=='"')quoted=false;
                } else if(c=='"')quoted=true;
                else if(c=='{' || c=='[')depth++;
                else if((c=='}' || c==']') && --depth==0) {
                    do {pos++;} while(pos<end && JsonSpace(bytes[pos]));
                    return pos==end;
                }
            }
            return false;
        }

        // A map would silently keep the last of two "model" or "done"
        // fields. Inspect the wire-level members before allowing either a POST
        // or a terminal acknowledgement. Nested objects and string contents
        // are not envelope members. Do not retain or deserialize image data.
        internal static bool MatchesEnvelope(ArraySegment<byte> json,string model,bool terminal)
        {
            if(!SingleRoot(json))return false;
            var quota=new XmlDictionaryReaderQuotas { MaxDepth=100, MaxStringContentLength=RequestBytes };
            using(var reader=JsonReaderWriterFactory.CreateJsonReader(json.Array,json.Offset,json.Count,Utf8,quota,null)) {
                if(reader.MoveToContent()!=XmlNodeType.Element || reader.GetAttribute("type")!="object" || reader.IsEmptyElement)
                    return false;
                string flag=terminal?"done":"stream";
                bool seenModel=false,seenFlag=false;
                reader.ReadStartElement();
                while(reader.MoveToContent()==XmlNodeType.Element) {
                    // Names not representable as XML names use an 'item' attribute.
                    var name=reader.GetAttribute("item") ?? reader.LocalName;
                    if(String.Equals(name,"model",StringComparison.OrdinalIgnoreCase)) {
                        if(seenModel || name!="model" || reader.GetAttribute("type")!="string" ||
                           reader.ReadElementContentAsString()!=model)return false;
                        seenModel=true;
                    } else if(String.Equals(name,flag,StringComparison.OrdinalIgnoreCase)) {
                        if(seenFlag || name!=flag || reader.GetAttribute("type")!="boolean" ||
                           reader.ReadElementContentAsString()!=(terminal?"true":"false"))return false;
                        seenFlag=true;
                    } else reader.Skip();
                }
                reader.ReadEndElement();
                return seenModel && seenFlag && reader.MoveToContent()==XmlNodeType.None;
            }
        }

        static string Decode(ArraySegment<byte> bytes)
        {
            return Utf8.GetString(bytes.Array,bytes.Offset,bytes.Count);
        }

        static void ValidateEndpoint(Uri endpoint)
        {
            if(!endpoint.IsAbsoluteUri || endpoint.Scheme!="http" || endpoint.Host!="127.0.0.1" ||
               endpoint.UserInfo!="" || endpoint.AbsolutePath!="/api/generate" || endpoint.Query!="" || endpoint.Fragment!="")
                throw new ArgumentException("Only a local Ollama endpoint is supported");
        }

        static Dictionary<string,object> ReadMetadata(Uri endpoint,string path,CancellationToken stop)
        {
            using(var request=new HttpRequestMessage(HttpMethod.Get,new Uri(endpoint,path)))
            using(var reply=client.SendAsync(request,HttpCompletionOption.ResponseHeadersRead,stop).GetAwaiter().GetResult()) {
                return new JavaScriptSerializer().DeserializeObject(Decode(ReadResponse(reply,32*1024,stop))) as Dictionary<string,object>;
            }
        }

        public static Dictionary<string,object> Inspect(Uri endpoint,bool resident)
        {
            ValidateEndpoint(endpoint);
            using(var deadline=new CancellationTokenSource(TimeSpan.FromSeconds(5)))
                return ReadMetadata(endpoint,resident?"/api/ps":"/api/tags",deadline.Token);
        }

        static void RequireLocalModel(Uri endpoint,string model,CancellationToken stop)
        {
            var metadata=ReadMetadata(endpoint,"/api/tags",stop);
            object raw;
            var models=metadata!=null && metadata.TryGetValue("models",out raw) ? raw as object[] : null;
            if(models!=null){
                var matches=models.OfType<Dictionary<string,object>>()
                    .Where(entry=>entry.ContainsKey("name") && Object.Equals(entry["name"],model)).ToArray();
                if(matches.Length==1) {
                    var entry=matches[0];
                    var details=entry.TryGetValue("details",out raw) ? raw as Dictionary<string,object> : null;
                    var digest=entry.TryGetValue("digest",out raw) ? raw as string : null;
                    if(digest!=null && Regex.IsMatch(digest,@"\A[a-f0-9]{64}\z") &&
                       details!=null && details.TryGetValue("format",out raw) && Object.Equals(raw,"gguf") &&
                       (!entry.TryGetValue("remote_host",out raw) || raw==null) &&
                       (!entry.TryGetValue("remote_model",out raw) || raw==null))return;
                }
            }
            throw new InvalidOperationException("The selected model was not identified as a local GGUF model");
        }

        public static Dictionary<string,object> Generate(
            string root,string model,string body,Uri endpoint,TimeSpan timeout,CancellationToken stop)
        {
            return GenerateLocal(root,model,body,endpoint,timeout,stop,"shared-control");
        }

        public static Dictionary<string,object> Benchmark(
            string root,string model,string body,Uri endpoint,TimeSpan timeout,DateTime stopBaseline)
        {
            var signal=Path.Combine(root,"data","bridge","global-stop.signal");
            using(var stop=new CancellationTokenSource()) {
                Action check=delegate {
                    try {
                        if(File.GetLastWriteTimeUtc(signal)<=stopBaseline)return;
                    } catch(IOException) { }
                    catch(UnauthorizedAccessException) { }
                    try { stop.Cancel(); } catch(ObjectDisposedException) { }
                };
                check();
                using(var poll=new Timer(_=>check(),null,100,100))
                    return GenerateLocal(root,model,body,endpoint,timeout,stop.Token,"benchmark");
            }
        }

        static Dictionary<string,object> GenerateLocal(
            string root,string model,string body,Uri endpoint,TimeSpan timeout,CancellationToken stop,string owner)
        {
            ValidateEndpoint(endpoint);
            using(var deadline=CancellationTokenSource.CreateLinkedTokenSource(stop)) {
                deadline.CancelAfter(timeout);
                var token=deadline.Token;
                token.ThrowIfCancellationRequested();
                if(String.IsNullOrEmpty(body) || body.Length>RequestBytes || Utf8.GetByteCount(body)>RequestBytes)
                    throw new ArgumentException("Local Ollama request size rejected");
                var payload=Utf8.GetBytes(body);
                if(!MatchesEnvelope(new ArraySegment<byte>(payload),model,false))
                    throw new ArgumentException("Local Ollama request does not match the admitted non-streaming model");
                var worker=Reserve(root,model,owner,token);
                bool ended=true;
                try {
                    var leases=Path.Combine(Environment.GetEnvironmentVariable("LOCALAPPDATA"),
                        "ReflexCore","provider-leases");
                    Directory.CreateDirectory(leases);
                    using(var lease=new FileStream(Path.Combine(leases,"ollama-"+endpoint.Port+".lock"),
                        FileMode.OpenOrCreate,FileAccess.Write,FileShare.None))
                    using(var request=new HttpRequestMessage(HttpMethod.Post,endpoint)) {
                        request.Content=new ByteArrayContent(payload);
                        request.Content.Headers.ContentType=new MediaTypeHeaderValue("application/json") {CharSet="utf-8"};
                        RequireLocalModel(endpoint,model,token);
                        token.ThrowIfCancellationRequested();
                        ended=false;
                        using(var reply=client.SendAsync(request,HttpCompletionOption.ResponseHeadersRead,token).GetAwaiter().GetResult()) {
                            var result=ReadResponse(reply,ResponseBytes,token);
                            // First require a complete, decodable semantic object, then
                            // check original member occurrences before settling.
                            var outer=new JavaScriptSerializer().DeserializeObject(Decode(result)) as Dictionary<string,object>;
                            ended=outer!=null && MatchesEnvelope(result,model,true);
                            token.ThrowIfCancellationRequested();
                            if(!ended)throw new InvalidOperationException("Local Ollama completion could not be verified");
                            return outer;
                        }
                    }
                } catch(Exception) {
                    if(token.IsCancellationRequested)throw new OperationCanceledException("Local Ollama request stopped",token);
                    throw;
                } finally { CloseReservation(worker,ended); }
            }
        }
    }
}
