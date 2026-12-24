
#[cfg(test)]
mod roi32_gate {
    use super::*;
    fn source()->Entity { Entity{id:"synthetic-source".into(),generation:"selected-window".into()} }
    fn packet(w:u32,h:u32,sequence:u64,generation:u64,captured:i64,body_len:usize,received:i64)->io::Result<(Packet,Vec<u8>)> {
        let h=Header{status:Signal::Live,width:w,height:h,generation,sequence,captured};
        let wire:rvf1::Wire=h.into();
        let mut reader=std::io::Cursor::new([wire.to_vec(),vec![0;body_len]].concat());
        let mut pixels=Vec::new();
        let p=packet_into(&mut reader,false,||Ok(received),Some(&mut pixels))?;
        Ok((p,pixels))
    }
    #[test]
    fn rvf1_rejects_truncated_partial_and_same_generation_roi_geometry() {
        let s=source(); let mut g=Gate::new(s.clone());
        let t=10_000_000;
        let (p,b)=packet(128,96,10,3,t,128*96*4,t+100).unwrap();
        assert_eq!(b.len(),128*96*4);
        assert!(matches!(g.observe(&s,true,p,t+100),FrameState::Known(_)));
        assert!(g.current_at_readback(&s,p,t+MAX_AGE_100NS).is_some());
        assert!(g.current_at_readback(&s,p,t+MAX_AGE_100NS+1).is_none());
        assert_eq!(packet(128,96,13,3,t+2000,128*96*4-1,t+2100).unwrap_err().kind(),io::ErrorKind::UnexpectedEof);
        // Same-generation shape change must not smuggle a smaller region in.
        let (cropped,_)=packet(64,32,13,3,t+2000,64*32*4,t+2100).unwrap();
        assert_eq!(g.observe(&s,true,cropped,t+2200),FrameState::Invalid);
        assert!(g.retired);
    }
    #[test]
    fn replay_or_new_generation_is_not_newly_authorized_crop() {
        let s=source(); let mut g=Gate::new(s.clone());
        let t=1_000_000;
        let (p,_)=packet(128,96,1,7,t,128*96*4,t+100).unwrap();
        assert!(matches!(g.observe(&s,true,p,t+100),FrameState::Known(_)));
        // Renewing arrival age cannot make an old same-sequence frame an observation.
        let (replay,_)=packet(128,96,1,7,t,128*96*4,t+1000).unwrap();
        assert_eq!(g.observe(&s,true,replay,t+1200),FrameState::Invalid);
        assert!(g.current_at_readback(&s,p,t+1200).is_none());
        let (new,_)=packet(64,32,2,8,t+2000,64*32*4,t+2100).unwrap();
        // New generation is legal frame geometry, NOT continuous owner field identity.
        assert!(matches!(g.observe(&s,true,new,t+2200),FrameState::Known(_)));
        assert!(g.current_at_readback(&s,p,t+2200).is_none());
    }
}
