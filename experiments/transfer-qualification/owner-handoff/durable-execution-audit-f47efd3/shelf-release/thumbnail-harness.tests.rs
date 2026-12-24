#[cfg(test)]
mod fixture {
    use super::*;
    use std::{fs,path::PathBuf,sync::atomic::{AtomicUsize,Ordering}};
    static UNIQUE:AtomicUsize=AtomicUsize::new(0);
    struct Scratch(PathBuf);
    impl Scratch {fn new()->Self{let p=std::env::temp_dir().join(format!("rc-thumb-owned-{}-{}",std::process::id(),UNIQUE.fetch_add(1,Ordering::Relaxed)));fs::create_dir(&p).unwrap();Self(p)}}
    impl Drop for Scratch{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
    fn fixture_png(color:png::ColorType,pixels:&[u8])->Vec<u8>{
        let mut bytes=Vec::new();{
            let mut enc=png::Encoder::new(&mut bytes,2,1);enc.set_color(color);enc.set_depth(png::BitDepth::Eight);
            let mut w=enc.write_header().unwrap();w.write_image_data(pixels).unwrap();w.finish().unwrap();
        }bytes
    }
    fn digest(bytes:&[u8])->String{format!("{:x}",Sha256::digest(bytes))}
    fn fresh(path:&Path,bytes:&[u8])->Checked<serde_json::Value>{
        let mut f=File::open(path).unwrap();let stamp=Stamp::capture(&f).unwrap();
        frame(path,&stamp,&digest(bytes),&mut f,(224,160))
    }
    #[test]
    fn real_png_preview_pixels_and_original_bytes_preserved(){
        let root=Scratch::new();let path=root.0.join("source.png");
        let bytes=fixture_png(png::ColorType::Rgba,&[10,20,30,255,255,0,50,128]);fs::write(&path,&bytes).unwrap();
        let v=fresh(&path,&bytes).unwrap();assert_eq!(v["status"],"preview");assert_eq!((v["width"].as_u64(),v["height"].as_u64()),(Some(2),Some(1)));
        assert_eq!(STANDARD.decode(v["pbgra"].as_str().unwrap()).unwrap(),[30,20,10,255,25,0,128,128]);
        assert_eq!(fs::read(path).unwrap(),bytes);
    }
    #[test]
    fn same_byte_replacement_refused_even_when_digest_equal(){
        let root=Scratch::new();let path=root.0.join("source.png");let bytes=fixture_png(png::ColorType::Rgb,&[9,8,7,6,5,4]);fs::write(&path,&bytes).unwrap();
        let original=File::open(&path).unwrap();let stamp=Stamp::capture(&original).unwrap();
        fs::rename(&path,root.0.join("original.png")).unwrap();fs::write(&path,&bytes).unwrap();
        let mut replacement=File::open(&path).unwrap();assert_ne!(Stamp::capture(&replacement).unwrap().id,stamp.id);
        assert_eq!(frame(&path,&stamp,&digest(&bytes),&mut replacement,(224,160)),Err(UNAVAILABLE));
        assert_eq!(fs::read(&path).unwrap(),bytes);assert_eq!(fs::read(root.0.join("original.png")).unwrap(),bytes);
    }
    #[test]
    fn content_mismatch_with_current_stamp_is_refused_before_decode(){
        let root=Scratch::new();let path=root.0.join("source.png");let bytes=fixture_png(png::ColorType::Rgb,&[9,8,7,6,5,4]);fs::write(&path,&bytes).unwrap();
        let mut other=bytes.clone();other[20]^=1;fs::write(&path,&other).unwrap();
        let mut f=File::open(&path).unwrap();let stamp=Stamp::capture(&f).unwrap();
        assert_eq!(frame(&path,&stamp,&digest(&bytes),&mut f,(224,160)),Err(UNAVAILABLE));assert_eq!(fs::read(path).unwrap(),other);
    }
    #[test]
    fn authenticated_but_truncated_or_extended_png_never_becomes_preview(){
        let root=Scratch::new();let path=root.0.join("source.png");let bytes=fixture_png(png::ColorType::Rgb,&[9,8,7,6,5,4]);
        for malformed in [bytes[..bytes.len()-3].to_vec(),[bytes.clone(),vec![1,2,3]].concat()]{fs::write(&path,&malformed).unwrap();assert_eq!(fresh(&path,&malformed),Err(UNSUPPORTED));assert_eq!(fs::read(&path).unwrap(),malformed);}
    }
    #[test]
    fn grayscale_alpha_expands_before_premultiplication(){
        let root=Scratch::new();let path=root.0.join("source.png");let bytes=fixture_png(png::ColorType::GrayscaleAlpha,&[100,128,222,0]);fs::write(&path,&bytes).unwrap();
        let v=fresh(&path,&bytes).unwrap();assert_eq!(STANDARD.decode(v["pbgra"].as_str().unwrap()).unwrap(),[50,50,50,128,0,0,0,0]);
        assert_eq!(fs::read(path).unwrap(),bytes);
    }
}
