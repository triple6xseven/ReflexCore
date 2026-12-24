
#[cfg(test)]
mod roi32_prepare {
    use super::*;
    #[derive(Copy, Clone, Debug)]
    struct Rect { l:u32,t:u32,r:u32,b:u32 }
    impl Rect {
        fn size(self)->Geometry{ Geometry{width:self.r-self.l,height:self.b-self.t} }
        fn halo(self,frame:Geometry)->Self{Self{l:self.l.saturating_sub(1),t:self.t.saturating_sub(1),
            r:(self.r+1).min(frame.width),b:(self.b+1).min(frame.height)}}
    }
    fn extract(src:&[u8],w:u32,rect:Rect,channels:u32)->Vec<u8>{
        let mut out=Vec::new();
        for y in rect.t..rect.b {
            let at=(y*w+rect.l)*channels;
            out.extend_from_slice(&src[at as usize..(at+(rect.r-rect.l)*channels) as usize]);
        }
        out
    }
    fn inside_scaled(rect:Rect,base:Rect,factor:u32)->Rect{
        Rect {l:(rect.l-base.l)*factor,t:(rect.t-base.t)*factor,r:(rect.r-base.l)*factor,b:(rect.b-base.t)*factor}
    }
    #[test]
    fn exact_generic_preparation_needs_same_scale_and_halo_for_light_border(){
        let mut count=0u32;
        let mut naked_different=0u32;
        let mut light_controls=0u32;
        for w in 1..=8 { for h in 1..=8 {
            let frame=Geometry{width:w,height:h};
            let whole=Rect{l:0,t:0,r:w,b:h};
            let mut bgra=Vec::new();
            for y in 0..h {for x in 0..w{
                let b=if (x*7+y*11)%4<2 {255u8}else{125u8};
                let g=if (x+y)%3==0 {250u8}else{b};
                bgra.extend_from_slice(&[b,g,b,255]);
            }}
            for factor in 1..=3 {for light in [false,true] {
                let full=prepare(&bgra,frame,factor,light);
                for l in 0..w {for t in 0..h {for r in l+1..=w {for b in t+1..=h{
                    let roi=Rect{l,t,r,b};
                    let halo=roi.halo(frame);
                    let baseline=extract(&full,w*factor,inside_scaled(roi,whole,factor),1);
                    let naked=prepare(&extract(&bgra,w,roi,4),roi.size(),factor,light);
                    let padded=prepare(&extract(&bgra,w,halo,4),halo.size(),factor,light);
                    let inside=extract(&padded,halo.size().width*factor,inside_scaled(roi,halo,factor),1);
                    assert_eq!(baseline,inside,"frame {w}x{h}, roi {roi:?}, factor {factor}, light {light}");
                    if light {
                        light_controls+=1;
                        naked_different+=(baseline!=naked) as u32;
                    }else{assert_eq!(baseline,naked);}
                    count+=1;
                }}}}
            }}
        }}
        assert!(naked_different>0);
        println!("prep_pairs={count} halo_mismatches=0 light_naked_different={naked_different}/{light_controls}");
    }
    #[test]
    fn projection_is_local_to_raster_and_factor_not_blind_full_frame_translation() {
        let frame=Geometry{width:1280,height:720};
        let crop=Geometry{width:130,height:50};
        let full_scale=scale(frame,4096,true).unwrap();
        let crop_scale=scale(crop,4096,true).unwrap();
        assert_eq!((full_scale,crop_scale),(2,3));
        // A 128x48 content rectangle with one native pixel of available halo yields
        // exactly 26,000 grayscale samples at the *same* scale as the full frame.
        // This is preparation work-size only, not a measured native OCR speedup.
        assert_eq!((frame.width*frame.height*full_scale*full_scale,crop.width*crop.height*full_scale*full_scale),
                   (3_686_400,26_000));
        let p=Projection::new(Geometry{width:40,height:30},2,0.).unwrap();
        let region=p.region(4.,6.,2.,2.).unwrap();
        assert_eq!(region,(2,3,3,4));
        let projected=Projection::new(crop,3,0.).unwrap().region(3.,3.,3.,3.).unwrap();
        let wrong=Projection::new(crop,2,0.).unwrap().region(3.,3.,3.,3.).unwrap();
        assert_eq!(projected,(1,1,2,2));
        assert_eq!(wrong,(1,1,3,3));
        // A crop-local text angle rotates about the crop center, then translates.
        // Reusing the full-frame center gives a different result.
        let local=Projection::new(Geometry{width:20,height:20},1,90.).unwrap().region(4.,4.,4.,4.).unwrap();
        let full=Projection::new(Geometry{width:64,height:64},1,90.).unwrap().region(14.,14.,4.,4.).unwrap();
        assert_ne!((local.0+10,local.1+10,local.2+10,local.3+10),full);
        assert!(p.region(-1.,0.,2.,2.).is_none());
        assert!(p.region(78.,58.,4.,4.).is_none());
        println!("gray_samples full={} equal_scale_crop={} independent_scale_crop={}",3_686_400,26_000,58_500);
    }
    #[test]
    fn row1_parser_has_no_roi_envelope() {
        let id="00000000000000000000000000000001";
        let source=[b"ROW1".as_slice(),id.as_bytes(),&[1]].concat();
        let (_,bright,compare)=read_binding(&mut io::Cursor::new(source.clone())).unwrap().unwrap();
        assert!(bright && !compare);
        let invalid=[b"ROI1".as_slice(),id.as_bytes(),&[1]].concat();
        assert_eq!(read_binding(&mut io::Cursor::new(invalid)).unwrap_err().kind(),io::ErrorKind::InvalidData);
        let mut with_origin=source;
        with_origin.extend_from_slice(&10u32.to_le_bytes());
        let mut reader=io::Cursor::new(with_origin);
        read_binding(&mut reader).unwrap().unwrap();
        // Origin remains unread; the next reader expects RVF1 magic, not metadata.
        assert_eq!(reader.position(),37);
    }
}
