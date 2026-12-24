mod extracted;
use extracted::*;
use sha2::{Digest,Sha256};
use std::{collections::HashMap,fs::{self,File},io::Read,path::{Path,PathBuf},hint::black_box};

const N:usize=512*768;
const BYTES:usize=120+N*4;
const VOCAB_BYTES:usize=995526;
#[cfg(test)]
type ErrResult<T>=Result<T,&'static str>;
fn projection_bytes()->Vec<u8>{
    let mut v=vec![0u8;BYTES];v[..8].copy_from_slice(&112u64.to_le_bytes());
    for (i,p) in v[120..].chunks_exact_mut(4).enumerate(){
        let bits=match i%29{0=>0,1=>0x80000000,2=>0x7f800000,3=>0xff800000,4=>0x7fc00100,
            _=>(i as u32).wrapping_mul(2654435761)};
        p.copy_from_slice(&bits.to_le_bytes());
    }
    v
}
fn vocab_bytes()->Vec<u8>{
    let mut out=String::new();let mut i=0;
    loop{
        let token=if i%17==0{format!("token-語-{i:06}\r\n")}else{format!("term-{i:06}\n")};
        if out.len()+token.len()>VOCAB_BYTES{break;}
        out.push_str(&token);i+=1;
    }
    out.push_str(&"x".repeat(VOCAB_BYTES-out.len()));
    out.into_bytes()
}
fn same_projection(a:&[f32],b:&[f32])->bool{
    a.len()==b.len()&&a.iter().zip(b).all(|(x,y)|x.to_bits()==y.to_bits())
}
struct Fixture{root:PathBuf,projection:PathBuf,vocab:PathBuf,projection_sha:String,vocab_sha:String}
impl Fixture{
    fn new()->Self{
        let root=std::env::temp_dir().join(format!("reflex-clip-fixture-{}-{}",std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&root).unwrap();
        let projection=root.join("projection.synthetic");let vocab=root.join("vocab.synthetic");
        let p=projection_bytes();let v=vocab_bytes();
        fs::write(&projection,&p).unwrap();fs::write(&vocab,&v).unwrap();
        Self{root,projection,vocab,projection_sha:format!("{:x}",Sha256::digest(p)),vocab_sha:format!("{:x}",Sha256::digest(v))}
    }
    fn verified(&self,p:&Path,bytes:usize,sha:&str)->File{
        let mut f=File::open(p).unwrap();
        assert_eq!(f.metadata().unwrap().len(),bytes as u64);
        verify_sha256(&mut f,bytes as u64,sha,"failure",||Ok(())).unwrap();f
    }
}
impl Drop for Fixture{fn drop(&mut self){let _=fs::remove_dir_all(&self.root);}}

type Vocab=HashMap<Box<str>,i64>;
fn combined(f:&Fixture,mode:u8)->(Vocab,Vec<f32>){
    let mut vf=f.verified(&f.vocab,VOCAB_BYTES,&f.vocab_sha);
    let mut raw=String::new();
    if mode!=2{vf.read_to_string(&mut raw).unwrap();}
    let mut pf=f.verified(&f.projection,BYTES,&f.projection_sha);
    let p=if mode==0{read_projection_before(&mut pf).unwrap()}else{read_projection(&mut pf).unwrap()};
    let v=if mode==2{read_vocab(&mut vf).unwrap()}else{raw.lines().enumerate().map(|(i,w)|(Box::<str>::from(w),i as i64)).collect()};
    (v,p)
}
#[cfg(feature="count-alloc")]
mod tracked{
    use std::{alloc::{GlobalAlloc,Layout,System},sync::atomic::{AtomicUsize,AtomicBool,Ordering::Relaxed}};
    static ON:AtomicBool=AtomicBool::new(false);static LIVE:AtomicUsize=AtomicUsize::new(0);static PEAK:AtomicUsize=AtomicUsize::new(0);static COUNT:AtomicUsize=AtomicUsize::new(0);static TOTAL:AtomicUsize=AtomicUsize::new(0);
    pub struct Alloc;
    fn add(n:usize){let now=LIVE.fetch_add(n,Relaxed)+n;if ON.load(Relaxed){PEAK.fetch_max(now,Relaxed);COUNT.fetch_add(1,Relaxed);TOTAL.fetch_add(n,Relaxed);}}
    unsafe impl GlobalAlloc for Alloc{
        unsafe fn alloc(&self,l:Layout)->*mut u8{let p=unsafe{System.alloc(l)};if !p.is_null(){add(l.size());}p}
        unsafe fn alloc_zeroed(&self,l:Layout)->*mut u8{let p=unsafe{System.alloc_zeroed(l)};if !p.is_null(){add(l.size());}p}
        unsafe fn dealloc(&self,p:*mut u8,l:Layout){LIVE.fetch_sub(l.size(),Relaxed);unsafe{System.dealloc(p,l)}}
        unsafe fn realloc(&self,p:*mut u8,l:Layout,n:usize)->*mut u8{let q=unsafe{System.realloc(p,l,n)};if !q.is_null(){LIVE.fetch_sub(l.size(),Relaxed);add(n);}q}
    }
    pub fn measure<T>(f:impl FnOnce()->T)->(T,[usize;4]){
        let base=LIVE.load(Relaxed);PEAK.store(base,Relaxed);COUNT.store(0,Relaxed);TOTAL.store(0,Relaxed);ON.store(true,Relaxed);
        let x=f();ON.store(false,Relaxed);(x,[PEAK.load(Relaxed).saturating_sub(base),LIVE.load(Relaxed).saturating_sub(base),COUNT.load(Relaxed),TOTAL.load(Relaxed)])
    }
}
#[cfg(feature="count-alloc")]
#[global_allocator]
static ALLOC:tracked::Alloc=tracked::Alloc;
#[cfg(not(feature="count-alloc"))]
fn cpu_ns()->u128{let mut ts=libc::timespec{tv_sec:0,tv_nsec:0};assert_eq!(unsafe{libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID,&mut ts)},0);(ts.tv_sec as u128)*1_000_000_000+ts.tv_nsec as u128}
fn bench<T>(before:impl Fn()->T,after:impl Fn()->T)->serde_json::Value{
    use serde_json::json;
    #[cfg(feature="count-alloc")]
    {
        let (a,x)=tracked::measure(&before);drop(black_box(a));
        let (b,y)=tracked::measure(&after);drop(black_box(b));
        let stat=|z:[usize;4]|json!({"peak_live_requested_bytes":z[0],"retained_bytes":z[1],"alloc_calls":z[2],"summed_requested_bytes":z[3]});
        json!({"before":stat(x),"after":stat(y)})
    }
    #[cfg(not(feature="count-alloc"))]
    {
        for _ in 0..3{drop(black_box(before()));drop(black_box(after()));}
        let mut aw=Vec::new();let mut bw=Vec::new();let mut ac=Vec::new();let mut bc=Vec::new();
        for r in 0..31{
            let measure=|f:&dyn Fn()->T|{
                let wall=std::time::Instant::now();let cpu=cpu_ns();drop(black_box(f()));
                ((cpu_ns()-cpu)as f64/1000.,wall.elapsed().as_nanos()as f64/1000.)
            };
            let (a,b)=if r%2==0{(measure(&before),measure(&after))}else{let b=measure(&after);(measure(&before),b)};
            ac.push(a.0);aw.push(a.1);bc.push(b.0);bw.push(b.1);
        }
        let stat=|mut a:Vec<f64>|{a.sort_by(f64::total_cmp);json!({"samples":a.len(),"p50_us":a[a.len()/2],"p95_us":a[(a.len()*95).div_ceil(100)-1],"mean_us":a.iter().sum::<f64>()/a.len()as f64})};
        json!({"cpu_before":stat(ac),"cpu_after":stat(bc),"wall_before":stat(aw),"wall_after":stat(bw),"alloc_counting_disabled":true})
    }
}
fn main(){
    let f=Fixture::new();
    let a=combined(&f,0);let b=combined(&f,1);let c=combined(&f,2);
    assert_eq!(a.0,b.0);assert_eq!(a.0,c.0);assert!(same_projection(&a.1,&b.1));assert!(same_projection(&a.1,&c.1));
    let count=a.0.len();drop(a);drop(b);drop(c);
    // Standalone projection parsing includes the actual separate verified-file
    // opening as in all arms; second read remains, SHA cost explicitly counted.
    let p=bench(||{let mut file=f.verified(&f.projection,BYTES,&f.projection_sha);read_projection_before(&mut file).unwrap()},
                ||{let mut file=f.verified(&f.projection,BYTES,&f.projection_sha);read_projection(&mut file).unwrap()});
    // Isolate parse after prior SHA verification on the same retained handle.
    use std::cell::RefCell;use std::io::{Seek,SeekFrom};
    let pa=RefCell::new(f.verified(&f.projection,BYTES,&f.projection_sha));
    let pb=RefCell::new(f.verified(&f.projection,BYTES,&f.projection_sha));
    let pure=bench(||{let mut r=pa.borrow_mut();r.seek(SeekFrom::Start(0)).unwrap();read_projection_before(&mut *r).unwrap()},
        ||{let mut r=pb.borrow_mut();r.seek(SeekFrom::Start(0)).unwrap();read_projection(&mut *r).unwrap()});
    let v=bench(||{let r=f.verified(&f.vocab,VOCAB_BYTES,&f.vocab_sha);vocab_before(r).unwrap()},
        ||{let mut r=f.verified(&f.vocab,VOCAB_BYTES,&f.vocab_sha);read_vocab(&mut r).unwrap()});
    let m1=bench(||combined(&f,0),||combined(&f,1));
    let m2=bench(||combined(&f,0),||combined(&f,2));
    println!("{}",serde_json::to_string_pretty(&serde_json::json!({"projection_bytes":BYTES,"vocab_bytes":VOCAB_BYTES,
       "generated_vocab_entries":count,"projection_bit_count":N,"same_maps_and_projection_bits":true,
       "projection_verified":p,"projection_parse":pure,"vocab_verified":v,"package_two_assets_projection_only":m1,
       "package_two_assets_both":m2,"scope":"owned synthetic asset files, no actual models/WinML; same verification and parse, excludes unchanged ONNX files"})).unwrap());
}

#[cfg(test)]
mod tests{
    use super::*;
    use std::io::{self,Seek,Cursor};
    struct Partial<'a>{data:&'a[u8],i:usize,limit:usize,interrupt:bool,fail_at:Option<usize>}
    impl Read for Partial<'_>{
        fn read(&mut self,b:&mut[u8])->io::Result<usize>{
            if self.interrupt{self.interrupt=false;return Err(io::ErrorKind::Interrupted.into());}
            if self.fail_at.is_some_and(|x|self.i>=x){return Err(io::ErrorKind::BrokenPipe.into());}
            self.interrupt=true;
            let n=b.len().min(self.limit).min(self.data.len()-self.i);
            b[..n].copy_from_slice(&self.data[self.i..self.i+n]);self.i+=n;Ok(n)
        }
    }
    fn reader(data:&[u8],limit:usize)->Partial<'_>{Partial{data,i:0,limit,interrupt:true,fail_at:None}}
    fn compare(a:ErrResult<Vec<f32>>,b:ErrResult<Vec<f32>>){
        match (a,b){(Ok(a),Ok(b))=>assert!(same_projection(&a,&b)),(Err(a),Err(b))=>assert_eq!(a,b),_=>panic!("classification differs")}
    }
    #[test]
    fn exact_projection_bits_and_short_reads(){
        let x=projection_bytes();
        for n in [1,3,7,4093,32768,65536]{
            compare(read_projection_before(&mut reader(&x,n)),read_projection(&mut reader(&x,n)));
        }
        let y=read_projection(&mut Cursor::new(&x)).unwrap();
        assert_eq!(y.len(),N);assert_eq!(y[0].to_bits(),0);assert_eq!(y[1].to_bits(),0x80000000);
        assert_eq!(y[4].to_bits(),0x7fc00100);
    }
    #[test]
    fn malformed_truncated_and_oversize_projection(){
        let mut x=projection_bytes();
        for n in [0,7,8,119,120,121,BYTES-4,BYTES-1]{
            compare(read_projection_before(&mut Cursor::new(&x[..n])),read_projection(&mut Cursor::new(&x[..n])));
            assert!(read_projection(&mut Cursor::new(&x[..n])).is_err());
        }
        x[0]=0;compare(read_projection_before(&mut Cursor::new(&x)),read_projection(&mut Cursor::new(&x)));
        x[0]=112;x.push(1);compare(read_projection_before(&mut Cursor::new(&x)),read_projection(&mut Cursor::new(&x)));
        x.extend(std::iter::repeat_n(7,65536));compare(read_projection_before(&mut Cursor::new(&x)),read_projection(&mut Cursor::new(&x)));
    }
    #[test]
    fn read_failure_and_eof_interrupt(){
        let x=projection_bytes();
        for t in [1,126,BYTES-5,BYTES]{
            let mut a=reader(&x,7);a.fail_at=Some(t);let mut b=reader(&x,7);b.fail_at=Some(t);
            compare(read_projection_before(&mut a),read_projection(&mut b));
        }
    }
    #[test]
    fn exact_vocab_line_semantics_and_utf8_errors(){
        let mut cases:Vec<Vec<u8>>=vec![b"".to_vec(),b"\n".to_vec(),b"a\r".to_vec(),b"a\r\n".to_vec(),b"a\n\n".to_vec(),
            b"\n\r\n".to_vec(),"а\r\n東京\na\na\r".as_bytes().to_vec(),b"a\na\n".to_vec(),vec![0xff],b"a\n\xff".to_vec()];
        let mut boundary=vec![b'x';32767];boundary.extend(b"\r\nother\n");cases.push(boundary);
        let mut utf=vec![b'x';32767];utf.extend("é\r\n".as_bytes());cases.push(utf);
        cases.push(vec![b'x';VOCAB_BYTES]);
        for x in cases{
            let a=vocab_before(Cursor::new(&x));let b=read_vocab(&mut reader(&x,3));assert_eq!(a,b);
        }
        assert_eq!(read_vocab(&mut Cursor::new(b"a\na\n")).unwrap()["a"],1);
    }
    #[test]
    fn verification_digest_bound_stop_and_rewind_unchanged(){
        let f=Fixture::new();let mut p=File::open(&f.projection).unwrap();
        assert!(verify_sha256(&mut p,BYTES as u64,"bad","failure",||Ok(())).is_err());
        p.rewind().unwrap();let calls=std::cell::Cell::new(0);
        let result=verify_sha256(&mut p,BYTES as u64,&f.projection_sha,"failure",||{let n=calls.get()+1;calls.set(n);if n==3{Err("cancelled")}else{Ok(())}});
        assert_eq!(result,Err("cancelled"));assert_eq!(calls.get(),3);
        p.rewind().unwrap();verify_sha256(&mut p,BYTES as u64,&f.projection_sha,"failure",||Ok(())).unwrap();
        assert_eq!(p.stream_position().unwrap(),0);
        let out=read_projection(&mut p).unwrap();assert_eq!(out.len(),N);assert_eq!(p.stream_position().unwrap(),BYTES as u64);
    }
}
