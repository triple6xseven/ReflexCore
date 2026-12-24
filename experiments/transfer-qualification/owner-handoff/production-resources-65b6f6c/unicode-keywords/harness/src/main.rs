// Exact modules copied from pinned source and proposed owner patch.
mod before;
mod after;
use std::alloc::{GlobalAlloc, Layout, System};
use std::fs::{self, OpenOptions};
use std::hint::black_box;
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool,AtomicUsize,Ordering};
use std::time::Instant;
use serde_json::{json,Value};
use sha2::{Digest,Sha256};

struct Counting;
static ACTIVE:AtomicBool=AtomicBool::new(false);
static CALLS:AtomicUsize=AtomicUsize::new(0);
static BYTES:AtomicUsize=AtomicUsize::new(0);
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self,l:Layout)->*mut u8 {
        if ACTIVE.load(Ordering::Relaxed) { CALLS.fetch_add(1,Ordering::Relaxed); BYTES.fetch_add(l.size(),Ordering::Relaxed); }
        System.alloc(l)
    }
    unsafe fn dealloc(&self,p:*mut u8,l:Layout) { System.dealloc(p,l) }
    unsafe fn realloc(&self,p:*mut u8,l:Layout,n:usize)->*mut u8 {
        if ACTIVE.load(Ordering::Relaxed) { CALLS.fetch_add(1,Ordering::Relaxed); BYTES.fetch_add(n,Ordering::Relaxed); }
        System.realloc(p,l,n)
    }
}
#[global_allocator] static ALLOC:Counting=Counting;

fn previous(data:&[u8], q:&[String])->io::Result<Vec<u8>> {
    before::summarize(data,before::normalize(q)?).map(|s|serde_json::to_vec(&s).unwrap())
}
fn current(data:&[u8], q:&[String])->io::Result<Vec<u8>> {
    after::summarize(data,after::normalize(q)?).map(|s|serde_json::to_vec(&s).unwrap())
}
fn equal(a:io::Result<Vec<u8>>,b:io::Result<Vec<u8>>) {
    match (a,b) {
        (Ok(a),Ok(b))=>assert_eq!(a,b),
        (Err(a),Err(b))=>assert_eq!((a.kind(),a.to_string()),(b.kind(),b.to_string())),
        x=>panic!("parity mismatch {x:?}"),
    }
}
fn fill(pattern:&[u8])->Vec<u8> {
    let n=before::MAX_FILE_BYTES as usize;
    let mut out=pattern.repeat(n/pattern.len());out.resize(n,b' ');out
}
fn stats(t:&mut [u128])->Value {
    t.sort_unstable();let n=t.len();
    json!({"samples":n,"p50_us":((t[n/2-1]+t[n/2]) as f64/2.)/1000.,"p95_us":t[(n*95).div_ceil(100)-1] as f64/1000.})
}
fn allocs(f:impl FnOnce())->Value {
    CALLS.store(0,Ordering::Relaxed);BYTES.store(0,Ordering::Relaxed);
    ACTIVE.store(true,Ordering::Relaxed);f();ACTIVE.store(false,Ordering::Relaxed);
    json!({"calls":CALLS.load(Ordering::Relaxed),"bytes":BYTES.load(Ordering::Relaxed)})
}
fn benchmark(bytes:&[u8],terms:&[String])->Value {
    let q1=before::normalize(terms).unwrap();let q2=after::normalize(terms).unwrap();
    // Clone normalized term counts like real content::query and count the
    // immutable evidence+hash computation. Exclude serialization and file IO.
    let mut t=[Vec::new(),Vec::new()];
    let a=||{let _=black_box(before::summarize(black_box(bytes),black_box(q1.clone())));};
    let b=||{let _=black_box(after::summarize(black_box(bytes),black_box(q2.clone())));};
    for i in 0..400 {
        for j in [i%2,(i+1)%2] {
            let start=Instant::now();
            if j==0 {a()} else {b()}
            t[j].push(start.elapsed().as_nanos());
        }
    }
    json!({"before":stats(&mut t[0]),"after":stats(&mut t[1]),
           "alloc_before":allocs(a),"alloc_after":allocs(b)})
}
fn physical_fixture(root:&Path,name:&str,bytes:&[u8],terms:&[String])->Value {
    let path=root.join(format!("{name}.txt"));
    let mut f=OpenOptions::new().create_new(true).write(true).open(&path).unwrap();
    f.write_all(bytes).unwrap();f.sync_all().unwrap();drop(f);
    let a=fs::read(&path).unwrap();let b=fs::read(&path).unwrap();
    assert_eq!(&a,bytes);assert_eq!(&b,bytes);
    let pa=previous(&a,terms);let pb=current(&b,terms);
    let expected_hash=format!("{:x}",Sha256::digest(bytes));
    if let Ok(ref value)=pa {
        let parsed:Value=serde_json::from_slice(value).unwrap();
        assert_eq!(parsed["sha256"],expected_hash);
    }
    equal(pa,pb);
    assert_eq!(fs::read(&path).unwrap(),bytes);
    benchmark(&a,terms)
}
fn main() {
    let root=std::env::args().nth(1).expect("owned new root");
    let root=Path::new(&root);
    let terms=vec!["log".into(),"data".into(),"A".into(),"K".into(),"42".into(),"ΟΣ".into(),"карта".into()];
    assert_eq!(before::MAX_FILES,after::MAX_FILES);assert_eq!(before::MAX_FILE_BYTES,after::MAX_FILE_BYTES);
    let mut exhaustive=0;
    for a in 0u8..=127 {for b in 0u8..=127 {
        let bytes=[b'L',a,b,b' ',b'K',b'\n'];
        equal(previous(&bytes,&terms),current(&bytes,&terms));exhaustive+=1;
    }}
    let mut rng=0x40E2C20261224_u64;
    let mut random=0;
    for i in 0..4096 {
        let mut bytes=Vec::new();
        const TOKENS:[&str;15]=["LOG ","data","Καλημέρα","ΟΣ","ος","K","КАРТА","карта","a","42",".","\r\n","\t","\u{7f}","\u{85}"];
        for _ in 0..(i%127)+1 {
            rng^=rng<<13;rng^=rng>>7;rng^=rng<<17;
            if i%2==0 {bytes.push((rng%256) as u8)}
            else {bytes.extend(TOKENS[(rng as usize)%TOKENS.len()].as_bytes())}
        }
        equal(previous(&bytes,&terms),current(&bytes,&terms));random+=1;
    }
    // Same benchmark fixtures independently opened and read from actual owned files.
    let mut invalid=fill(b"LOG data ");invalid[before::MAX_FILE_BYTES as usize-1]=0x7f;
    let mut unique=String::new();
    for i in 0..8000 { unique.push_str(&format!("к{:04x}а ",i)); }
    let mut end=before::MAX_FILE_BYTES as usize;
    while !unique.is_char_boundary(end) {end-=1;}
    unique.truncate(end);
    let mut unique=unique.into_bytes();unique.resize(before::MAX_FILE_BYTES as usize,b' ');
    let mut shifted=String::new();
    for i in 0..3500 { shifted.push_str(&format!("к{i:04x}а ")); }
    while shifted.len()+40 < before::MAX_FILE_BYTES as usize { shifted.push_str("ΟΣ карта ΚΟΣ ОК K "); }
    let mut shifted=shifted.into_bytes();shifted.resize(before::MAX_FILE_BYTES as usize,b' ');
    let files=[
        ("ascii_norm",fill(b"log data catalog logfile k 42 a hello world\n")),
        ("ascii_caps",fill(b"LOG DATA CATALOG LogFile K 42 A HELLO WORLD\r\n")),
        ("ascii_dense",fill(b"a K 0 A k 42\t")),
        ("ascii_long",fill(b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ00123456789 ")),
        ("ascii_punctuation",fill(b"----------......:::::::......\n")),
        ("mixed",fill("log LOG catalog ΟΣ ος ΚΟΣ КАРТА карта K data 42 a\n".as_bytes())),
        ("unicode",fill("καλημέρα ΟΣ ος КАРТА карта K ß ﬃ\n".as_bytes())),
        ("unicode_unique",unique),
        ("unicode_shifted",shifted),
        ("bad_control",invalid),
    ];
    let mut rows=serde_json::Map::new();
    for (name,bytes) in &files { rows.insert((*name).to_string(),physical_fixture(root,name,bytes,&terms)); }
    println!("{}",serde_json::to_string_pretty(&json!({"exhaustive_ascii_pairs":exhaustive,"random_byte_unicode":random,
        "physical_files":files.len(),"physical_bytes_per_arm":files.len()*before::MAX_FILE_BYTES as usize,
        "source_fixture_size":before::MAX_FILE_BYTES,"bench":rows})).unwrap());
}
