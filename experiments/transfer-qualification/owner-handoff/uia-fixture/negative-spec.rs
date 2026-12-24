
fn marker_frame(mark: StatusMark) -> Packet {
    let mut bytes=wire(0,1,1,8,10);
    let color:[u8;4]=match mark {StatusMark::Ready=>[34,139,34,255],StatusMark::Waiting=>[180,130,70,255]};
    let offset=40+((4*8)+(4-2))*4;
    for pixel in bytes[offset..offset+20].chunks_exact_mut(4) {pixel.copy_from_slice(&color);}
    let sample=read(&bytes);
    assert_eq!(sample.marker,Some(mark));
    sample
}
fn owned_sample(mark: StatusMark,native: Fact<ValueFinding>) -> (Stream,Gate,Packet) {
    let mut world=Stream::new(source(),Freshness::default()).unwrap();
    let mut gate=Gate::for_world(&world);
    let sample=marker_frame(mark);
    assert_eq!(gate.observe(&source(),true,sample,11),FrameState::Known(sample.size));
    let after=gate.current.unwrap().accepted_at+Duration::from_micros(1);
    let mut observed=crate::tests::frame(&world,after,1);
    observed.facts.output_value=native;
    // Keep independently tagged UI finding consistent with the accepted Frame.
    observed.reads.ui.as_mut().unwrap().finding=native;
    world.accept(observed,after).unwrap();
    (world,gate,sample)
}

// Exact predicate present in visual.rs's run_status publication guard (781-789).
fn current_status_caller_has_accepted_ready(world: &Stream) -> bool {
    world.last.as_ref().is_some_and(|frame| {
            frame.facts.owned_process == Fact::known(Presence::Present)
                && frame.facts.owned_window == Fact::known(Presence::Present)
                && frame.facts.output_value == Fact::known(ValueFinding::Expected)
        })
}

#[test]
fn existing_caller_guards_all_conflicting_native_statuses() {
    for native in [
       Fact::known(ValueFinding::Expected),
       Fact::known(ValueFinding::Different),
       Fact::Unknown{reason:Reason::ProviderTimeout},
       Fact::Unavailable{reason:Reason::ElementMissing},
       Fact::Ambiguous{reason:Reason::MultipleElements},
    ] {
         let (world,gate,sample)=owned_sample(StatusMark::Ready,native);
         let report=gate.report(&world,sample,Readback::NativeStatus(StatusMark::Ready),30);
         let permitted=current_status_caller_has_accepted_ready(&world);
         println!("native={native:?} shared gate={} existing caller={permitted}",report.is_ok());
         assert_eq!(permitted,native==Fact::known(ValueFinding::Expected));
         if permitted {assert!(report.is_ok());}
    }
}
#[test]
fn shared_native_status_receipt_must_refuse_mismatching_accepted_native_fact() {
    let (world,gate,sample)=owned_sample(StatusMark::Ready,Fact::known(ValueFinding::Different));
    assert!(gate.report(&world,sample,Readback::NativeStatus(StatusMark::Ready),30).is_err());
}
#[test]
fn exact_rendered_witness_stays_independent_of_native_logical_status() {
    for (native,pixel,adjacent,discrepancy) in [
      (ValueFinding::Expected,StatusMark::Ready,StatusMark::Ready,false),
      (ValueFinding::Expected,StatusMark::Waiting,StatusMark::Waiting,true),
      (ValueFinding::Different,StatusMark::Waiting,StatusMark::Waiting,false),
    ] {
      let (world,gate,sample)=owned_sample(pixel,Fact::known(native));
      let logical=if native==ValueFinding::Expected{StatusMark::Ready}else{StatusMark::Waiting};
      assert_eq!(verified_mismatch(logical,sample.marker,adjacent).unwrap(),discrepancy);
      let receipt=gate.report(&world,sample,Readback::RenderedMarker(adjacent),30).unwrap();
      assert_eq!(receipt["readback"]["witness"],"rendered_marker");
      assert_eq!(receipt["execution_authority"],false);
      let wrong=if adjacent==StatusMark::Ready{StatusMark::Waiting}else{StatusMark::Ready};
      assert!(gate.report(&world,sample,Readback::RenderedMarker(wrong),30).is_err());
    }
}
#[test]
fn waiting_marker_cannot_establish_exact_waiting_from_existing_nonmatch_predicate() {
    // Different means not the exact EXPECTED string, not an exact Waiting value.
    let mut accepted=0;
    for native in [ValueFinding::Expected,ValueFinding::Different] {
      let (world,gate,sample)=owned_sample(StatusMark::Waiting,Fact::known(native));
      let report=gate.report(&world,sample,Readback::NativeStatus(StatusMark::Waiting),30);
      println!("native={native:?}, claimed native Waiting accepted={}",report.is_ok());
      accepted+=usize::from(report.is_ok());
    }
    assert_eq!(accepted,0,"current accepted predicate cannot affirm exact Waiting");
}
