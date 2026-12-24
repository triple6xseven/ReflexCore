using System;
using System.IO;
using System.Linq;
using System.Globalization;
using System.Text.Json;
using System.Collections.Generic;
using ReflexCore.Vision;
using ReflexCore.Studio;

namespace ReflexCore.Studio {
    // Fixture carriers, NOT Windows/presentation authentication.
    internal sealed class FakeFocus { internal bool IsExpanded=true; }
    internal sealed class FakeToggle { internal bool? IsChecked; }
    internal sealed class FakeSession {
        internal object Capture;
        internal long Generation;
        internal bool Allowed=true;
        internal bool CanPresent(VisionFrameInfo f) => Allowed && f!=null &&
              f.Capture==Capture && f.Generation==Generation;
    }
}

internal static class Witness {
    const long Capture1=14_000_000, Now1=Capture1+100;
    static readonly Guid Session1=Guid.Parse("00000000-0000-0000-0000-000000000001");
    static JsonElement dict;
    static int checks;
    static void Check(bool cond,string message) {
        checks++;
        if(!cond) throw new Exception(message);
    }
    static WindowTextReader.Reading Receipt(string key) =>
        JsonSerializer.Deserialize<WindowTextReader.Reading>(dict.GetProperty(key).GetRawText());

    // Snapshot stands for an immutable owner binding during the offline query;
    // only the producer may originate it. Nothing is trusted from an imported
    // external fact. Ref comparisons are process-local, not serialized IDs.
    sealed class Slice {
        internal Guid Session=Session1;
        internal WindowTextReader Reader;
        internal OracleFieldReview Approved;
        internal VisionFrameInfo Frame,Display;
        internal WindowTextReader.Reading Reading;
        internal byte[] DisplayPixels;
        internal int Goal=1; // neutral Progress
        internal int Attempt;
        internal bool SettledRead=true;
        internal ReviewView View;
    }
    sealed record Identity(Slice Owner,WindowTextReader.Reading Reading,
        VisionFrameInfo Frame,VisionFrameInfo Display,OracleFieldReview Review,
        Guid Session,int Goal,int Attempt);
    sealed record Fresh(Slice Owner,WindowTextReader.Reading Reading,
        VisionFrameInfo Frame,VisionFrameInfo Display,OracleFieldReview Review,
        Guid Session,int Goal,int Attempt,int Value);

    static Slice New(string current="stable",object capture=null,long gen=1,Guid? session=null,
        long seq=9,long stamp=Capture1,WindowTextReader reused=null,OracleFieldReview approval=null){
        capture ??= new object();
        var owner=new Slice{Reader=reused??new WindowTextReader(),Attempt=seq==9?2:3,
            Session=session??Session1};
        var frame=new VisionFrameInfo(128,96,seq,gen,stamp,capture);
        var predecessor=new VisionFrameInfo(128,96,seq==9?3:9,gen,stamp-4_000_000,capture);
        var prior=Receipt("stable");
        var r=Receipt(current);
        owner.Frame=owner.Display=frame;
        owner.Reading=r;
        owner.DisplayPixels=new byte[128*96*4];
        owner.Reader.FixtureReceipt(frame,predecessor,r,new byte[owner.DisplayPixels.Length],
            current=="ambiguous"?4:2);
        // Test-declared expected neutral semantics. This is not a user or model
        // approval. Stable candidate identity from native repeated reading is
        // frozen in the synthetic owner's review before evaluating alternatives.
        owner.Approved=approval??new OracleFieldReview(owner.Session,owner.Reader,frame,owner.Goal,
            OracleFieldReview.Collect(prior,prior.labels),"fixture");
        owner.View=new ReviewView{reader=owner.Reader,drawn=frame,displayed=frame,
            session=new FakeSession{Capture=capture,Generation=gen}};
        return owner;
    }
    static void ResetClock(long now=Now1) => VisionFrameInfo.FixtureNow=now;
    static Identity QuestionIdentity(Slice s){
        // A *candidate* structural identity, deliberately not yet a current
        // visible field. Use the actual collector against the complete owned
        // receipt rather than pretending that this list is the shown list.
        var candidate=OracleFieldReview.Collect(s.Reading,s.Reading.labels);
        if(candidate.Length!=1 || candidate[0].Text!="Progress" || candidate[0].Unit!="number" ||
            !s.Approved.Same(s.Session,s.Reader,s.Frame,s.Goal,candidate)) return null;
        return new Identity(s,s.Reading,s.Frame,s.Display,s.Approved,s.Session,s.Goal,s.Attempt);
    }
    static Fresh QuestionFresh(Slice s){
        // This question does not grant meaning to the number. It examines the
        // fixture's predeclared two-region support at the owner-normal read.
        // CanReview is the exact current generic view guard with fake native owner.
        if(!s.SettledRead || s.Reading.labels.Length<2 || !s.View.Check() ||
            s.View.drawn!=s.Frame || s.View.displayed!=s.Display ||
            s.Reader.Result!=s.Reading || s.Reader.Evidence!=s.Frame) return null;
        var name=s.Reading.labels[0];
        var value=s.Reading.labels[1];
        if(!s.Reader.Unchanged(name,s.Display,s.DisplayPixels) ||
           !s.Reader.Unchanged(value,s.Display,s.DisplayPixels) ||
           !int.TryParse(value.text,NumberStyles.None,CultureInfo.InvariantCulture,out int n) ||
           n<0 || n>10) return null;
        return new Fresh(s,s.Reading,s.Frame,s.Display,s.Approved,s.Session,s.Goal,s.Attempt,n);
    }
    static bool Join(Slice current,Identity a,Fresh b){
        // New hypothetical owner fence. Existing overlay may corroborate
        // unchanged regions on a newer frame, but this experiment issues
        // one indivisible observation tied to one admitted frame only.
        if(a==null || b==null || a.Owner!=current || b.Owner!=current ||
            a.Session!=current.Session || b.Session!=current.Session ||
            a.Goal!=current.Goal || b.Goal!=current.Goal ||
            a.Attempt!=current.Attempt || b.Attempt!=current.Attempt ||
            a.Reading!=current.Reading || b.Reading!=current.Reading ||
            a.Review!=current.Approved || b.Review!=current.Approved ||
            a.Frame!=current.Frame || b.Frame!=current.Frame ||
            a.Display!=current.Display || b.Display!=current.Display ||
            current.Display!=current.Frame) return false;
        // Final fence at current cutoff catches stale facts, revoked review,
        // changed scope, cancelled read or changed pixels after both questions.
        if(QuestionIdentity(current)==null ||
            QuestionFresh(current)?.Value!=b.Value) return false;
        var shown=current.Reading.labels.Where(w=>current.Reader.Unchanged(w,current.Display,current.DisplayPixels)).ToList();
        var actual=OracleFieldReview.Collect(current.Reading,shown);
        return current.Approved.Same(current.Session,current.Reader,current.Frame,current.Goal,actual);
    }
    static void Emit(string name,Slice current,Identity a,Fresh b,bool i,bool f,bool joint){
        bool actual=Join(current,a,b);
        Check((a!=null)==i,name+" identity");
        Check((b!=null)==f,name+" fresh");
        Check(actual==joint,name+" join");
        Console.WriteLine(JsonSerializer.Serialize(new{scenario=name,identity=a!=null,fresh=b!=null,
            naive_both=a!=null&&b!=null,joint=actual,value=actual?b.Value:(int?)null,
            independently_verified_task_settlement=false,execution=false,training=false}));
    }
    static void Case(string name,Slice current,bool i,bool f,bool joint) =>
        Emit(name,current,QuestionIdentity(current),QuestionFresh(current),i,f,joint);
    static void Main(string[] args){
        using var native=JsonDocument.Parse(File.ReadAllText(args[0]));
        dict=native.RootElement;
        ResetClock();
        var good=New(); Case("same_current_owner_frame",good,true,true,true);
        Emit("identity_alone",good,QuestionIdentity(good),null,true,false,false);
        Emit("fresh_alone",good,null,QuestionFresh(good),false,true,false);
        var changedPixel=New(); changedPixel.DisplayPixels[(10*128+42)*4]=1;
        Case("identity_without_current_number_pixels",changedPixel,true,false,false);
        var changedName=New(); changedName.DisplayPixels[(10*128+10)*4]=1;
        Case("identity_without_current_name_pixels",changedName,true,false,false);
        Case("fresh_but_different_visible_identity",New("different"),false,true,false);
        Case("fresh_but_different_value_identity",New("different_value"),false,true,false);
        Case("fresh_pixels_changed_value_unstable_group",New("changed_value"),false,true,false);
        Case("fresh_pixels_partial_ocr",New("partial"),false,true,false);
        Case("fresh_pixels_ambiguous_context",New("ambiguous"),false,true,false);
        var lost=New(); lost.View.session.Allowed=false;
        Case("identity_owner_lost",lost,true,false,false);
        var pending=New(); pending.SettledRead=false;
        Case("identity_but_unsettled_worker_read",pending,true,false,false);
        // Both independently genuine positives, but each belongs to a different
        // fixture owner/capture/session/generation/receipt. An AND of booleans lies.
        var other=New(); Emit("distinct_owner_same_numeric_metadata",good,
           QuestionIdentity(good),QuestionFresh(other),true,true,false);
        var session2=New(session:Guid.Parse("00000000-0000-0000-0000-000000000002"));
        Emit("distinct_session",good,QuestionIdentity(good),QuestionFresh(session2),true,true,false);
        var gen2=New(gen:2);
        Emit("distinct_generation",good,QuestionIdentity(good),QuestionFresh(gen2),true,true,false);
        // Source may corroborate a newer matching frame while the previous
        // OCR is fresh. That is a valid display mode, not a joined *new* reading.
        var preview=New();
        preview.Display=new VisionFrameInfo(128,96,10,1,Capture1+1,preview.Frame.Capture);
        preview.View.displayed=preview.Display;
        Case("fresh_display_newer_frame_not_one_atomic_read",preview,true,true,false);
        var old=New(); var a=QuestionIdentity(old); var b=QuestionFresh(old);
        Check(a!=null && b!=null,"start fresh");
        ResetClock(Capture1+6_500_000); Emit("exact_expiry_boundary_inclusive",old,a,b,true,true,true);
        ResetClock(Capture1+6_500_001); Emit("paired_positive_expired_before_cutoff",old,a,b,true,true,false);
        ResetClock(); var stopped=New(); a=QuestionIdentity(stopped); b=QuestionFresh(stopped);
        stopped.SettledRead=false; stopped.View.session.Allowed=false;
        Emit("paired_positive_stop_before_cutoff",stopped,a,b,true,true,false);
        var mutation=New(); a=QuestionIdentity(mutation); b=QuestionFresh(mutation);
        mutation.DisplayPixels[(10*128+42)*4]=1;
        Emit("paired_positive_pixels_changed_before_cutoff",mutation,a,b,true,true,false);
        // Real native later reading (sequence 15) from same history. Old facts
        // remain within 650ms but cannot witness a newly admitted attempt.
        var initial=New(); a=QuestionIdentity(initial); b=QuestionFresh(initial);
        ResetClock(18_000_100);
        var later=New("later",capture:initial.Frame.Capture,seq:15,stamp:18_000_000,
            reused:initial.Reader,approval:initial.Approved);
        Case("same_owner_new_admitted_read_own_pair",later,true,true,true);
        Emit("old_identity_plus_new_fresh_same_reader",later,a,QuestionFresh(later),true,true,false);
        Emit("new_identity_plus_old_fresh_same_reader",later,QuestionIdentity(later),b,true,true,false);
        Emit("both_old_facts_after_new_receipt",later,a,b,true,true,false);
        Console.Error.WriteLine("managed_checks="+checks);
    }
}
