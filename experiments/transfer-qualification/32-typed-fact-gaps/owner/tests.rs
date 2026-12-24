#[cfg(test)]
mod review {
    use super::*;
    fn facts(ui:Fact<ValueFinding>,disk:Fact<DiskFinding>)->Facts{
        Facts {owned_process:Fact::known(Presence::Present),owned_window:Fact::known(Presence::Present),
        output_element:Fact::known(Presence::Present),output_value:ui,
        owned_artifact:Fact::known(Presence::Present),independent_disk:disk}
    }
    fn frame(at:Instant,facts:Facts)->Frame{
        Frame{source:"fixture",capture:3,session:"test".into(),entity:Entity{id:"e".into(),generation:"g".into()},
        sequence:3,capture_start:at,reads:SourceReads::instant(at,3,facts),capture_unix_ms:1,facts,capture_us:0}
    }
    fn decision(f:&Frame, projected:Facts, at:Instant)->Decision{
        Evidence{frame:f,projected,freshness:Freshness::default(),retired:false,epoch:f.capture_start,checked_at:at}.decision()
    }
    const UI:Fact<ValueFinding>=Fact::Known{value:ValueFinding::Expected};
    const DISK:Fact<DiskFinding>=Fact::Known{value:DiskFinding::Match};
    #[test] fn first_reason_is_not_the_full_gap_set(){
        let t=Instant::now();
        let missing=Fact::Unknown{reason:Reason::ProviderTimeout};
        let unreadable=Fact::Unknown{reason:Reason::ArtifactUnreadable};
        let single=facts(missing,DISK);
        let double=facts(missing,unreadable);
        let a=frame(t,single);let b=frame(t,double);
        assert_eq!(decision(&a,single,t),decision(&b,double,t));
        assert_eq!(decision(&a,single,t).reason,Explanation::UiUnavailable);
        assert_ne!(single.independent_disk,double.independent_disk);
        println!("same diagnostic=UiUnavailable; independently missing fact sets={{ui}} and {{ui,disk}}");
    }
    #[test] fn independent_read_cannot_be_spliced_into_old_capture(){
        let t=Instant::now();let expected=facts(UI,DISK);
        let mut f=frame(t,expected);
        assert_eq!(decision(&f,expected,t).reason,Explanation::BothMatchExpected);
        f.reads.disk.capture=4;
        assert_eq!(decision(&f,expected,t).reason,Explanation::EvidenceBindingMismatch);
        // Even if a flawed adapter relabels the new capture, chronology is required.
        f.reads.disk.capture=3;
        let later=t+Duration::from_millis(751);
        f.reads.disk.interval=ReadInterval{start:later,end:later};
        f.reads.ownership_at=later;
        assert_eq!(decision(&f,expected,later).reason,Explanation::OutsideCaptureWindow);
    }
    #[test] fn stale_confirmed_absence_and_failed_read_remain_distinct(){
        let absent=Fact::<DiskFinding>::Unavailable{reason:Reason::ArtifactMissing};
        let failed=Fact::<DiskFinding>::Unknown{reason:Reason::ArtifactUnreadable};
        assert_eq!(absent.at(Duration::from_millis(5),5),absent);
        assert!(matches!(absent.at(Duration::from_micros(5001),5),Fact::Stale{..}));
        assert_eq!(failed.at(Duration::from_millis(6),5),failed);
        assert!(matches!(classify_ui(Some("scan_incomplete")).0,Fact::Unknown{reason:Reason::TraversalBudget}));
        assert!(matches!(classify_ui(Some("not_found")).0,Fact::Unavailable{reason:Reason::ElementMissing}));
    }
    #[test] fn addressed_result_does_not_encode_search_scope(){
        // classify_ui sees the same status from path-only and full selector.
        // In main world observe passes no --path. Do not feed a future addressed
        // reply into the whole-tree classifier and infer global uniqueness.
        assert_eq!(classify_ui(Some("assertion_passed")), (Fact::known(Presence::Present),UI));
        assert_eq!(classify_ui(Some("not_found")).0,Fact::Unavailable{reason:Reason::ElementMissing});
    }
}
