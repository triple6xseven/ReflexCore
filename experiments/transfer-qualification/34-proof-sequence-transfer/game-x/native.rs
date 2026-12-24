
#[test]
fn export_neutral_readings(){
    use super::{Packet,Signal};
    use serde_json::json;
    use std::{io::Write,fs::File};
    fn word(x:u32,y:u32,w:u32,text:&str)->Label {
        Label{left:x,top:y,right:x+w,bottom:y+12,text:text.to_owned()}
    }
    fn generate(name:&str,value:&str,change:bool,partial:bool,duplicate:bool,later:bool)->serde_json::Value{
        let size=Geometry{width:128,height:96};
        let pixels=vec![0u8;4*128*96];
        let mut history=None;
        let mut outputs=Vec::new();
        for seq in [3u64,9,15].into_iter().take(if later {3}else{2}) {
            let time=if seq==3 {10_000_000}else if seq==9 {14_000_000}else{18_000_000};
            let value_here=if change && seq==3 {"3"} else {value};
            let mut labels=vec![word(10,10,26,name),word(42,10,9,value_here)];
            if duplicate { labels.extend([word(10,60,26,name),word(42,60,9,"9")]); }
            let frame=FrameObservation{frame:Packet{status:Signal::Live,size,generation:1,sequence:seq,
                captured:time,received:time+5,marker:None},observed:time+6,accepted_at:std::time::Instant::now()};
            let (delta,tiles)=Layout::compare(history.as_ref(),frame,&pixels,&labels,false,partial);
            outputs.push(json!({"labels":labels,"spatial":delta,"clipped":partial,"rejected":0}));
            history=Some(Layout::retain(frame,delta,labels,false,tiles));
        }
        outputs.pop().unwrap()
    }
    let stable=generate("Progress","4",false,false,false,false);
    let different=generate("Loading","4",false,false,false,false);
    let value=generate("Progress","5",false,false,false,false);
    let change=generate("Progress","4",true,false,false,false);
    let miss=generate("Progress","4",false,true,false,false);
    let ambiguous=generate("Progress","4",false,false,true,false);
    for obj in [&stable,&different,&value] {
        assert_eq!(obj["spatial"]["fields"].as_array().unwrap().len(),1);
    }
    for obj in [&change,&miss,&ambiguous] {
        assert!(obj["spatial"]["fields"].as_array().unwrap().is_empty());
    }
    let later=generate("Progress","4",false,false,false,true);
    let payload=json!({"later":later,"stable":stable,"different":different,"different_value":value,
                       "changed_value":change,"partial":miss,"ambiguous":ambiguous});
    let path=std::env::var("NEUTRAL_RECEIPTS").unwrap();
    let mut out=File::create(path).unwrap();
    writeln!(out,"{}",payload).unwrap();
}
