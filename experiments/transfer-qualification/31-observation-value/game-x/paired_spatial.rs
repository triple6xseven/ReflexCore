
#[cfg(test)]
mod voi31 {
    use super::*;
    use super::super::{Packet, Signal};
    // Fixed synthetic label boxes and zero pixels are test carriers, never OCR or a real frame.
    fn final_count(probes: &[(u64, i64, Option<u8>)]) -> Vec<Option<u8>> {
        let raster = vec![0u8; 128 * 96 * 4];
        let mut history = None;
        let mut reports = Vec::new();
        for &(seq, ms, counter) in probes {
            let time = ms * 10_000;
            let f = FrameObservation { frame: Packet { status: Signal::Live,
                size: Geometry{width:128, height:96},generation:3,sequence:seq,
                captured:time,received:time+5,marker:None },observed:time+6,
                accepted_at:std::time::Instant::now() };
            let mut labels = vec![Label {left:10,top:15,right:35,bottom:29,text:"Progress".into()}];
            if let Some(value) = counter {
                labels.push(Label {left:42,top:15,right:53,bottom:29,text:value.to_string()});
            }
            let (delta, tiles) = Layout::compare(history.as_ref(), f, &raster, &labels, false, false);
            let accepted = if delta.fields.len() == 1 {
                let item = &delta.fields[0];
                assert_eq!(item.words, [1]);
                assert_eq!(item.value, 2);
                counter
            } else { assert!(delta.fields.is_empty()); None };
            reports.push(accepted);
            history = Some(Layout::retain(f, delta, labels, false, tiles));
        }
        reports
    }
    fn schedules(a:Option<u8>,b:Option<u8>,c:Option<u8>) -> (Option<u8>,Option<u8>) {
        let first = (2,100,a);
        let optional = (9,500,b);
        let final_frame = (17,710,c);
        let without = final_count(&[first,final_frame]);
        let with = final_count(&[first,optional,final_frame]);
        (*without.last().unwrap(), *with.last().unwrap())
    }
    #[test]
    fn dropping_optional_emitted_receipt_does_not_remove_its_effect() {
        // Monotone 4->5->5: final frame only has corroboration in the with-read branch.
        assert_eq!(schedules(Some(4),Some(5),Some(5)), (None,Some(5)));
        // Constant underlying 4, temporarily unreadable: the extra read *removes*
        // corroboration. Both final raw label sets are byte-identical.
        assert_eq!(schedules(Some(4),None,Some(4)), (Some(4),None));
    }
    #[test]
    fn paired_reference_over_four_possible_raw_label_states() {
        let values = [None, Some(1u8), Some(2), Some(3)];
        let mut counts = [0;3]; // gained, lost, same delivery at the final capture
        for a in values { for b in values { for c in values {
            let (x,y) = schedules(a,b,c);
            assert_eq!(x, if a == c {c} else {None});
            assert_eq!(y, if b == c {c} else {None});
            println!("VOI31_PAIR {} {} {} {} {}", a.unwrap_or(0),b.unwrap_or(0),c.unwrap_or(0),x.unwrap_or(0),y.unwrap_or(0));
            counts[match (x.is_some(),y.is_some()) {(false,true)=>0,(true,false)=>1,_=>2}] += 1;
        }}}
        assert_eq!(counts,[9,9,46]);
        println!("constructed_field_pairs=64 gained={} lost={} tied={}",counts[0],counts[1],counts[2]);
    }
}
