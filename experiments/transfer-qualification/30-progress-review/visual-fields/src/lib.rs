#![allow(dead_code)]
pub mod flow { pub mod world {
    #[derive(Clone,Copy,PartialEq,Eq,Debug)] struct Geometry {width:u32,height:u32}
    #[derive(Clone,Copy)] enum Signal {Live}
    #[derive(Clone,Copy)] struct Packet {status:Signal, size:Geometry, generation:u64, sequence:u64,captured:i64,received:i64,marker:Option<()>}
    #[derive(Clone,Copy)] struct FrameObservation {frame:Packet,observed:i64,accepted_at:std::time::Instant}
    const MAX_AGE_100NS:i64=6_500_000;
    mod labels {#[derive(Clone,PartialEq,Debug)] pub struct Label { pub left:u32,pub top:u32,pub right:u32,pub bottom:u32,pub text:String}}
    mod spatial;
}}
