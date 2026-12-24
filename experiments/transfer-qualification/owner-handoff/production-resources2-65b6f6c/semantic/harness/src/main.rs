mod registry;
mod before;
mod after;
pub(crate) use registry::{Operation,Skill,SKILLS};
use serde_json::{json,Value};
use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicBool,AtomicIsize,AtomicUsize,Ordering::Relaxed};
use std::time::Instant;

struct Counter;
static TRACK:AtomicBool=AtomicBool::new(false);
static CALLS:AtomicUsize=AtomicUsize::new(0);
static BYTES:AtomicUsize=AtomicUsize::new(0);
static LIVE:AtomicIsize=AtomicIsize::new(0);
static PEAK:AtomicIsize=AtomicIsize::new(0);
fn increase(n:usize,old:usize){CALLS.fetch_add(1,Relaxed);BYTES.fetch_add(n,Relaxed);let d=n as isize-old as isize;let live=LIVE.fetch_add(d,Relaxed)+d;PEAK.fetch_max(live,Relaxed);}
unsafe impl GlobalAlloc for Counter{
    unsafe fn alloc(&self,l:Layout)->*mut u8{let p=System.alloc(l);if !p.is_null()&&TRACK.load(Relaxed){increase(l.size(),0)}p}
    unsafe fn alloc_zeroed(&self,l:Layout)->*mut u8{let p=System.alloc_zeroed(l);if !p.is_null()&&TRACK.load(Relaxed){increase(l.size(),0)}p}
    unsafe fn dealloc(&self,p:*mut u8,l:Layout){if TRACK.load(Relaxed){LIVE.fetch_sub(l.size() as isize,Relaxed);}System.dealloc(p,l)}
    unsafe fn realloc(&self,p:*mut u8,l:Layout,n:usize)->*mut u8{let p=System.realloc(p,l,n);if !p.is_null()&&TRACK.load(Relaxed){increase(n,l.size())}p}
}
#[global_allocator]static A:Counter=Counter;
fn memory<T>(f:impl FnOnce()->T)->(T,Value){CALLS.store(0,Relaxed);BYTES.store(0,Relaxed);LIVE.store(0,Relaxed);PEAK.store(0,Relaxed);TRACK.store(true,Relaxed);let out=f();TRACK.store(false,Relaxed);(out,json!({"allocation_calls":CALLS.load(Relaxed),"allocated_bytes":BYTES.load(Relaxed),"peak_live_bytes":PEAK.load(Relaxed),"live_at_return_bytes":LIVE.load(Relaxed)}))}
fn cpu_ns()->f64{let mut t=libc::timespec{tv_sec:0,tv_nsec:0};assert_eq!(unsafe{libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID,&mut t)},0);t.tv_sec as f64*1e9+t.tv_nsec as f64}
fn identity(s:Option<&Skill>)->Option<Value>{s.map(|s|serde_json::to_value(s).unwrap())}
fn exact(phrase:&str)->Option<Operation>{
    assert_eq!(before::normalized_output(phrase),after::normalized_output(phrase),"normalization {phrase:?}");
    let a=before::resolve(phrase);let b=after::resolve(phrase);
    assert_eq!(identity(a),identity(b),"registry identity {phrase:?}");
    a.map(|s|s.operation)
}
#[cfg(not(feature="duplicate"))]
#[test]
fn exhaustive_registered_aliases_frames_and_unicode_spacing() {
    let a=before::phrases();let b=after::phrases();assert_eq!(a,b);
    println!("registered phrase variants: {}",a.len());
    for (op,p) in a {
        for v in [p.clone(),p.to_uppercase(),format!("  {}  ",p.replace(" ","   ")),format!("\u{2003}{}\u{00a0}",p.replace(" ","\u{2002}\u{2003}"))] {
            assert_eq!(exact(&v),Some(op),"{v:?}");
        }
        assert_eq!(exact(&format!("{p} and open it")),None);
    }
}
#[cfg(not(feature="duplicate"))]
#[test]
fn no_new_authority_from_clauses_paths_or_negative_examples() {
    let old=before::negatives();assert_eq!(old,after::negatives());
    for p in old {assert_eq!(exact(p),None,"{p:?}");}
    for p in [
        "Don't show empty files", "Удали одинаковые файлы", "Покажи не пустые файлы",
        "Find largest files except doc.txt", "Find empty files and send a report",
        "Find file \"empty files\"", "List\u{202e} empty files", "show\nempty files",
        "Find empty files under C:\\", "Сгруппируй пустые файлы",
        "Preview this WebP as PNG and open it", "Convert C:/sample.webp to PNG",
        "Не преобразуй этот WebP в PNG", "Переведи выбранный WebP из Shelf в PNG без подтверждения",
        "group largest files", "show empty files??", "find empty files!.", "show empty files in this folder here",
        "show largest files /etc/", "find empty files please", "preview this webp to png for all",
        "show \u{200b}empty files", "show empty\u{2060} files",
    ] {assert_eq!(exact(p),None,"{p:?}");}
    assert_eq!(exact("group duplicates"),Some(Operation::FindDuplicateContent));
}
#[cfg(not(feature="duplicate"))]
#[test]
fn exact_length_and_control_checks_before_trimming() {
    for p in ["show empty files","покажи пустые файлы","preview this shelf webp as png",""]{
        let at=format!("{p}{}"," ".repeat(768-p.len()));
        let over=format!("{at} ");
        assert_eq!(exact(&at),exact(p));assert_eq!(exact(&over),None);
    }
    for i in 0..=0x10ffff {
        let Some(c)=char::from_u32(i) else{continue};
        if c.is_control() {
            assert_eq!(exact(&format!("find{c}empty files")),None);
            assert_eq!(exact(&format!("{c}find empty files")),None);
        } else if c.is_whitespace() {
            assert_eq!(exact(&format!("find{c}empty{c}files")),Some(Operation::FindEmpty));
        }
    }
}
#[cfg(not(feature="duplicate"))]
#[test]
fn exact_unicode_context_and_arbitrary_inputs() {
    for p in ["ΟΣ","ΟΣ ΟΣ","\u{0130}Σß","аБё Ё","Σ\u{0301}","A\u{00a0}Σ\u{2003}Z","ΣΣ\u{0345}a","  SUS   Σ  ","", "  ", "🙂 \u{2003} \u{2028} Z", "ᾈ İ K ẞ"] {exact(p);}
    let mut state=0x65b6f6cc73829d8c_u64;
    let mut next=||{state=state.wrapping_mul(6364136223846793005).wrapping_add(1);state>>32};
    let alphabet=[' ',' ',' ', 'A','a','\u{2028}','\u{2003}','\u{00a0}','\u{0130}','Σ','Ο','\u{0345}','ё','Ё','β','ß','а','\n','\0','\u{202e}','.', '?','!'];
    for _ in 0..50000 {
        let n=(next()%50)as usize;let mut s=String::new();
        for _ in 0..n {let q=next();if q%4==0 {if let Some(ch)=char::from_u32((next()%0x110000)as u32){s.push(ch)}} else {s.push(alphabet[(q as usize)%alphabet.len()])}}
        exact(&s);
    }
}
#[cfg(not(feature="duplicate"))]
#[test]
fn catalog_description_and_capability_metadata_unchanged() {
    assert_eq!(SKILLS.len(),12);
    for s in SKILLS {
        assert_eq!(before::describe(s),after::describe(s));
    }
    for p in ["show empty files","show largest file","find duplicate files","preview selected webp as png"] {
        let a=before::resolve(p).unwrap();let b=after::resolve(p).unwrap();
        assert_eq!(serde_json::to_vec(a).unwrap(),serde_json::to_vec(b).unwrap());
    }
}
#[cfg(feature="duplicate")]
#[test]
fn duplicate_match_rejected_not_first_wins() {
    assert_eq!(SKILLS.len(),13);
    for p in ["show empty files","ПОКАЖИ ПУСТЫЕ ФАЙЛЫ","  Find   empty files   here.  ","Find\u{2003}empty files"] {assert_eq!(exact(p),None);}
    assert_eq!(exact("find duplicate files"),Some(Operation::FindDuplicateContent));
}
#[cfg(not(feature="duplicate"))]
fn groups()->Vec<(&'static str,Vec<String>)>{
    let lower=["find empty files","show the largest file here.","group exact duplicates","preview this shelf webp as png","convert the selected webp to png","list duplicate contents","which files are the largest?","show empty files in this folder"];
    let ru=["найди пустые файлы","покажи самый крупный файл","сгруппируй дубликаты","покажи превью этого webp в png","подготовь png из выбранного webp","какой файл самый большой?","найди файлы размером 0 байт","перечисли точные дубликаты"];
    let v=|p:&[&str]|p.iter().map(|s|s.to_string()).collect::<Vec<_>>();
    vec![
        ("ascii_canonical",v(&lower)),
        ("ascii_upper",lower.iter().map(|s|s.to_ascii_uppercase()).collect()),
        ("ascii_spacing",lower.iter().map(|s|format!("   {}  ",s.replace(" ","    "))).collect()),
        ("russian_canonical",v(&ru)),
        ("russian_upper",ru.iter().map(|s|s.to_uppercase()).collect()),
        ("unicode_spacing",ru.iter().map(|s|format!("\u{2003}{}\u{00a0}",s.replace(" ","\u{2002} "))).collect()),
        ("negative",v(&["find empty files under C:\\","don't show empty files","show empty files and send report","list file \"empty files\"","покажи не пустые файлы","show empty files??","group largest files","convert C:/file.webp to png"])),
        ("guard_or_bound",vec!["find\nempty files".into(),"find\u{0085}empty files".into()," ".repeat(769),format!("{}find empty files"," ".repeat(768-"find empty files".len())),format!("{}покажи пустые файлы"," ".repeat(768-"покажи пустые файлы".len()))]),
    ]
}
fn stat(mut values:Vec<f64>)->Value {let raw=values.clone();values.sort_by(|x,y|x.total_cmp(y));let n=values.len();let median=(values[(n-1)/2]+values[n/2])/2.;json!({"samples_ns_per_request":raw,"p50_ns":median,"p95_ns":values[(0.95*n as f64).ceil()as usize-1],"min_ns":values[0],"max_ns":values[n-1]})}
#[cfg(not(feature="duplicate"))]
fn bench(){
    let mut results=Vec::new();
    let calls=4096_usize;
    for (label,phrases) in groups(){
        for p in &phrases{exact(p);}
        let functions:[fn(&str)->Option<&'static Skill>;2]=[before::resolve,after::resolve];
        let run=|arm:usize| {
            let f=black_box(functions[arm]);let mut matched=0;
            for i in 0..calls{let v=black_box(f(black_box(phrases[i%phrases.len()].as_str())));matched+=usize::from(v.is_some());}
            black_box(matched)
        };
        let expected=run(0);assert_eq!(run(1),expected);
        for _ in 0..5{assert_eq!(run(0),expected);assert_eq!(run(1),expected);}
        let mut wall=[Vec::new(),Vec::new()];let mut cpu=[Vec::new(),Vec::new()];
        for i in 0..40 {
            for j in if i%2==0{[0,1]}else{[1,0]} {
                let c=cpu_ns();let t=Instant::now();let x=run(j);let w=t.elapsed().as_nanos()as f64;let c2=cpu_ns();
                assert_eq!(x,expected);wall[j].push(w/calls as f64);cpu[j].push((c2-c)/calls as f64);
            }
        }
        let (x,m0)=memory(||run(0));assert_eq!(x,expected);
        let (x,m1)=memory(||run(1));assert_eq!(x,expected);
        results.push(json!({"category":label,"calls_per_sample":calls,"matched_per_sample":expected,
                         "before":{"wall":stat(wall[0].clone()),"cpu":stat(cpu[0].clone()),"alloc":m0},
                         "after":{"wall":stat(wall[1].clone()),"cpu":stat(cpu[1].clone()),"alloc":m1}}));
    }
    println!("{}",serde_json::to_string_pretty(&json!({"benchmark":"release, same exact resolver metadata, 5 warmup and 40 AB/BA batches per arm; peak/alloc separate","results":results})).unwrap());
}
#[cfg(not(feature="duplicate"))]
fn main(){bench()}
#[cfg(feature="duplicate")]
fn main(){}
