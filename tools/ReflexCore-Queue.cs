using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Web.Script.Serialization;

namespace ReflexCore.Bridge
{
    // A manifest moves atomically between states. Its basename is also its command identity.
    public sealed class QueueEntry
    {
        public string Id { get; set; }
        public string Task { get; set; }
        public string State { get; set; }
        public string Progress {get;set;}
        public string SubmissionMode {get;set;}
        public bool ApprovalRecorded {get;set;}
        public string Verification { get; set; }
        public string Reason { get; set; }
        public TaskReceipt Receipt { get; set; }
    }
    public sealed class HandoffMetrics
    {
        internal HandoffMetrics Copy(){return (HandoffMetrics)MemberwiseClone();}
        public long? queue_wait_us {get; set;}
        public long? worker_startup_us {get; set;}
        public long check_us {get; set;}
        public long write_us {get; set;}
        public long readback_us {get; set;}
        public long worker_us {get; set;}
        public long bytes_hashed {get; set;}
        public long? peak_private_bytes {get; set;}
        public int model_calls {get; set;}
    }
    public sealed class HandoffSummary
    {
        internal HandoffSummary Copy(){return (HandoffSummary)MemberwiseClone();}
        public bool ready { get; set; }
        public int present { get; set; }
        public int missing { get; set; }
        public int mismatched { get; set; }
        public int unreadable { get; set; }
        public int changed { get; set; }
        // Optional for historical summaries. Only digest-bound files can be opened as current evidence.
        public string report_sha256 { get; set; }
        internal bool IsComplete()
        {
            var counts=new[]{present,missing,mismatched,unreadable,changed};
            if(counts.Any(value=>value<0 || value>1024))return false;
            int total=counts.Sum();
            return total>0 && total<=1024 && ready==(present==total);
        }
    }
    public sealed class HandoffReview
    {
        public readonly string Folder, Checklist, Report, ChecklistSha256;
        internal readonly string Digest;
        internal HandoffReview(FolderResultLink link,string digest)
        {
            Folder=link.folder;Checklist=link.checklist;Report=link.report;
            ChecklistSha256=link.checklist_sha256;Digest=digest;
        }
    }
    public sealed class FolderResultLink
    {
        public string folder { get; set; }
        public string checklist { get; set; }
        public string report { get; set; }
        public string checklist_sha256 { get; set; }
        public string old_extension { get; set; }
        public string new_extension { get; set; }
    }
    public sealed class SkillEvidence
    {
        public string schema {get;set;}
        public string run_id {get;set;}
        public string skill_id {get;set;}
        public int skill_version {get;set;}
        public string adapter {get;set;}
        public int adapter_version {get;set;}
        public int verifier_version {get;set;}
        public string outcome {get;set;}
        public long? readback_us {get;set;}
        internal SkillEvidence Copy(){return (SkillEvidence)MemberwiseClone();}
        internal static bool HasWireTypes(object raw)
        {
            var fields=raw as IDictionary<string,object>;
            object value;
            if(fields==null || !fields.TryGetValue("readback_us",out value) ||
                !(value is int || value is long))return false;
            foreach(string key in new[]{"skill_version","adapter_version","verifier_version"})
                if(!fields.TryGetValue(key,out value) || !(value is int))return false;
            return true;
        }
        internal bool Matches(TaskReceipt receipt)
        {
            return schema=="reflexcore.skill.evidence.v1" && run_id==receipt.run_id &&
                skill_id=="artifact.verify_saved_text" && skill_version==1 && verifier_version==1 &&
                adapter_version==1 && readback_us>=0 && outcome=="verified" &&
                receipt.outcome=="verified" && receipt.verification=="verified" &&
                ((adapter=="winforms" && receipt.stage=="goal" && receipt.reason=="verified_goal") ||
                 (adapter=="notepad" && receipt.stage=="notepad" && receipt.reason=="disk_readback"));
        }
    }
    public sealed class CompositionInput
    {
        public int version {get;set;}
        public string goal {get;set;}
        public string editor {get;set;}
        public string destination {get;set;}
        public string suffix {get;set;}
        public string second_destination {get;set;}
        public string second_suffix {get;set;}
        public bool Valid(){
            bool chain=goal=="editor.derive_chain";
            return version==1 && (chain || goal=="editor.derive_copy") &&
                new[]{"winforms","winforms-background","notepad"}.Contains(editor) &&
                SafeDestination(destination) && !String.IsNullOrEmpty(suffix) &&
                (chain ? SafeDestination(second_destination) && !String.IsNullOrEmpty(second_suffix) &&
                  String.Equals(Path.GetDirectoryName(destination),Path.GetDirectoryName(second_destination),StringComparison.OrdinalIgnoreCase) &&
                  !String.Equals(destination,second_destination,StringComparison.OrdinalIgnoreCase)
                 : second_destination==null && second_suffix==null) &&
                System.Text.Encoding.UTF8.GetByteCount(suffix+(second_suffix??""))<=4096;
        }
        static bool SafeDestination(string path){
            return !String.IsNullOrEmpty(path) && path.Length<1024 && Regex.IsMatch(path,@"\A[A-Za-z]:\\") &&
                path==Path.GetFullPath(path) && String.Equals(Path.GetExtension(path),".txt",StringComparison.OrdinalIgnoreCase);
        }
    }
    internal sealed class EditorAttempt
    {
        public readonly string RunId;
        internal CompositionInput Composition;
        readonly string adapter;
        EditorAttempt(string adapter,int bytes)
        {
            this.adapter=adapter;
            var nonce=new byte[bytes];
            using(var random=RandomNumberGenerator.Create())random.GetBytes(nonce);
            RunId=BitConverter.ToString(nonce).Replace("-","").ToLowerInvariant();
        }
        internal static EditorAttempt ForScript(string script)
        {
            // Preserve the existing run ID formats for UIA exchange and Notepad document tokens.
            if(script=="agent-background.ps1")return new EditorAttempt("winforms",28);
            if(script=="notepad-save.ps1" || script=="notepad-visual.ps1")return new EditorAttempt("notepad",16);
            return null;
        }
        internal static EditorAttempt ForComposition(CompositionInput input){
            return new EditorAttempt(input.editor,input.editor=="notepad"?16:28){Composition=input};
        }
        internal bool Accepts(TaskReceipt receipt)
        {
            if(receipt.run_id!=RunId)return false;
            if(Composition!=null)return MatchesComposition(Composition,receipt);
            if(receipt.outcome!="verified")return receipt.verification!="verified" && receipt.skill==null;
            return receipt.skill!=null && receipt.skill.adapter==adapter && receipt.skill.Matches(receipt);
        }
        internal static bool MatchesComposition(CompositionInput input,TaskReceipt receipt)
        {
            int count=input.goal=="editor.derive_chain"?2:1;
            return receipt.stage=="composition" && receipt.goal==input.goal && receipt.editor==input.editor &&
                receipt.version==1 && receipt.published_outputs>=0 && receipt.published_outputs<=count &&
                (receipt.outcome=="verified"?receipt.verification=="verified" && receipt.reason=="verified_goal" &&
                receipt.completed_steps==2+2*count && receipt.published_outputs==count :
                (receipt.outcome=="failed" || receipt.outcome=="cancelled") && receipt.verification=="unknown");
        }
    }
    public sealed class TaskReceipt
    {
        // QueueEntry is a public mutable view. Never lend its canonical receipt to a caller.
        internal TaskReceipt Copy(){
            var copy=(TaskReceipt)MemberwiseClone();
            if(handoff!=null)copy.handoff=handoff.Copy();
            if(metrics!=null)copy.metrics=metrics.Copy();
            if(skill!=null)copy.skill=skill.Copy();
            return copy;
        }
        public HandoffSummary handoff { get; set; }
        public string goal {get;set;}
        public string editor {get;set;}
        public int? version {get;set;}
        public int? completed_steps {get;set;}
        public int? published_outputs {get;set;}
        public SkillEvidence skill {get;set;}
        public int? renamed { get; set; }
        public HandoffMetrics metrics { get; set; }
        public string schema { get; set; }
        public string task_id { get; set; }
        public string run_id { get; set; }
        public string stage { get; set; }
        public string outcome { get; set; }
        public string verification { get; set; }
        public string reason { get; set; }
    }
    // A caller can retry the same exact-ID decision. Contention says nothing about
    // existence, eligibility or the result, and never authorizes a second submission.
    internal sealed class QueueDecisionBusyException : Exception { }
    internal enum QueueDecision { Ineligible, Applied, Busy }
    public sealed class McpSubmission
    {
        public string TaskId { get; private set; }
        public bool Replayed { get; private set; }
        internal McpSubmission(string taskId,bool replayed){TaskId=taskId;Replayed=replayed;}
    }
    internal sealed class McpSubmissionObservation
    {
        public string State { get; private set; }
        public string TaskId { get; private set; }
        internal McpSubmissionObservation(string state,string taskId){State=state;TaskId=taskId;}
    }
    public sealed class QueueStore
    {
        readonly string bridge, history, requests, tasks;
        // Only a winning, synchronous typed MCP callback may publish its
        // reserved task ID, once. Replay never receives an active reservation.
        readonly Dictionary<string,int> activeMcpSubmissions=new Dictionary<string,int>(StringComparer.Ordinal);
        sealed class RetainedRecord
        {
            internal string Path, Kind, Mode;
            internal long Length;
            internal DateTime Modified;
            internal TaskReceipt Receipt;
        }
        // Terminal manifests are normally immutable. Invalidate the UI cache
        // when their pathname or metadata changes, rather than pinning a result
        // to an ID forever. Exact lookup always reads the bounded manifest anew.
        readonly Dictionary<string,RetainedRecord> terminalRecords=new Dictionary<string,RetainedRecord>(StringComparer.Ordinal);
        readonly object projectionGate=new object();
        // The supervisor owns this set. Only orphaned claims collected during
        // recovery enter it; the current worker must never be recovered.
        readonly HashSet<string> deferredRecovery=new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        readonly HashSet<string> recoveryWarned=new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        internal bool HasDeferredRecovery {get{return deferredRecovery.Count!=0;}}

        static readonly Regex IdPattern=new Regex(@"\A[0-9]{17}-[0-9a-f]{32}\z");
        const int HistoryLimit=100;
        // Claims (including abandoned stages) are intentionally independent of
        // queue history: deleting a receipt must not make its key reusable.
        const int McpSubmissionLimit=4096;
        public QueueStore(string project)
        {
            bridge=Path.Combine(project,"data","bridge");
            tasks=Path.Combine(project,"tasks");
            history=Path.Combine(bridge,"queue-history");
            requests=Path.Combine(bridge,"queue-requests");
        }
        public static bool ValidId(string id){return id!=null && IdPattern.IsMatch(id);}
        string HandoffInput(string id) { return Path.Combine(Path.GetDirectoryName(bridge),"private","handoff",id+".json"); }
        public string SubmitComposition(CompositionInput input){return SubmitComposition(input,null);}
        internal string SubmitComposition(CompositionInput input,string reservedId){
            if(input==null || !input.Valid())throw new ArgumentException("Invalid composition request");
            return Submit("compose-text",false,new JavaScriptSerializer().Serialize(input),null,reservedId);
        }

        static bool CanonicalRequestId(string text)
        {
            Guid value;
            return Guid.TryParseExact(text,"N",out value) && value!=Guid.Empty && value.ToString("N")==text;
        }
        static bool RequestFingerprint(string text)
        {
            return text!=null && Regex.IsMatch(text,@"\A[0-9a-f]{64}\z");
        }
        static string NewTaskId()
        {
            return DateTime.UtcNow.ToString("yyyyMMddHHmmssfff",System.Globalization.CultureInfo.InvariantCulture)+"-"+Guid.NewGuid().ToString("N");
        }
        static bool AttributesIfPresent(string path,out FileAttributes attributes)
        {
            try{attributes=File.GetAttributes(path);return true;}
            catch(FileNotFoundException){attributes=0;return false;}
            catch(DirectoryNotFoundException){attributes=0;return false;}
        }
        // Check the whole directory chain, not just its leaf: a private
        // directory underneath an existing junction is not an owned ledger.
        static bool PlainDirectory(string directory,bool create)
        {
            string full=Path.GetFullPath(directory),current=Path.GetPathRoot(full);
            FileAttributes attributes;
            if(!AttributesIfPresent(current,out attributes) ||
                (attributes&(FileAttributes.Directory|FileAttributes.ReparsePoint))!=FileAttributes.Directory)
                throw new IOException("Invalid queue directory root.");
            foreach(string part in full.Substring(current.Length).Split(new[]{Path.DirectorySeparatorChar,Path.AltDirectorySeparatorChar},StringSplitOptions.RemoveEmptyEntries)){
                current=Path.Combine(current,part);
                if(!AttributesIfPresent(current,out attributes)){
                    if(!create)return false;
                    Directory.CreateDirectory(current);
                    attributes=File.GetAttributes(current);
                }
                if((attributes&(FileAttributes.Directory|FileAttributes.ReparsePoint))!=FileAttributes.Directory)
                    throw new IOException("Linked or invalid queue directory.");
            }
            return true;
        }
        static bool PlainFileIfPresent(string path)
        {
            FileAttributes attributes;
            if(!AttributesIfPresent(path,out attributes))return false;
            if((attributes&(FileAttributes.Directory|FileAttributes.ReparsePoint))!=0)
                throw new IOException("Linked or invalid MCP reservation.");
            return true;
        }
        static FileStream LockMcpSubmissions(string ledger)
        {
            string path=Path.Combine(ledger,"ledger.lock");
            // A stable file lock serializes even processes in different
            // desktop sessions. Release it before invoking the typed callback.
            var wait=System.Diagnostics.Stopwatch.StartNew();
            for(;;){
                if(!PlainDirectory(ledger,false))throw new IOException("MCP reservation ledger is missing.");
                PlainFileIfPresent(path);
                FileStream file;
                try{file=new FileStream(path,FileMode.OpenOrCreate,FileAccess.ReadWrite,FileShare.None);}
                catch(IOException){
                    if(wait.ElapsedMilliseconds>=1000)throw new IOException("MCP reservation ledger is busy.");
                    Thread.Sleep(20);continue;
                }
                try{
                    if(!PlainDirectory(ledger,false) || !PlainFileIfPresent(path) || file.Length!=0)
                        throw new IOException("Invalid MCP reservation lock.");
                    return file;
                }catch{file.Dispose();throw;}
            }
        }
        static McpSubmission ReadMcpSubmission(string path,string requestId,string fingerprint)
        {
            return ParseMcpSubmission(ReadUtf8(path,256),requestId,fingerprint);
        }
        static McpSubmission ParseMcpSubmission(string text,string requestId,string fingerprint)
        {
            string[] fields=text.Split(' ');
            if(fields.Length!=4 || fields[0]!="RCMCP1" || fields[1]!=requestId ||
                !RequestFingerprint(fields[2]) || !ValidId(fields[3]))
                throw new IOException("MCP reservation is incomplete or invalid; review the local queue.");
            if(fields[2]!=fingerprint)throw new ArgumentException("Request ID was already used for a different request.");
            return new McpSubmission(fields[3],true);
        }
        // Observe only the two names belonging to this canonical request. Do
        // not touch the writer lock or reserve a task on missing evidence.
        internal McpSubmissionObservation ObserveMcpSubmission(string requestId,string fingerprint)
        {
            if(!CanonicalRequestId(requestId) || !RequestFingerprint(fingerprint))
                throw new ArgumentException("Invalid MCP request reservation.");
            var unavailable=new McpSubmissionObservation("unavailable",null);
            var notObserved=new McpSubmissionObservation("not_observed",null);
            ArgumentException conflict=null;
            McpSubmission reservation=null;
            bool claimed=false;
            try{
                string data=Path.GetDirectoryName(bridge),installation=Path.GetDirectoryName(data);
                if(!PlainDirectory(installation,false))return unavailable;
                string ledger=Path.Combine(data,"private","mcp-submissions");
                if(!PlainDirectory(ledger,false)){
                    // A missing ledger is not evidence that resubmission is safe.
                    return PlainDirectory(installation,false) && !PlainDirectory(ledger,false)?notObserved:unavailable;
                }
                string claim=Path.Combine(ledger,requestId+".claim"),stage=Path.Combine(ledger,requestId+".stage");
                claimed=PlainFileIfPresent(claim);
                bool staged=PlainFileIfPresent(stage);
                if(claimed && staged)return unavailable;
                if(!claimed && !staged){
                    // A stage-to-claim move can cross the first pair of checks.
                    return PlainDirectory(ledger,false) && !PlainFileIfPresent(claim) &&
                        !PlainFileIfPresent(stage)?notObserved:unavailable;
                }
                string selected=claimed?claim:stage,opposite=claimed?stage:claim;
                var directory=new DirectoryInfo(ledger);
                var file=new FileInfo(selected);
                const FileAttributes unsupported=FileAttributes.Directory|FileAttributes.ReparsePoint|FileAttributes.Device|FileAttributes.Offline;
                if(!directory.Exists || !file.Exists || (file.Attributes&unsupported)!=0)return unavailable;
                long length=file.Length;
                if(length<1 || length>256)return unavailable;
                DateTime created=file.CreationTimeUtc,modified=file.LastWriteTimeUtc,
                    directoryCreated=directory.CreationTimeUtc;
                // Do not block the writer's stage-to-claim rename by denying
                // delete sharing. A still-open writer denies this read; fail
                // closed rather than waiting or interfering with publication.
                string text=ReadUtf8Shared(selected,256,FileShare.Read|FileShare.Delete,unsupported);
                try{reservation=ParseMcpSubmission(text,requestId,fingerprint);}
                catch(ArgumentException error){conflict=error;}
                // Recheck the selected name and its peer after the bounded
                // read. This is not a lock, publication proof or atomic absence.
                if(!PlainDirectory(ledger,false) || !PlainFileIfPresent(selected) || PlainFileIfPresent(opposite))
                    return unavailable;
                directory.Refresh();file.Refresh();
                if(!directory.Exists || directory.CreationTimeUtc!=directoryCreated || !file.Exists ||
                    file.Length!=length || file.CreationTimeUtc!=created || file.LastWriteTimeUtc!=modified ||
                    (file.Attributes&unsupported)!=0)
                    return unavailable;
            }catch(IOException){return unavailable;}
             catch(UnauthorizedAccessException){return unavailable;}
             catch(System.Security.SecurityException){return unavailable;}
             catch(NotSupportedException){return unavailable;}
             catch(ArgumentException){return unavailable;}
            // Preserve the existing generic conflict only for an observed
            // stable record. Never disclose its task ID on a conflict.
            if(conflict!=null)throw conflict;
            return reservation==null?unavailable:new McpSubmissionObservation(claimed?"claimed":"staged",reservation.TaskId);
        }
        void RequireUnusedMcpTaskId(string id)
        {
            foreach(string dir in new[]{Path.Combine(bridge,"pending"),Path.Combine(bridge,"running"),
                history,Path.Combine(history,"recovery"),requests,Path.GetDirectoryName(HandoffInput(id)),
                Path.GetDirectoryName(ResultLink(id))}){
                if(PlainDirectory(dir,false) && Directory.EnumerateFileSystemEntries(dir,id+".*").Any())
                    throw new IOException("Reserved MCP task ID conflicts with existing queue data.");
            }
        }
        public McpSubmission SubmitMcpOnce(string requestId,string requestFingerprint,Func<string,string> submit)
        {
            if(!CanonicalRequestId(requestId) || !RequestFingerprint(requestFingerprint) || submit==null)
                throw new ArgumentException("Invalid MCP request reservation.");
            string data=Path.GetDirectoryName(bridge);
            if(!PlainDirectory(Path.GetDirectoryName(data),false))
                throw new IOException("MCP queue installation is missing.");
            string ledger=Path.Combine(data,"private","mcp-submissions");
            PlainDirectory(ledger,true);
            string claim=Path.Combine(ledger,requestId+".claim"),stage=Path.Combine(ledger,requestId+".stage");
            string id;
            using(LockMcpSubmissions(ledger)){
                if(PlainFileIfPresent(claim))return ReadMcpSubmission(claim,requestId,requestFingerprint);
                // An interrupted publication is never reopened for writing.
                // Return its complete identity, or require local review if partial.
                if(PlainFileIfPresent(stage))return ReadMcpSubmission(stage,requestId,requestFingerprint);
                if(Directory.EnumerateFileSystemEntries(ledger).Where(path=>
                    !String.Equals(Path.GetFileName(path),"ledger.lock",StringComparison.OrdinalIgnoreCase))
                    .Take(McpSubmissionLimit).Count()==McpSubmissionLimit)
                    throw new IOException("MCP reservation ledger is full; existing requests remain recoverable.");
                id=NewTaskId();
                RequireUnusedMcpTaskId(id);
                using(var file=new FileStream(stage,FileMode.CreateNew,FileAccess.Write,FileShare.None)){
                    byte[] bytes=Encoding.ASCII.GetBytes("RCMCP1 "+requestId+" "+requestFingerprint+" "+id);
                    file.Write(bytes,0,bytes.Length);
                    file.Flush(true);
                }
                if(!PlainDirectory(ledger,false) || !PlainFileIfPresent(stage))
                    throw new IOException("MCP reservation location changed.");
                File.Move(stage,claim);
            }
            // The immutable claim is durable before dispatch. A crash or
            // exception after publication leaves an unknown/known task ID,
            // never an invitation to dispatch again.
            lock(activeMcpSubmissions)activeMcpSubmissions.Add(id,Thread.CurrentThread.ManagedThreadId);
            try{
                string published=submit(id);
                lock(activeMcpSubmissions){
                    if(published!=id || activeMcpSubmissions.ContainsKey(id))
                        throw new InvalidOperationException("MCP reservation was not published through its typed queue callback.");
                }
                return new McpSubmission(id,false);
            }finally{lock(activeMcpSubmissions)activeMcpSubmissions.Remove(id);}
        }
        void ConsumeMcpSubmission(string id,string task,bool run)
        {
            if(!ValidId(id) || run || (task!="verify-handoff" && task!="compose-text"))
                throw new ArgumentException("Invalid reserved MCP queue task.");
            lock(activeMcpSubmissions){
                int thread;
                if(!activeMcpSubmissions.TryGetValue(id,out thread) || thread!=Thread.CurrentThread.ManagedThreadId)
                    throw new InvalidOperationException("MCP task ID is not an active one-time reservation.");
                activeMcpSubmissions.Remove(id);
            }
            RequireUnusedMcpTaskId(id);
        }
        public string ReviewComposition(string id){
            string mode;
            if(!ValidId(id) || ReadKind(Path.Combine(bridge,"pending",id+".job"),out mode)!="composition" || mode!="REVIEW")return null;
            return ReadPrivateInput(id);
        }
        static string ReadUtf8(string path,int limit)
        {
            return ReadUtf8Shared(path,limit,FileShare.Read,FileAttributes.ReparsePoint);
        }
        static string ReadUtf8Shared(string path,int limit,FileShare share,FileAttributes unsupported)
        {
            if((File.GetAttributes(path)&unsupported)!=0)throw new IOException("Linked request");
            using(var file=new FileStream(path,FileMode.Open,FileAccess.Read,share))
            using(var reader=new BinaryReader(file)){
                var bytes=reader.ReadBytes(limit+1);
                if(bytes.Length>limit)throw new IOException("Oversized request");
                try{return new UTF8Encoding(false,true).GetString(bytes);}
                catch(DecoderFallbackException e){throw new IOException("Invalid request encoding",e);}
            }
        }
        string ReadPrivateInput(string id){return ReadUtf8(HandoffInput(id),24576);}
        static string Digest(string text){
            using(var sha=SHA256.Create())return BitConverter.ToString(sha.ComputeHash(System.Text.Encoding.UTF8.GetBytes(text))).Replace("-","").ToLowerInvariant();
        }
#if REFLEX_QUEUE_COMMIT_FIXTURE
        public static Action<string> BeforeApprovalPublication;
#endif
        bool PublishApproval(string id,string digest)
        {
            Directory.CreateDirectory(requests);
            var final=Marker(id,"approve");
            if(File.Exists(final))return false;
            string stage=final+"."+Guid.NewGuid().ToString("N")+".tmp";
            bool owned=false;
            try{
                using(var file=new FileStream(stage,FileMode.CreateNew,FileAccess.Write,FileShare.None)){
                    owned=true;
                    var bytes=Encoding.ASCII.GetBytes(digest);
                    file.Write(bytes,0,bytes.Length);
                    file.Flush(true);
#if REFLEX_QUEUE_COMMIT_FIXTURE
                    if(BeforeApprovalPublication!=null)BeforeApprovalPublication(id);
#endif
                }
                File.Move(stage,final);
                owned=false;
                return true;
            }finally{if(owned)DeleteMarker(stage);}
        }
        static string HandoffPayload(FolderResultLink link)
        {
            return new JavaScriptSerializer().Serialize(new {link.folder,link.checklist,link.report,link.checklist_sha256});
        }
        static string HandoffDigest(string id,string mode,string payload)
        {
            return Digest("reflexcore.handoff.approval.v1\n"+id+"\n"+mode+"\n"+payload);
        }
        public HandoffReview ReviewHandoff(string id)
        {
            if(!ValidId(id))return null;
            return InspectHandoff(Path.Combine(bridge,"pending",id+".job"));
        }
        HandoffReview InspectHandoff(string path)
        {
            string mode,id=IdOf(path);
            if(!ValidId(id) || ReadKind(path,out mode)!="handoff" || mode==null)return null;
            var link=ReadFolderResult(id);
            if(link==null || !Regex.IsMatch(link.checklist_sha256??"",@"\A[0-9a-fA-F]{64}\z") ||
               new[]{link.folder,link.checklist,link.report}.Any(x=>String.IsNullOrWhiteSpace(x) || x.Any(Char.IsControl)))return null;
            string payload=ReadUtf8(HandoffInput(id),16384);
            if(payload!=HandoffPayload(link))return null;
            return new HandoffReview(link,HandoffDigest(id,mode,payload));
        }
        public bool ApproveHandoff(string id,HandoffReview reviewed)
        {
            return DecideHandoff(id,reviewed)==QueueDecision.Applied;
        }
        internal QueueDecision DecideHandoff(string id,HandoffReview reviewed)
        {
            if(!ValidId(id) || reviewed==null)return QueueDecision.Ineligible;
            return Decide(id,()=>{
                var current=ReviewHandoff(id);
                return current!=null && current.Digest==reviewed.Digest &&
                    !File.Exists(Marker(id,"cancel")) && PublishApproval(id,current.Digest);
            });
        }
        internal string ClaimHandoff(string path)
        {
            var current=InspectHandoff(path);
            if(current==null || ReadUtf8(Marker(IdOf(path),"approve"),64)!=current.Digest)
                throw new IOException("Handoff does not match approval");
            return current.Digest;
        }
        bool ApprovalRecorded(string path,string kind)
        {
            if(!Requested(path,"approve"))return false;
            try{
                if(kind=="handoff"){ ClaimHandoff(path);return true; }
                if(kind!="composition")return true;
                string id=IdOf(path);
                string payload=ReviewComposition(id);
                return payload!=null && ReadUtf8(Marker(id,"approve"),64)==Digest(id+"\n"+payload);
            }catch(IOException){return false;}
             catch(UnauthorizedAccessException){return false;}
        }
        public bool ApproveComposition(string id,string reviewed){
            return DecideComposition(id,reviewed)==QueueDecision.Applied;
        }
        internal QueueDecision DecideComposition(string id,string reviewed){
            if(!ValidId(id) || reviewed==null)return QueueDecision.Ineligible;
            return Decide(id,()=>{
                if(ReviewComposition(id)!=reviewed)return false;
                var value=new JavaScriptSerializer().Deserialize<CompositionInput>(reviewed);
                if(!value.Valid())return false;
                return !File.Exists(Marker(id,"cancel")) && PublishApproval(id,Digest(id+"\n"+reviewed));
            });
        }
        internal EditorAttempt ClaimComposition(string path){
            string id=IdOf(path),text=ReadPrivateInput(id),digest=Digest(id+"\n"+text);
            if(ReadUtf8(Marker(id,"approve"),64)!=digest)throw new IOException("Approval changed");
            var input=new JavaScriptSerializer().Deserialize<CompositionInput>(text);
            if(!input.Valid())throw new IOException("Invalid approved request");
            var attempt=EditorAttempt.ForComposition(input);
            using(var writer=new StreamWriter(new FileStream(Path.ChangeExtension(path,"claim.json"),FileMode.CreateNew,FileAccess.Write,FileShare.None)))
                writer.Write(new JavaScriptSerializer().Serialize(new {task=id,attempt=attempt.RunId,digest=digest}));
            return attempt;
        }
        public string SubmitHandoff(string folder,string checklist,string report)
        {
            return SubmitFolderCheck(new FolderResultLink{folder=folder,checklist=checklist,report=report});
        }
        string ResultLink(string id) { return Path.Combine(Path.GetDirectoryName(bridge),"private","folder-results",id+".json"); }
        string InterruptionEvidence(string id) { return Path.Combine(history,"recovery",id+".json"); }
        void DeleteInterruptionEvidence(string id)
        {
            string path=InterruptionEvidence(id),dir=Path.GetDirectoryName(path);
            try {
                if(Directory.Exists(dir) && (File.GetAttributes(history)&FileAttributes.ReparsePoint)==0 &&
                    (File.GetAttributes(dir)&FileAttributes.ReparsePoint)==0)DeleteMarker(path);
            }catch(IOException){}
             catch(UnauthorizedAccessException){}
        }
        public string SubmitFolderCheck(FolderResultLink link,bool run=true){return SubmitFolderCheck(link,run,null);}
        internal string SubmitFolderCheck(FolderResultLink link,bool run,string reservedId)
        {
            if(link==null)throw new ArgumentNullException("link");
            // Freeze the caller's fields without mutating a reusable draft.
            link=new FolderResultLink{folder=link.folder,checklist=link.checklist,report=link.report,
                checklist_sha256=link.checklist_sha256,old_extension=link.old_extension,new_extension=link.new_extension};
            if(link.checklist_sha256==null){
                if((File.GetAttributes(link.checklist)&FileAttributes.ReparsePoint)!=0)
                    throw new IOException("Linked checklist");
                using(var file=File.OpenRead(link.checklist))
                using(var sha=SHA256.Create()){
                    if(file.Length>512*1024)throw new IOException("Checklist exceeds the supported size");
                    link.checklist_sha256=BitConverter.ToString(sha.ComputeHash(file)).Replace("-","");
                }
            }
            string input=HandoffPayload(link),resultLink=new JavaScriptSerializer().Serialize(link);
            if(!Regex.IsMatch(link.checklist_sha256??"",@"\A[0-9a-fA-F]{64}\z") ||
                new[]{link.folder,link.checklist,link.report}.Any(x=>String.IsNullOrWhiteSpace(x) || x.Any(Char.IsControl)) ||
                Encoding.UTF8.GetByteCount(input)>16384 || Encoding.UTF8.GetByteCount(resultLink)>16384)
                throw new ArgumentException("Cannot review this folder request");
            return Submit("verify-handoff",run,input,resultLink,reservedId);
        }
        public FolderResultLink ReadFolderResult(string id)
        {
            if(!ValidId(id))return null;
            try {
                var file=new FileInfo(ResultLink(id));
                if(!file.Exists || file.Length>16384 || (file.Attributes&FileAttributes.ReparsePoint)!=0)return null;
                return new JavaScriptSerializer{MaxJsonLength=16384}.Deserialize<FolderResultLink>(File.ReadAllText(file.FullName));
            } catch(IOException) { return null; }
              catch(UnauthorizedAccessException) { return null; }
              catch(ArgumentException) { return null; }
              catch(InvalidOperationException) { return null; }
        }
        public string SubmitRename(string folder,string source,string destination,string fingerprint,FolderResultLink guard)
        {
            return Submit("rename-extensions",true,new JavaScriptSerializer().Serialize(new {folder,source,destination,fingerprint,guard}));
        }
        public string Submit(string task,bool run) { return Submit(task,run,null); }
        string Submit(string task,bool run,string input,string resultLink=null,string reservedId=null)
        {
            if(task==null || !Regex.IsMatch(task,@"\A[a-zA-Z0-9_-]{1,70}\z"))throw new ArgumentException("Invalid local task name");
            bool reserved=reservedId!=null;
            if(reserved){
                ConsumeMcpSubmission(reservedId,task,run);
                if(!PlainDirectory(tasks,false))throw new IOException("Local task directory missing.");
            }
            string script=Path.Combine(tasks,task+".ps1");
            if(!File.Exists(script) || (File.GetAttributes(script)&FileAttributes.ReparsePoint)!=0)
                throw new IOException("Local task missing or linked");
            string pending=Path.Combine(bridge,"pending");
            if(reserved)PlainDirectory(pending,true);else Directory.CreateDirectory(pending);
            string id=reservedId??NewTaskId();
            string dest=Path.Combine(pending,id+".job");
            string staging=dest+".tmp";
            bool approved=false,inputOwned=false,linkOwned=false,stageOwned=false;
            try{
                if(input!=null){
                    var privatePath=HandoffInput(id);
                    if(reserved)PlainDirectory(Path.GetDirectoryName(privatePath),true);else Directory.CreateDirectory(Path.GetDirectoryName(privatePath));
                    using(var file=new FileStream(privatePath,FileMode.CreateNew,FileAccess.Write,FileShare.None)){
                        inputOwned=true;
                        using(var writer=new StreamWriter(file)){writer.Write(input);}
                    }
                }
                if(resultLink!=null){
                    var linkPath=ResultLink(id);
                    if(reserved)PlainDirectory(Path.GetDirectoryName(linkPath),true);else Directory.CreateDirectory(Path.GetDirectoryName(linkPath));
                    using(var file=new FileStream(linkPath,FileMode.CreateNew,FileAccess.Write,FileShare.None)){
                        linkOwned=true;
                        using(var writer=new StreamWriter(file)){writer.Write(resultLink);}
                    }
                }
                using(var file=new FileStream(staging,FileMode.CreateNew,FileAccess.Write,FileShare.None)){
                    stageOwned=true;
                    using(var writer=new StreamWriter(file)){writer.Write((run?"RUN":"REVIEW")+"\n"+task+".ps1");}
                }
                if(run && task=="verify-handoff" && input!=null){
                    approved=PublishApproval(id,HandoffDigest(id,"RUN",input));
                    if(!approved)throw new IOException("Conflicting handoff approval");
                }
                File.Move(staging,dest);
                stageOwned=false;
            }catch{if(approved)DeleteMarker(Marker(id,"approve"));if(inputOwned)DeleteMarker(HandoffInput(id));if(linkOwned)DeleteMarker(ResultLink(id));throw;}
            finally{if(stageOwned)DeleteMarker(staging);}
            return id;
        }
        static string ReadKind(string path)
        {
            string mode;
            return ReadKind(path,out mode);
        }
        static string ReadKind(string path,out string mode)
        {
            mode=null;
            try{
                var info=new FileInfo(path);
                if((info.Attributes&FileAttributes.ReparsePoint)!=0 || info.Length>2048)return "local";
                string[] lines=File.ReadAllLines(path);
                if(lines.Length==2 && (lines[0]=="RUN" || lines[0]=="REVIEW"))mode=lines[0];
                if(lines.Length==2 || lines.Length==3)return KindOfScript(lines[1]);
            }catch(IOException){}
            return "local";
        }
        static string KindOfScript(string script)
        {
            switch(script){
                case "compose-text.ps1":return "composition";
                case "verify-handoff.ps1":return "handoff";
                case "rename-extensions.ps1":return "rename";
                case "agent-demo.ps1":return "uia";
                case "agent-background.ps1":return "uia-background";
                case "notepad-save.ps1":return "notepad";
                case "notepad-visual.ps1":return "visual";
                default:return "local";
            }
        }
        public static string IdOf(string path){return Path.GetFileNameWithoutExtension(path);}
        public string Marker(string id,string command)
        {
            if(!ValidId(id) || (command!="cancel" && command!="approve"))throw new ArgumentException("Invalid queue command");
            return Path.Combine(requests,id+"."+command);
        }
        public bool Request(string id,string command)
        {
            return DecideRequest(id,command)==QueueDecision.Applied;
        }
        internal QueueDecision DecideRequest(string id,string command)
        {
            string marker=Marker(id,command);
            return Decide(id,()=>RequestLocked(id,command,marker));
        }
        static QueueDecision Decide(string id,Func<bool> operation)
        {
            bool accepted;
            if(!TryDecision(id,operation,out accepted))return QueueDecision.Busy;
            return accepted?QueueDecision.Applied:QueueDecision.Ineligible;
        }

        internal QueueEntry ExactTask(string id)
        {
            return ValidId(id)?ReadDecision(id,()=>ExactTaskLocked(id)):null;
        }

        // A reservation already identifies the job. A busy decision lock only
        // prevents reporting its current state, so keep the ID for recovery.
        internal QueueEntry ObserveReservedTask(string id)
        {
            return ValidId(id)?UnderDecisionLock(id,()=>ExactTaskLocked(id)):null;
        }

        internal bool? RequestMcpCancellation(string id)
        {
            if(!ValidId(id))return null;
            return ReadDecision<bool?>(id,()=>{
                var row=ExactTaskLocked(id);
                if(row==null || (row.Task!="handoff" && row.Task!="composition"))return null;
                if(Terminal(row.State))return false;
                return RequestLocked(id,"cancel",Marker(id,"cancel"));
            });
        }

        // Observe an accepted stop before the supervisor moves the job. A
        // pending REVIEW with a cancel marker is no longer awaiting approval.
        string ObservedState(string state,string path)
        {
            return (state=="pending" || state=="running") && Requested(path,"cancel")?"stopping":state;
        }

        QueueEntry ExactTaskLocked(string id)
        {
            QueueEntry found=null;
            try{
                // Follow the direction of a claim. A concurrent move may be
                // visible under both names; withhold a result until it settles.
                foreach(string state in new[]{"pending","running","completed","cancelled","failed","interrupted"}){
                    bool terminal=Terminal(state);
                    string dir=terminal?history:Path.Combine(bridge,state);
                    var path=Path.Combine(dir,id+(terminal?"."+state:".job"));
                    string[] lines=ReadExactManifest(path,dir);
                    if(lines==null)continue;
                    if(found!=null || (lines.Length!=2 && !(terminal && lines.Length==3)) ||
                        (lines[0]!="RUN" && lines[0]!="REVIEW"))return null;
                    string kind=KindOfScript(lines[1]);
                    var receipt=lines.Length==3?ParseRetainedReceipt(lines[2],id,kind,state):null;
                    if(lines.Length==3 && receipt==null)return null;
                    string label=ObservedState(state,path);
                    found=new QueueEntry{
                        Id=id,Task=kind,SubmissionMode=lines[0],
                        State=label,
                        ApprovalRecorded=label=="pending" && ApprovalRecorded(path,kind),Receipt=receipt,
                        Verification=receipt==null?"not_confirmed":receipt.verification,Reason=receipt==null?"":receipt.reason
                    };
                }
            }catch(IOException){return null;}
             catch(UnauthorizedAccessException){return null;}
             catch(DecoderFallbackException){return null;}
            return found;
        }

        string[] ReadExactManifest(string path,string dir)
        {
            try{
                foreach(var candidate in new[]{Path.GetDirectoryName(bridge),bridge,dir,path}){
                    if((File.GetAttributes(candidate)&FileAttributes.ReparsePoint)!=0)
                        throw new IOException("Linked queue manifest path.");
                }
                using(var file=new FileStream(path,FileMode.Open,FileAccess.Read,FileShare.Read|FileShare.Delete))
                using(var reader=new BinaryReader(file)){
                    var bytes=reader.ReadBytes(2049);
                    if(bytes.Length>2048)throw new IOException("Queue manifest exceeds the read limit.");
                    int offset=bytes.Length>=3 && bytes[0]==0xef && bytes[1]==0xbb && bytes[2]==0xbf?3:0;
                    string text;
                    try{text=new UTF8Encoding(false,true).GetString(bytes,offset,bytes.Length-offset);}
                    catch(DecoderFallbackException e){throw new IOException("Invalid queue manifest encoding.",e);}
                    var lines=new List<string>();
                    using(var input=new StringReader(text)){
                        string line;
                        while((line=input.ReadLine())!=null)lines.Add(line);
                    }
                    return lines.ToArray();
                }
            }catch(FileNotFoundException){return null;}
             catch(DirectoryNotFoundException){return null;}
        }
        // Studio and Tray can run in different processes. Order a stop acknowledgement
        // against publication of the terminal job, including when the worker just exited.
        static T UnderDecisionLock<T>(string id,Func<T> operation)
        {
            T value;
            return TryDecision(id,operation,out value)?value:default(T);
        }
        static T ReadDecision<T>(string id,Func<T> operation)
        {
            T value;
            if(!TryDecision(id,operation,out value))throw new QueueDecisionBusyException();
            return value;
        }
        static bool TryDecision<T>(string id,Func<T> operation,out T value)
        {
            using(var mutex=new Mutex(false,@"Local\ReflexCoreQueueDecision-"+id)){
                try { if(!mutex.WaitOne(50)){value=default(T);return false;} } catch(AbandonedMutexException) { }
                try { value=operation();return true; } finally { mutex.ReleaseMutex(); }
            }
        }
        bool RequestLocked(string id,string command,string marker)
        {
            string name=id+".job";
            if(command=="approve"){
                string mode;
                var kind=ReadKind(Path.Combine(bridge,"pending",name),out mode);
                if(mode==null || kind=="composition" || kind=="handoff")return false;
                if(File.Exists(Marker(id,"cancel")))return false;
            }
            if(!File.Exists(Path.Combine(bridge,"pending",name)) &&
                !(command=="cancel" && File.Exists(Path.Combine(bridge,"running",name))))return false;
            Directory.CreateDirectory(requests);
            using(File.Open(marker,FileMode.OpenOrCreate,FileAccess.Write,FileShare.ReadWrite|FileShare.Delete)){}
            if(!File.Exists(Path.Combine(bridge,"pending",name)) && !File.Exists(Path.Combine(bridge,"running",name))){
                DeleteMarker(marker);
                return false;
            }
            return true;
        }
        static void DeleteMarker(string path){
            try{File.Delete(path);}catch(IOException){} // A concurrent request or startup cleanup can finish it.
        }
        public bool Requested(string path,string command){
            string id=IdOf(path);return ValidId(id)&&File.Exists(Marker(id,command));
        }
        static TaskReceipt ParseReceipt(string json,string id)
        {
            try {
                var serializer=new JavaScriptSerializer { MaxJsonLength=1024,RecursionLimit=4 };
                var fields=serializer.DeserializeObject(json) as IDictionary<string,object>;
                object raw;
                if(fields==null || (fields.TryGetValue("skill",out raw) && raw!=null && !SkillEvidence.HasWireTypes(raw)))return null;
                if(fields.TryGetValue("stage",out raw) && Object.Equals(raw,"composition")){
                    foreach(string key in new[]{"version","published_outputs"})
                        if(!fields.TryGetValue(key,out raw) || !(raw is int))return null;
                    if(!fields.TryGetValue("completed_steps",out raw) || (raw!=null && !(raw is int)))return null;
                    if(fields.Keys.Any(k=>!new[]{"schema","task_id","run_id","stage","outcome","verification","reason","goal","version","editor","completed_steps","published_outputs","metrics","handoff","skill","renamed"}.Contains(k)))return null;
                    foreach(string k in new[]{"metrics","handoff","skill","renamed"})if(fields.TryGetValue(k,out raw) && raw!=null)return null;
                }
                var value=serializer.ConvertToType<TaskReceipt>(fields);
                if(value==null || value.schema!="reflexcore.task.receipt.v1" || value.task_id!=id ||
                    (value.run_id!=id && !Regex.IsMatch(value.run_id??"",@"\A(?:[a-f0-9]{32}|[a-f0-9]{56})\z")) ||
                    !new[]{"goal","notepad","queue","handoff","rename","composition"}.Contains(value.stage) ||
                    !new[]{"verified","unverified","failed","cancelled","interrupted","partial"}.Contains(value.outcome) ||
                    !new[]{"verified","failed","unknown","not_confirmed"}.Contains(value.verification) ||
                    !new[]{"verified_goal","disk_readback","rename_completed","rename_partial","verification_failed","precondition_failed","focus_lost","infrastructure_error","operator_cancelled",
                        "cancelled_effect_unknown","cancelled_effect_verified","effect_unknown","no_effect_evidence","process_exited","process_failed","cleanup_unconfirmed","interrupted"}.Contains(value.reason))return null;
                if(value.reason=="cancelled_effect_verified" &&
                    (value.outcome!="cancelled" || value.verification!="verified" ||
                     (value.stage!="handoff" && value.stage!="rename")))return null;
                return value.skill==null || value.skill.Matches(value)?value:null;
            } catch(ArgumentException) { return null; }
              catch(InvalidOperationException) { return null; }
              catch(Exception error) {
                // The .NET Framework converter can wrap scalar conversion failures in System.Exception.
                var cause=error.GetBaseException();
                if(cause is FormatException || cause is OverflowException || cause is InvalidCastException ||
                    cause is NullReferenceException || cause is NotSupportedException)return null;
                throw;
              }
        }
        // A retained receipt is not a new disk readback. The original private
        // request/claim may already have been deleted. Reapply the structural
        // workflow and terminal-state invariants that remain independently
        // checkable; neither history timestamps nor a successful exit can
        // supply missing evidence.
        static bool RetainedReceiptMatches(TaskReceipt receipt,string id,string kind,string state)
        {
            bool verified=receipt.outcome=="verified";
            bool cancelledVerified=receipt.outcome=="cancelled" && receipt.reason=="cancelled_effect_verified";
            bool effectVerified=verified || cancelledVerified;
            if(state=="completed"){
                if(!verified && receipt.outcome!="unverified" && receipt.outcome!="partial")return false;
            }else if(!Terminal(state) || receipt.outcome!=state)return false;
            if((receipt.verification=="verified")!=effectVerified ||
               (!effectVerified && receipt.outcome!="failed" && receipt.verification=="failed"))return false;
            if(receipt.reason=="rename_partial" && (receipt.stage!="rename" || receipt.outcome!="partial"))return false;
            if(!effectVerified && new[]{"verified_goal","disk_readback","rename_completed","cancelled_effect_verified"}.Contains(receipt.reason))
                return false;
            if(receipt.reason=="interrupted" && state!="interrupted")return false;
            if(new[]{"operator_cancelled","cancelled_effect_unknown","cleanup_unconfirmed"}.Contains(receipt.reason) && state!="cancelled")
                return false;
            bool plan=receipt.goal!=null || receipt.editor!=null || receipt.version.HasValue || receipt.completed_steps.HasValue;
            if(receipt.stage=="queue"){
                // Older and interrupted jobs use a queue-level fallback. A
                // cancelled composition or rename can retain a partial count,
                // but the fallback never verifies any effect.
                if(effectVerified || receipt.outcome=="partial" || receipt.skill!=null ||
                   receipt.handoff!=null || receipt.metrics!=null || plan ||
                   (receipt.verification!="unknown" && receipt.verification!="not_confirmed"))return false;
                if(receipt.published_outputs.HasValue &&
                    (kind!="composition" || state!="cancelled" || receipt.published_outputs<0 || receipt.published_outputs>2))return false;
                if(receipt.renamed.HasValue &&
                    (kind!="rename" || state!="cancelled" || receipt.renamed<0 || receipt.renamed>4096))return false;
                if(receipt.run_id==id)return true;
                return kind=="composition"?AttemptId(receipt.run_id,32) || AttemptId(receipt.run_id,56):
                    kind=="uia" || kind=="uia-background"?AttemptId(receipt.run_id,56):
                    (kind=="notepad" || kind=="visual") && AttemptId(receipt.run_id,32);
            }
            if(receipt.stage=="handoff"){
                if(kind!="handoff" || receipt.run_id!=id || !RetainedMetricsValid(receipt.metrics) ||
                   receipt.skill!=null || plan || receipt.published_outputs.HasValue || receipt.renamed.HasValue)return false;
                // A historical report digest is optional. When present, it
                // must be a hash; the report itself is checked separately.
                if(receipt.handoff!=null && (!receipt.handoff.IsComplete() ||
                    (receipt.handoff.report_sha256!=null && !Regex.IsMatch(receipt.handoff.report_sha256,@"\A[0-9a-f]{64}\z")) ||
                    (!effectVerified && receipt.handoff.ready) ||
                    (effectVerified && (receipt.handoff.changed!=0 || receipt.handoff.unreadable!=0))))return false;
                return effectVerified?receipt.handoff!=null && (cancelledVerified || receipt.reason=="disk_readback"):
                    receipt.outcome=="unverified" || receipt.outcome=="failed" || receipt.outcome=="cancelled";
            }
            if(receipt.stage=="rename"){
                if(kind!="rename" || receipt.run_id!=id || receipt.handoff!=null || receipt.metrics!=null || receipt.skill!=null ||
                   plan || receipt.published_outputs.HasValue || !receipt.renamed.HasValue || receipt.renamed<0 || receipt.renamed>4096)return false;
                return effectVerified?receipt.renamed>0 && (cancelledVerified || receipt.reason=="rename_completed"):
                    receipt.outcome=="partial" || receipt.outcome=="failed" || receipt.outcome=="cancelled";
            }
            if(receipt.stage=="composition"){
                if(kind!="composition" || receipt.handoff!=null || receipt.metrics!=null || receipt.skill!=null || receipt.renamed.HasValue ||
                   receipt.version!=1 || !new[]{"editor.derive_copy","editor.derive_chain"}.Contains(receipt.goal) ||
                   !new[]{"winforms","winforms-background","notepad"}.Contains(receipt.editor) ||
                   !AttemptId(receipt.run_id,receipt.editor=="notepad"?32:56))return false;
                int count=receipt.goal=="editor.derive_chain"?2:1, steps=2+2*count;
                if(!receipt.published_outputs.HasValue || receipt.published_outputs<0 || receipt.published_outputs>count)return false;
                if(effectVerified)return verified && receipt.reason=="verified_goal" &&
                    receipt.published_outputs==count && receipt.completed_steps==steps;
                return (receipt.outcome=="cancelled" || receipt.outcome=="failed") && receipt.verification=="unknown" &&
                    (!receipt.completed_steps.HasValue || receipt.completed_steps>=0 && receipt.completed_steps<=steps);
            }
            if(receipt.handoff!=null || receipt.metrics!=null || plan || receipt.published_outputs.HasValue || receipt.renamed.HasValue)
                return false;
            if(receipt.stage=="goal"){
                if((kind!="uia" && kind!="uia-background") || (receipt.run_id!=id && !AttemptId(receipt.run_id,56)))return false;
                if(!effectVerified)return receipt.skill==null && receipt.outcome!="partial";
                // The old direct Goal demo did not always supply versioned
                // skill evidence. Keep that Studio history readable; MCP
                // exposes editor evidence only when the typed skill matches.
                return verified && receipt.reason=="verified_goal" &&
                    ((kind=="uia" && receipt.skill==null) ||
                     (AttemptId(receipt.run_id,56) && receipt.skill!=null &&
                      receipt.skill.adapter=="winforms" && receipt.skill.Matches(receipt)));
            }
            if(receipt.stage=="notepad"){
                return (kind=="notepad" || kind=="visual") && AttemptId(receipt.run_id,32) &&
                    verified && receipt.reason=="disk_readback" && receipt.skill!=null &&
                    receipt.skill.adapter=="notepad" && receipt.skill.Matches(receipt);
            }
            return false;
        }
        static bool RetainedMetricsValid(HandoffMetrics metrics)
        {
            return metrics!=null && metrics.model_calls==0 &&
                !(metrics.queue_wait_us<0 || metrics.worker_startup_us<0 || metrics.peak_private_bytes<0) &&
                metrics.check_us>=0 && metrics.write_us>=0 && metrics.readback_us>=0 &&
                metrics.worker_us>=0 && metrics.bytes_hashed>=0;
        }
        static bool AttemptId(string value,int length){
            return value!=null && value.Length==length && Regex.IsMatch(value,@"\A[a-f0-9]+\z");
        }
        static bool IntWire(IDictionary<string,object> fields,string key,bool optional)
        {
            object value;
            return fields.TryGetValue(key,out value)?value is int || optional && value==null:optional;
        }
        static TaskReceipt ParseRetainedReceipt(string json,string id,string kind,string state)
        {
            var receipt=ParseReceipt(json,id);
            if(receipt==null || !RetainedReceiptMatches(receipt,id,kind,state))return null;
            // Do not let the .NET JSON converter turn strings or omitted
            // values into a proof count or boolean verdict.
            try{
                var fields=new JavaScriptSerializer {MaxJsonLength=1024,RecursionLimit=4}.DeserializeObject(json)
                    as IDictionary<string,object>;
                if(fields==null || !IntWire(fields,"published_outputs",true) || !IntWire(fields,"renamed",true))return null;
                if(receipt.handoff!=null){
                    object raw,ready,hash;
                    if(!fields.TryGetValue("handoff",out raw))return null;
                    var summary=raw as IDictionary<string,object>;
                    if(summary==null || !summary.TryGetValue("ready",out ready) || !(ready is bool) ||
                       (summary.TryGetValue("report_sha256",out hash) && hash!=null && !(hash is string)))return null;
                    foreach(string count in new[]{"present","missing","mismatched","unreadable","changed"})
                        if(!IntWire(summary,count,false))return null;
                }
                if(receipt.metrics!=null){
                    object raw;
                    if(!fields.TryGetValue("metrics",out raw))return null;
                    var metrics=raw as IDictionary<string,object>;
                    if(metrics==null || !IntWire(metrics,"model_calls",false))return null;
                }
                return receipt;
            }catch(ArgumentException){return null;}
             catch(InvalidOperationException){return null;}
        }
        TaskReceipt ReadWorkerReceipt(string claim,EditorAttempt attempt)
        {
            string kind=ReadKind(claim);
            if(kind=="local")return null;
            string path=Path.ChangeExtension(claim,"receipt.json");
            try {
                var file=new FileInfo(path);
                if(!file.Exists || file.Length>1024 || (file.Attributes&FileAttributes.ReparsePoint)!=0)return null;
                var value=ParseReceipt(File.ReadAllText(path),IdOf(claim));
                if(value==null || value.reason=="cancelled_effect_verified" ||
                    (value.verification=="verified" && value.outcome!="verified"))return null;
                if(attempt!=null && !attempt.Accepts(value))return null;
                if(kind=="composition")return attempt!=null && attempt.Composition!=null?value:null;
                if(kind=="handoff" && value.stage=="handoff" && value.run_id==IdOf(claim) &&
                   value.metrics!=null && value.metrics.model_calls==0 &&
                   (value.outcome!="verified" || (value.verification=="verified" && value.reason=="disk_readback" &&
                    value.handoff!=null && value.handoff.IsComplete())))return value;
                if(kind=="rename" && value.stage=="rename" && value.run_id==IdOf(claim) &&
                   value.renamed.HasValue && value.renamed.Value>=0 && value.renamed.Value<=4096 &&
                    (value.outcome!="verified" || (value.verification=="verified" && value.reason=="rename_completed" && value.renamed.Value>0)) &&
                   (value.outcome=="verified" || value.outcome=="partial" || value.outcome=="cancelled" || value.outcome=="failed"))return value;
                if((kind=="uia" || kind=="uia-background") && value.stage=="goal")return value;
                if((kind=="notepad" || kind=="visual") && value.stage=="notepad" && value.reason=="disk_readback")return value;
            } catch(IOException) { }
              catch(UnauthorizedAccessException) { }
            return null;
        }
        internal string FinishWorker(string path,EditorAttempt attempt,int code,bool stopping,bool forced,out bool verified)
        {
            string id=IdOf(path);
            bool confirmed=false;
            string state=UnderDecisionLock(id,()=>{
                TaskReceipt receipt=ReadWorkerReceipt(path,attempt);
                bool cancelled=stopping || Requested(path,"cancel");
                bool effectVerified=!forced && code==0 && receipt!=null &&
                    receipt.outcome=="verified" && receipt.verification=="verified";
                confirmed=effectVerified && !cancelled;
                string terminal=cancelled?"cancelled":code==0?"completed":"failed";
                if(cancelled){
                    // Retain independently checked folder effects without treating a cancelled task as successful.
                    if(effectVerified && (receipt.stage=="handoff" || receipt.stage=="rename")){
                        receipt.outcome="cancelled";
                        receipt.reason="cancelled_effect_verified";
                    } else if(forced || receipt==null || receipt.outcome!="cancelled"){
                        receipt=new TaskReceipt {
                            schema="reflexcore.task.receipt.v1",task_id=id,run_id=attempt==null?id:attempt.RunId,stage="queue",outcome="cancelled",
                            published_outputs=receipt==null?null:receipt.published_outputs,
                            renamed=receipt==null?null:receipt.renamed,
                            verification=code==2&&!forced?"not_confirmed":"unknown",
                            reason=forced?"cleanup_unconfirmed":code==2?"operator_cancelled":"cancelled_effect_unknown"
                        };
                    }
                } else if(!confirmed && receipt!=null){
                    if(receipt.outcome=="unverified" || receipt.outcome=="partial")terminal="completed";
                    else if(receipt.outcome=="verified" || receipt.outcome=="cancelled")receipt=null;
                }
                if(attempt!=null && !cancelled && receipt==null){
                    receipt=new TaskReceipt {schema="reflexcore.task.receipt.v1",task_id=id,run_id=attempt.RunId,
                        stage="queue",outcome=code==0?"unverified":"failed",verification="unknown",
                        reason=code==0?"no_effect_evidence":"process_failed"};
                }
                if(!cancelled && receipt!=null && receipt.outcome=="failed")terminal="failed";
                Finish(path,terminal,receipt);
                return terminal;
            });
            verified=confirmed;
            return state;
        }
        // A launch which never obtained a Process has no worker receipt. Keep
        // the failed claim until terminal publication succeeds. Order this
        // against a scoped Stop just as we do for an exited worker.
        internal string FinishUnstarted(string path)
        {
            string id=IdOf(path);
            Func<string> publish=()=>{
                if(ClaimAbsent(path)){
                    // A previous move may have succeeded before cleanup threw.
                    if(File.Exists(Path.Combine(history,id+".cancelled")))return "cancelled";
                    if(File.Exists(Path.Combine(history,id+".failed")))return "failed";
                    return "unavailable";
                }
                string state=Requested(path,"cancel")?"cancelled":"failed";
                Finish(path,state);
                return ClaimAbsent(path)?state:null;
            };
            try{return ValidId(id)?UnderDecisionLock(id,publish):publish();}
            catch(IOException){return null;}
            catch(UnauthorizedAccessException){return null;}
        }

        public void Finish(string path,string state) { Finish(path,state,null); }
#if REFLEX_QUEUE_COMMIT_FIXTURE
        public static Action<string> BeforeFixtureTerminalMove;
#endif
        internal void Finish(string path,string state,TaskReceipt receipt)
        {
            if(!File.Exists(path))return;
            if(state!="completed" && state!="failed" && state!="cancelled" && state!="interrupted")
                throw new ArgumentException("Invalid terminal state");
            Directory.CreateDirectory(history);
            string id=IdOf(path);
            // Render only known valid IDs in Studio. Preserve older manifests in the local history.
            string dest=Path.Combine(history,Path.GetFileNameWithoutExtension(path)+"."+state);
            if(ValidId(id)){
                if(receipt==null)receipt=new TaskReceipt {
                    schema="reflexcore.task.receipt.v1",task_id=id,run_id=id,stage="queue",
                    outcome=state=="completed"?"unverified":state,verification=state=="interrupted"?"unknown":"not_confirmed",
                    reason=state=="completed"?"process_exited":state=="cancelled"?"operator_cancelled":state=="interrupted"?"interrupted":"process_failed"
                };
                string[] manifest=File.ReadAllLines(path);
                if(manifest.Length>=2){
                    string staging=path+"."+Guid.NewGuid().ToString("N")+".tmp";
                    try {
                        File.WriteAllLines(staging,new[]{manifest[0],manifest[1],new JavaScriptSerializer().Serialize(receipt)});
                        File.Replace(staging,path,null);
                    } finally { File.Delete(staging); }
                }
            }
#if REFLEX_QUEUE_COMMIT_FIXTURE
            if(BeforeFixtureTerminalMove!=null)BeforeFixtureTerminalMove(id);
#endif
            File.Move(path,dest);
            if(ValidId(id))DeleteMarker(HandoffInput(id));
            DeleteMarker(Path.ChangeExtension(path,"receipt.json"));
            DeleteMarker(Path.ChangeExtension(path,"claim.json"));
            DeleteMarker(Path.ChangeExtension(path,"spent"));
            DeleteMarker(Path.ChangeExtension(path,"progress"));
            DeleteMarker(Path.ChangeExtension(path,"progress.tmp"));
            if(ValidId(id) && Directory.Exists(requests)){
                DeleteMarker(Marker(id,"cancel")); DeleteMarker(Marker(id,"approve"));
            }
            foreach(var file in RecentTerminals(dest).Skip(HistoryLimit)){
                file.Delete();
                string retired=IdOf(file.Name);
                lock(projectionGate)terminalRecords.Remove(retired);
                DeleteMarker(ResultLink(retired));
                DeleteInterruptionEvidence(retired);
            }
        }

        // Private recovery evidence. These fields are never part of a task
        // result, MCP response, model prompt or approval for another run.
        sealed class OutputCheck
        {
            public string proofs, observed_utc;
            public string[] states;
            public bool Valid(){
                DateTime stamp;
                if(states==null || states.Length<1 || states.Length>2 ||
                    !ProofsValid(proofs,states.Length))return false;
                string[] parts=proofs.Split('.');
                for(int i=0;i<states.Length;i++)
                    if(parts[i]=="-" && states[i]!="unknown")return false;
                return
                    DateTime.TryParseExact(observed_utc,"o",System.Globalization.CultureInfo.InvariantCulture,
                        System.Globalization.DateTimeStyles.RoundtripKind,out stamp) && stamp.Kind==DateTimeKind.Utc &&
                    states.All(state=>new[]{"matched","missing","replaced","changed","unknown"}.Contains(state));
            }
        }
        sealed class Interruption
        {
            public string phase,task_id,run_id;
            public TaskReceipt receipt;
            public OutputCheck readback;
            internal CompositionInput input;
            internal string digest,proofs;
            public string Encode(){
                var serializer=new JavaScriptSerializer();
                if(readback==null)return serializer.Serialize(new{schema="reflexcore.queue.interruption.v1",phase,receipt});
                return serializer.Serialize(new{schema="reflexcore.queue.interruption.v2",phase,task_id,run_id,receipt,readback});
            }
            public void Inspect(Func<string,string,string,string> inspect){
                if(proofs==null)return;
                if(inspect==null)throw new IOException("An output verifier is required.");
                string[] paths={input.destination,input.second_destination};
                var states=proofs.Split('.');
                for(int i=0;i<states.Length;i++){
                    string binding="reflexcore.output.v1\n"+digest+"\n"+run_id+"\n"+(i==0?"1":"2")+"\n";
                    states[i]=inspect(paths[i],binding,states[i]);
                }
                readback=new OutputCheck {proofs=proofs,states=states,observed_utc=DateTime.UtcNow.ToString("o")};
            }
        }
        static bool ProofsValid(string seals,int count){
            return seals!=null && seals.Length<=257 && seals.Split('.').Length==count &&
                Regex.IsMatch(seals,@"\A(?:[a-f0-9]{128}|-)(?:\.(?:[a-f0-9]{128}|-))?\z");
        }
        // JavaScriptSerializer can change property order after reflecting on
        // a receipt. Compare the typed values, including all keys and types,
        // without assigning meaning to JSON object order. Arrays stay ordered.
        static bool SameWire(object left,object right){
            var fields=left as IDictionary<string,object>;
            if(fields!=null){
                var other=right as IDictionary<string,object>;
                if(other==null || other.Count!=fields.Count)return false;
                foreach(var field in fields){
                    object value;
                    if(!other.TryGetValue(field.Key,out value) || !SameWire(field.Value,value))return false;
                }
                return true;
            }
            var ordered=left as object[];
            if(ordered!=null){
                var other=right as object[];
                if(other==null || ordered.Length!=other.Length)return false;
                for(int i=0;i<ordered.Length;i++)if(!SameWire(ordered[i],other[i]))return false;
                return true;
            }
            return Object.Equals(left,right);
        }
        static Interruption DecodeInterruption(string json,string id){
            try{
                var parser=new JavaScriptSerializer{MaxJsonLength=2048,RecursionLimit=6};
                var fields=parser.DeserializeObject(json) as IDictionary<string,object>;
                // Only accept the compact writer format. In particular a
                // duplicate property must not disappear during conversion.
                if(fields==null || parser.Serialize(fields)!=json)return null;
                var value=parser.ConvertToType<Interruption>(fields);
                if(value==null || !SameWire(fields,parser.DeserializeObject(value.Encode())))return null;
                if(value.readback!=null && (value.task_id!=id ||
                    !Regex.IsMatch(value.run_id??"",@"\A(?:[a-f0-9]{32}|[a-f0-9]{56})\z") ||
                    !value.readback.Valid()))return null;
                if(value.phase=="prepared")
                    return value.readback!=null && value.receipt==null?value:null;
                if((value.phase!="staged" && value.phase!="worker") || value.receipt==null ||
                    value.receipt.task_id!=id || value.receipt.stage!="composition" ||
                    (value.readback!=null && value.receipt.run_id!=value.run_id))return null;
                return value;
            }catch(ArgumentException){return null;}
            catch(InvalidOperationException){return null;}
            catch(Exception e){
                var cause=e.GetBaseException();
                if(cause is FormatException || cause is OverflowException || cause is InvalidCastException ||
                   cause is NullReferenceException || cause is NotSupportedException)return null;
                throw;
            }
        }
        // Studio requests a summary for the selected interrupted row only.
        // Never reopen the output files while rendering queue history.
        public string InterruptedOutputSummary(string id)
        {
            if(!ValidId(id))return null;
            string dest=InterruptionEvidence(id);
            if((File.GetAttributes(history)&FileAttributes.ReparsePoint)!=0)return null;
            string[] lines=ReadExactManifest(dest,Path.GetDirectoryName(dest));
            var evidence=lines!=null && lines.Length==1?DecodeInterruption(lines[0],id):null;
            if(evidence==null || evidence.readback==null)return null;
            var check=evidence.readback;
            var stamp=DateTime.ParseExact(check.observed_utc,"o",System.Globalization.CultureInfo.InvariantCulture,
                System.Globalization.DateTimeStyles.RoundtripKind);
            var linesOut=new List<string>{"Checked at restart · "+stamp.ToLocalTime().ToString("dd MMM HH:mm")};
            for(int i=0;i<check.states.Length;i++){
                string result=check.states[i];
                linesOut.Add("Copy "+(i+1)+" · "+(result=="matched"?"Original file and contents matched":
                    result=="missing"?"Missing at the saved location":result=="replaced"?"Identity did not match":
                    result=="changed"?"Original file, changed contents":"Could not verify"));
            }
            linesOut.Add("No steps repeated. Review before starting again.");
            return String.Join("\n",linesOut);
        }

        Interruption ReadInterruptedComposition(string path,string id)
        {
            try {
                string dir=Path.GetDirectoryName(path);
                string[] manifest=ReadExactManifest(path,dir);
                if(manifest==null || (manifest.Length!=2 && manifest.Length!=3) ||
                    manifest[0]!="REVIEW" || KindOfScript(manifest[1])!="composition")return null;
                string[] claim=ReadExactManifest(Path.ChangeExtension(path,"claim.json"),dir);
                if(claim==null || claim.Length!=1)return null;
                var serializer=new JavaScriptSerializer {MaxJsonLength=24576,RecursionLimit=6};
                var fields=serializer.Deserialize<Dictionary<string,string>>(claim[0]);
                string task,attempt,digest;
                if(fields==null || fields.Count!=3 || !fields.TryGetValue("task",out task) || task!=id ||
                    !fields.TryGetValue("attempt",out attempt) ||
                    !Regex.IsMatch(attempt??"",@"\A(?:[a-f0-9]{32}|[a-f0-9]{56})\z") ||
                    !fields.TryGetValue("digest",out digest))return null;
                string text=ReadPrivateInput(id);
                if(digest!=Digest(id+"\n"+text))return null;
                var input=serializer.Deserialize<CompositionInput>(text);
                if(input==null || !input.Valid())return null;
                // The queue worker holds the spent file exclusively until it
                // exits. A live or inaccessible claim must survive for retry.
                string marker=Path.ChangeExtension(path,"spent");
                string[] spent=ReadExactManifest(marker,dir);
                if(spent==null){
                    // Compete with a delayed worker for the same create-only
                    // marker. If it wins, leave the claim for another pass.
                    using(new FileStream(marker,FileMode.CreateNew,FileAccess.Write,FileShare.None)){}
                    spent=new string[0];
                }
                Func<string,TaskReceipt> match=json=>{
                    var r=ParseReceipt(json,id);
                    return r!=null && r.run_id==attempt && EditorAttempt.MatchesComposition(input,r)?r:null;
                };
                var staged=manifest.Length==3?match(manifest[2]):null;
                string[] lines=ReadExactManifest(Path.ChangeExtension(path,"receipt.json"),dir);
                var worker=lines!=null && lines.Length==1?match(lines[0]):null;
                if(staged!=null && worker!=null && serializer.Serialize(staged)!=serializer.Serialize(worker))
                    throw new IOException("Conflicting completion evidence.");
                var receipt=staged??worker;
                // Older spent markers are empty. A torn last row cannot
                // invalidate a complete first row or identify a second file.
                int count=input.goal=="editor.derive_chain"?2:1;
                string[] parts=Enumerable.Repeat("-",count).ToArray();
                if(spent!=null && spent.Length<=count){
                    for(int i=0;i<spent.Length;i++){
                        string prefix="out1 "+attempt+" "+digest+" "+(i==0?"1 ":"2 ");
                        if(!spent[i].StartsWith(prefix,StringComparison.Ordinal))break;
                        string seal=spent[i].Substring(prefix.Length);
                        if(!ProofsValid(seal,1))break;
                        parts[i]=seal;
                    }
                }
                string proofs=parts.All(p=>p=="-")?null:String.Join(".",parts);
                if(receipt==null && proofs==null)return null;
                return new Interruption {task_id=id,run_id=attempt,proofs=proofs,
                    phase=staged!=null?"staged":worker!=null?"worker":"prepared",
                    receipt=receipt,input=input,digest=digest};
            }catch(ArgumentException){return null;}
             catch(InvalidOperationException){return null;}
             catch(NotSupportedException){return null;}
        }

        void RetainInterruptedComposition(string path,string id,Func<string,string,string,string> inspect)
        {
            var evidence=ReadInterruptedComposition(path,id);
            if(evidence==null)return;
            string dest=InterruptionEvidence(id);
            Directory.CreateDirectory(history);
            if((File.GetAttributes(history)&FileAttributes.ReparsePoint)!=0)
                throw new IOException("Linked queue history directory.");
            string dir=Path.GetDirectoryName(dest);
            Directory.CreateDirectory(dir);
            if((File.GetAttributes(dir)&FileAttributes.ReparsePoint)!=0)
                throw new IOException("Linked queue recovery directory.");
            if(File.Exists(dest)){
                string[] retained=ReadExactManifest(dest,dir);
                var previous=retained!=null && retained.Length==1?DecodeInterruption(retained[0],id):null;
                // A second interruption can leave only the worker copy. Reuse
                // the first observation, even if files have changed since then.
                if(previous==null || (previous.readback!=null &&
                    previous.readback.proofs!=evidence.proofs))
                    throw new IOException("Queue recovery evidence changed.");
                if(previous.phase=="staged" && evidence.phase=="worker")evidence.phase="staged";
                evidence.readback=previous.readback;
                var parser=new JavaScriptSerializer{MaxJsonLength=2048,RecursionLimit=6};
                if(!SameWire(parser.DeserializeObject(evidence.Encode()),parser.DeserializeObject(retained[0])))
                    throw new IOException("Queue recovery evidence changed.");
                return;
            }
            evidence.Inspect(inspect);
            string staging=dest+"."+Guid.NewGuid().ToString("N")+".tmp";
            try {
                byte[] bytes=Encoding.UTF8.GetBytes(evidence.Encode());
                if(bytes.Length>2048)throw new IOException("Oversized recovery evidence.");
                using(var file=new FileStream(staging,FileMode.CreateNew,FileAccess.Write,FileShare.None)){
                    file.Write(bytes,0,bytes.Length);
                    file.Flush(true);
                }
                // Do not discard the running evidence if publication fails.
                File.Move(staging,dest);
            }finally{File.Delete(staging);}
        }

        public void Recover(){Recover(null);}
        internal void Recover(Func<string,string,string,string> inspect)
        {
            string running=Path.Combine(bridge,"running");
            if(Directory.Exists(running))foreach(var path in Directory.GetFiles(running,"*.job"))
                deferredRecovery.Add(path);
            RetryDeferredRecovery(inspect);

            // This cleanup happens at startup only, never on a deferred retry:
            // a new review during the current tray session must remain valid.
            if(!Directory.Exists(requests))return;
            foreach(var path in Directory.GetFiles(requests)){
                string id=IdOf(path);
                if(!ValidId(id) || (Path.GetExtension(path)!=".cancel" && Path.GetExtension(path)!=".approve"))continue;
                // Keep both markers while an older worker or its evidence
                // still owns the claim. It cannot be replayed from pending.
                if(deferredRecovery.Contains(Path.Combine(running,id+".job")))continue;
                if(!File.Exists(Path.Combine(bridge,"pending",id+".job")))File.Delete(path);
                else if(Path.GetExtension(path)==".approve")File.Delete(path); // Fresh approval for each tray session.
            }
        }

        // The queued PowerShell worker holds this same lane from before its
        // claim check until its script exits. Recover only while we own it;
        // an older worker may have survived the previous tray's process.
        // Return false when the scheduler should hold new claims.
        internal bool RetryDeferredRecovery(Func<string,string,string,string> inspect)
        {
            if(!HasDeferredRecovery)return true;
            using(var lane=new Mutex(false,@"Local\ReflexCoreQueuedDesktop")){
                bool held;
                try{held=lane.WaitOne(0);}catch(AbandonedMutexException){held=true;}
                if(!held){
                    foreach(string path in deferredRecovery)StopDeferred(path);
                    return false;
                }
                try{
                    bool mayLaunch=true;
                    foreach(string path in deferredRecovery.ToArray()){
                        if(TryRecoverOrphan(path,inspect)){
                            deferredRecovery.Remove(path);
                            recoveryWarned.Remove(path);
                        }else if(!StopDeferred(path))mayLaunch=false;
                    }
                    return mayLaunch;
                }finally{lane.ReleaseMutex();}
            }
        }

        bool TryRecoverOrphan(string path,Func<string,string,string,string> inspect)
        {
            try{
                if(ClaimAbsent(path))return true;
                string id=IdOf(path);
                if(!ValidId(id)){Finish(path,"interrupted");return ClaimAbsent(path);}
                bool finished;
                return TryDecision(id,()=>{
                    RetainInterruptedComposition(path,id,inspect);
                    Finish(path,"interrupted");
                    return ClaimAbsent(path);
                },out finished) && finished;
            }catch(IOException){return false;}
             catch(UnauthorizedAccessException){return false;}
        }

        static bool ClaimAbsent(string path)
        {
            // File.Exists also returns false for access errors. Do not
            // silently retire an inaccessible orphan from our retry set.
            try{File.GetAttributes(path);return false;}
            catch(FileNotFoundException){return true;}
            catch(DirectoryNotFoundException){return true;}
        }

        bool StopDeferred(string path)
        {
            string id=IdOf(path);
            if(recoveryWarned.Add(path))
                System.Diagnostics.Trace.TraceWarning("Queue recovery deferred until worker and evidence are accessible: {0}",id);
            if(!ValidId(id))return false;
            try{return Requested(path,"cancel") || Request(id,"cancel");}
            catch(IOException){return false;}
            catch(UnauthorizedAccessException){return false;}
        }
        public void CancelPending()
        {
            if(!Directory.Exists(requests))return;
            foreach(string marker in Directory.GetFiles(requests,"*.cancel")){
                string id=IdOf(marker);
                if(ValidId(id))Finish(Path.Combine(bridge,"pending",id+".job"),"cancelled");
            }
        }
        static IEnumerable<string> Files(string dir,string glob){
            return Directory.Exists(dir)?Directory.GetFiles(dir,glob):new string[0];
        }
        static bool Terminal(string state){
            return state=="completed" || state=="cancelled" || state=="failed" || state=="interrupted";
        }
        IEnumerable<FileInfo> RecentTerminals(string published=null)
        {
            if(!Directory.Exists(history))return Enumerable.Empty<FileInfo>();
            // Finish writes a new terminal record just before the move. IDs only date
            // the request, which can wait for review longer than the entire history.
            return new DirectoryInfo(history).EnumerateFiles()
                .Where(f=>ValidId(IdOf(f.Name)) && Terminal(f.Extension.TrimStart('.')))
                .OrderByDescending(f=>String.Equals(f.FullName,published,StringComparison.OrdinalIgnoreCase))
                .ThenByDescending(f=>f.LastWriteTimeUtc).ThenByDescending(f=>f.Name,StringComparer.Ordinal);
        }
        public bool DeleteHistory(string id,string state)
        {
            if(!ValidId(id) || !Terminal(state))return false;
            var path=Path.Combine(history,id+"."+state);
            if(!File.Exists(path))return false;
            File.Delete(path);
            lock(projectionGate)terminalRecords.Remove(id);
            DeleteMarker(ResultLink(id));
            DeleteInterruptionEvidence(id);
            return true;
        }
        bool RetainedDirectorySafe()
        {
            try{
                foreach(var path in new[]{Path.GetDirectoryName(bridge),bridge,history})
                    if((File.GetAttributes(path)&FileAttributes.ReparsePoint)!=0)return false;
                return true;
            }catch(IOException){return false;}
             catch(UnauthorizedAccessException){return false;}
        }
        void RetainedForSnapshot(FileInfo file,string id,string state,bool safe,out string kind,out string mode,out TaskReceipt receipt)
        {
            kind="local";mode=null;receipt=null;
            try{
                if(!safe || !file.Exists || file.Length>2048 || (file.Attributes&FileAttributes.ReparsePoint)!=0){
                    terminalRecords.Remove(id);return;
                }
                long length=file.Length;
                DateTime modified=file.LastWriteTimeUtc;
                RetainedRecord prior;
                if(terminalRecords.TryGetValue(id,out prior) && prior.Path==file.FullName &&
                    prior.Length==length && prior.Modified==modified){
                    kind=prior.Kind;mode=prior.Mode;receipt=prior.Receipt;return;
                }
                terminalRecords.Remove(id);
                var lines=ReadExactManifest(file.FullName,history);
                if(lines==null || (lines.Length!=2 && lines.Length!=3) ||
                    (lines[0]!="RUN" && lines[0]!="REVIEW"))return;
                string currentKind=KindOfScript(lines[1]);
                TaskReceipt currentReceipt=lines.Length==3?ParseRetainedReceipt(lines[2],id,currentKind,state):null;
                file.Refresh();
                if(!file.Exists || file.Length!=length || file.LastWriteTimeUtc!=modified ||
                    (file.Attributes&FileAttributes.ReparsePoint)!=0)return;
                kind=currentKind;mode=lines[0];receipt=currentReceipt;
                terminalRecords[id]=new RetainedRecord{Path=file.FullName,Length=length,Modified=modified,
                    Kind=kind,Mode=mode,Receipt=receipt};
            }catch(IOException){terminalRecords.Remove(id);}
             catch(UnauthorizedAccessException){terminalRecords.Remove(id);}
        }
        public List<QueueEntry> Snapshot()
        {
            lock(projectionGate)return SnapshotLocked();
        }
        List<QueueEntry> SnapshotLocked()
        {
            var result=new List<QueueEntry>();
            var seen=new HashSet<string>(StringComparer.Ordinal);
            var activeIds=new HashSet<string>(StringComparer.Ordinal);
            var retained=new HashSet<string>(StringComparer.Ordinal);
            foreach(string state in new[]{"running","pending","history"}){
                bool ended=state=="history";
                string dir=ended?history:Path.Combine(bridge,state);
                var paths=ended?RecentTerminals().ToArray():
                    Files(dir,"*.job").OrderBy(x=>x,StringComparer.Ordinal).Select(path=>new FileInfo(path)).ToArray();
                var ambiguous=ended?new HashSet<string>(paths.GroupBy(file=>IdOf(file.Name))
                    .Where(group=>group.Count()>1).Select(group=>group.Key),StringComparer.Ordinal):null;
                if(!ended)foreach(var file in paths)activeIds.Add(IdOf(file.Name));
                bool safe=ended && RetainedDirectorySafe();
                int shown=0;
                foreach(var file in paths){
                    string path=file.FullName,id=IdOf(file.Name);
                    if(!ValidId(id))continue;
                    string label=ended?file.Extension.TrimStart('.'):state;
                    if((ended && !Terminal(label)) || !seen.Add(id))continue;
                    string kind,mode;
                    TaskReceipt receipt=null;
                    if(ended){
                        retained.Add(id);
                        RetainedForSnapshot(file,id,label,safe,out kind,out mode,out receipt);
                        if(ambiguous.Contains(id) || activeIds.Contains(id))receipt=null;
                    }else kind=ReadKind(path,out mode);
                    label=ObservedState(label,path);
                    string progress=null;
                    if(!ended && kind=="composition" && state=="running")try{
                        var status=new FileInfo(Path.ChangeExtension(path,"progress"));
                        if(status.Exists && status.Length<=160 && (status.Attributes&FileAttributes.ReparsePoint)==0){
                            var fields=File.ReadAllLines(status.FullName);
                            if(fields.Length==3 && Regex.IsMatch(fields[1],@"\A[1-6]\z") && new[]{"editor.create_document","artifact.verify_saved_text","artifact.derive_text","artifact.verify_derived"}.Contains(fields[2]))progress="Step "+fields[1]+" · "+fields[2];
                        }
                    }catch(IOException){}
                    bool approved=label=="pending" && ApprovalRecorded(path,kind);
                    // Snapshot is advisory and not decision-locked. Suppress a
                    // pending approval when Stop arrived during the digest read.
                    if(label=="pending")label=ObservedState(label,path);
                    result.Add(new QueueEntry{Id=id,Task=kind,State=label,Progress=progress,SubmissionMode=mode,
                        ApprovalRecorded=label=="pending" && approved,Verification=receipt==null?"not_confirmed":receipt.verification,
                        Reason=receipt==null?"":receipt.reason,Receipt=receipt==null?null:receipt.Copy()});
                    if(++shown==HistoryLimit)break;
                }
            }
            foreach(string id in terminalRecords.Keys.Where(key=>!retained.Contains(key)).ToArray())terminalRecords.Remove(id);
            return result;
        }
    }
}
