
#[cfg(test)]
mod roi32 {
    use super::*;
    use super::super::{Packet, Signal};
    fn word(x:u32,y:u32,w:u32,text:&str)->Label {
        Label {left:x,top:y,right:x+w,bottom:y+12,text:text.to_owned()}
    }
    fn pair(labels: &[Label], size: Geometry, partial: bool, generation_change: bool) -> (Boundary,usize) {
        let image=vec![0u8; (4*size.width*size.height) as usize];
        let f=|i:u64,gen:u64| {
            let time=(i*4_000_000) as i64;
            FrameObservation {frame:Packet{status:Signal::Live,size,generation:gen,sequence:3*i,
                captured:time,received:time+5,marker:None},observed:time+8,
                accepted_at:std::time::Instant::now()}
        };
        let (delta,tiles)=Layout::compare(None,f(1,1),&image,labels,false,false);
        let prior=Layout::retain(f(1,1),delta,labels.iter().map(|w| Label {
            left:w.left,top:w.top,right:w.right,bottom:w.bottom,text:w.text.clone()}).collect(),false,tiles);
        let (out,_)=Layout::compare(Some(&prior),f(2,if generation_change {2}else{1}),&image,labels,false,partial);
        (out.boundary,out.fields.len())
    }
    #[test]
    fn roi_hides_an_outside_duplicate_and_is_not_equivalent_to_complete_field_review() {
        let local = [word(10,10,26,"Progress"),word(42,10,9,"4")];
        let mut full = vec![word(10,10,26,"Progress"),word(42,10,9,"4")];
        full.extend([word(10,60,26,"Progress"),word(42,60,9,"9")]);
        let crop=Geometry{width:64,height:32};
        let frame=Geometry{width:128,height:96};
        assert_eq!(pair(&local,crop,false,false),(Boundary::Compared,1));
        assert_eq!(pair(&local,frame,false,false),(Boundary::Compared,1));
        assert_eq!(pair(&full,frame,false,false),(Boundary::Compared,0));
        assert_eq!(pair(&local,frame,true,false),(Boundary::Partial,0));
        assert_eq!(pair(&local,crop,true,false),(Boundary::Partial,0));
        assert_eq!(pair(&local,crop,false,true),(Boundary::Geometry,0));
        println!("constructed_context: identical partial raw labels [Progress,4] have a unique-field world and an ambiguous two-field world; crop-only cannot distinguish them");
    }
    #[test]
    fn unchanged_crop_cannot_keep_the_old_unique_approval_when_context_changes(){
        fn sequence(crop:bool)->Vec<usize>{
            let size=if crop {Geometry{width:64,height:32}}else{Geometry{width:128,height:96}};
            let image=vec![0u8;(4*size.width*size.height) as usize];
            let mut last=None;
            let mut sizes=Vec::new();
            for i in 1..=4u64 {
                let mut labels=vec![word(10,10,26,"Progress"),word(42,10,9,"4")];
                if !crop && i>=3 {
                    labels.extend([word(10,60,26,"Progress"),word(42,60,9,"9")]);
                }
                let time=(i*4_000_000) as i64;
                let frame=FrameObservation {frame:Packet{status:Signal::Live,size,generation:1,sequence:i*3,
                    captured:time,received:time+5,marker:None},observed:time+8,
                    accepted_at:std::time::Instant::now()};
                let (d,tiles)=Layout::compare(last.as_ref(),frame,&image,&labels,false,false);
                sizes.push(d.fields.len());
                last=Some(Layout::retain(frame,d,labels,false,tiles));
            }
            sizes
        }
        // Full groups withhold duplicate names among repeated eligible fields.
        // On the *first* new duplicate frame the new candidate is not yet repeated.
        // A pre-existing stable group is not proof of global semantic uniqueness.
        assert_eq!(sequence(false),[0,1,1,0]);
        assert_eq!(sequence(true),[0,1,1,1]);
        println!("constructed_context_changing_later: full [0,1,1,0], crop [0,1,1,1]");
    }

}
