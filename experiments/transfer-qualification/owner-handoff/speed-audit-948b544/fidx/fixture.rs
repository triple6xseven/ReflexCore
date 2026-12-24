#![allow(dead_code)]
mod before { pub mod store; pub mod search; }
mod after { pub mod store; pub mod search; }
mod search_contract;
mod framed_session;
mod windows_scan;
mod source {
    pub fn validate_path(_: &std::path::Path) -> std::io::Result<()> {
        panic!("this host fixture accepts generated legacy/unbound data only")
    }
}
mod mapping {
    use std::{fs::File,io::{self,Read},sync::atomic::{AtomicU64,Ordering}};
    pub static READS: AtomicU64 = AtomicU64::new(0);
    pub static BYTES: AtomicU64 = AtomicU64::new(0);
    pub(crate) struct ReadView(Vec<u8>);
    impl ReadView {
        pub(crate) fn new(mut file:File, len:usize)->io::Result<Self> {
            let mut view=vec![0;len];
            let mut filled=0;
            while filled<len {
                let read=file.read(&mut view[filled..])?;
                if read==0{return Err(io::ErrorKind::UnexpectedEof.into())}
                READS.fetch_add(1,Ordering::Relaxed);
                BYTES.fetch_add(read as u64,Ordering::Relaxed);
                filled+=read;
            }
            Ok(Self(view))
        }
        pub(crate) fn bytes(&self)->&[u8]{&self.0}
        pub(crate) fn remap(&mut self)->io::Result<()> { panic!("host fixture does not test Windows remapping") }
    }
}
use std::{alloc::{GlobalAlloc, Layout,System}, fs::{File, self}, path::Path,
    sync::atomic::{AtomicBool,AtomicU64,Ordering}, time::{Instant,Duration}};
use serde_json::{Value,json};
use sha2::{Digest,Sha256};

struct Counting;
static ALLOCS: AtomicU64=AtomicU64::new(0);
static BYTES: AtomicU64=AtomicU64::new(0);
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self,l:Layout)->*mut u8 { ALLOCS.fetch_add(1,Ordering::Relaxed); BYTES.fetch_add(l.size() as u64,Ordering::Relaxed); System.alloc(l) }
    unsafe fn alloc_zeroed(&self,l:Layout)->*mut u8 { ALLOCS.fetch_add(1,Ordering::Relaxed); BYTES.fetch_add(l.size() as u64,Ordering::Relaxed); System.alloc_zeroed(l) }
    unsafe fn realloc(&self,p:*mut u8,l:Layout,n:usize)->*mut u8 { ALLOCS.fetch_add(1,Ordering::Relaxed); BYTES.fetch_add(n as u64,Ordering::Relaxed); System.realloc(p,l,n) }
    unsafe fn dealloc(&self,p:*mut u8,l:Layout){System.dealloc(p,l)}
}
#[global_allocator] static ALLOC:Counting=Counting;
fn put_u32(v:&mut[u8],i:usize,n:u32){v[i..i+4].copy_from_slice(&n.to_le_bytes());}
fn put_i64(v:&mut[u8],i:usize,n:i64){v[i..i+8].copy_from_slice(&n.to_le_bytes());}
fn field(arena:&mut Vec<u8>,s:&str)->u32 {
    let pos=arena.len() as u32; arena.extend((s.len() as u32).to_le_bytes());arena.extend(s.as_bytes());pos
}
fn sign(bytes:&mut[u8]){
    let mut sha=Sha256::new();sha.update(&bytes[..48]);sha.update(&bytes[80..]);bytes[48..80].copy_from_slice(&sha.finalize());
}
// Deterministic generated RCFIDX02 bytes. Opening, parsing, checksum, row order,
// projection and all search logic are the production implementations.
fn snapshot(n:usize,dirs:usize)->Vec<u8>{
    let dstart=80;let kstart=dstart+dirs*8;let rstart=kstart+n*4;let astart=rstart+n*52;
    let mut v=vec![0u8;astart];v[..8].copy_from_slice(b"RCFIDX02");put_i64(&mut v,8,7);put_i64(&mut v,16,3);
    put_u32(&mut v,24,n as u32);put_u32(&mut v,28,dirs as u32);
    let mut arena=Vec::new();let root=field(&mut arena,"C:\\Fixture");let volume=field(&mut arena,"0123456789abcdef");
    put_u32(&mut v,36,root);put_u32(&mut v,40,volume);
    for d in 0..dirs{
        let name=if d%7==0{format!("библиотека\\répertoire\\{:05}\\資料",d)}else{format!("workspace\\generated\\{:05}",d)};
        let rel=field(&mut arena,&name);let key=field(&mut arena,&windows_scan::fold(&format!("C:\\Fixture\\{name}")));
        put_u32(&mut v,dstart+d*8,rel);put_u32(&mut v,dstart+d*8+4,key);
    }
    let exts=["TXT","LOG","MD","É","", "PNG"].map(|e|field(&mut arena,e));
    let identity=field(&mut arena,"0123456789abcdef0123456789abcdef");
    let mut keys:Vec<u8>=Vec::new();
    for i in 0..n {
        // Each adjacent pair shares a folded key but has a distinct id.
        let group=i/2;
        let ext=["TXT","LOG","MD","É","", "PNG"][group%6];
        let tail=match group%4 {0=>"readme-échantillon-résumé",1=>"данные-архитектура-проверка",2=>"資料-検索-記録",_=>"build-report-generated-workspace"};
        let name=format!("{group:07}-{tail}.{ext}");
        let key=windows_scan::fold(&name);keys.extend(key.as_bytes());
        put_u32(&mut v,kstart+i*4,keys.len() as u32);
        let row=rstart+i*52;
        put_i64(&mut v,row,i as i64+1);
        put_i64(&mut v,row+8,(i%1000) as i64);
        put_i64(&mut v,row+16,(i%31) as i64-15);
        put_i64(&mut v,row+24,(i%305) as i64*1000);
        put_u32(&mut v,row+32,field(&mut arena,&name));
        put_u32(&mut v,row+36,exts[group%6]);put_u32(&mut v,row+40,identity);
        let parent=(i.wrapping_mul(151)%dirs) as u32;
        let flags=parent|((i%11==0) as u32)<<28|((i%13!=0) as u32)<<29|((i%17!=0) as u32)<<30|((i%19!=0) as u32)<<31;
        put_u32(&mut v,row+44,flags);put_u32(&mut v,row+48,(i%2) as u32);
    }
    put_u32(&mut v,32,arena.len() as u32);put_u32(&mut v,44,keys.len() as u32);v.extend(arena);v.extend(keys);sign(&mut v);v
}
fn load(path:&Path)->(before::store::Snapshot,after::store::Snapshot) {
    (before::store::Snapshot::read(File::open(path).unwrap(),false).unwrap(),after::store::Snapshot::read(File::open(path).unwrap(),false).unwrap())
}
fn query(body:Value)->search_contract::SearchPreview {
    let mut body=body;body["scope"]=7.into();body["generation"]=3.into();
    serde_json::from_value(json!({"query_id":1,"query":body})).unwrap()
}
fn scrub(mut reply:Value)->Value{
    let obj=reply.as_object_mut().unwrap();
    for key in ["elapsed_ms","page_elapsed_ms","count_elapsed_ms"]{obj.remove(key);}reply
}
fn compare(a:&before::store::Snapshot,b:&after::store::Snapshot, body:&Value){
    let cancel=AtomicBool::new(false);
    let end=Instant::now()+Duration::from_secs(30);
    let mut page_a=None;let mut page_b=None;
    let left=before::search::run(a,query(body.clone()),&cancel,end,|v|{page_a=Some(scrub(v.clone()));Ok(())}).unwrap();
    let right=after::search::run(b,query(body.clone()),&cancel,end,|v|{page_b=Some(scrub(v.clone()));Ok(())}).unwrap();
    assert_eq!(page_a,page_b,"first page: {body}");
    assert_eq!(scrub(left),scrub(right),"terminal: {body}");
}
// A separate straightforward stable/full-sort oracle over materialized rows
// checks filtering, NULL placement, ID ties, and pagination on the small panel.
fn oracle(a:&before::store::Snapshot, body:&Value)->(u64,Vec<i64>) {
    let q=query(body.clone()).query;
    let fold=windows_scan::fold;
    let name=q.name.as_deref().map(fold);
    let ext=q.extension.as_deref().map(|x|fold(x.strip_prefix('.').unwrap_or(x)));
    let path=q.path.as_deref().map(|x|fold(&x.replace('/',"\\")));
    let active=|value:Option<i64>,lo:Option<i64>,hi:Option<i64>|{
        if lo.is_none()&&hi.is_none(){true}else{value.is_some_and(|x|lo.is_none_or(|l|x>=l)&&hi.is_none_or(|h|x<=h))}
    };
    let mut matched:Vec<usize>=(0..a.len()).filter(|&i|{
        let row=a.row(i);let key=a.key(i);let parent=a.directory_key(row.parent);
        name.as_ref().is_none_or(|n| if q.exact==Some(true){key==n}else{key.contains(n)})
            && ext.as_ref().is_none_or(|x|row.extension==x)
            && path.as_ref().is_none_or(|x|parent.contains(x))
            && q.kind.as_ref().is_none_or(|x|row.is_directory==(x=="directory"))
            && active(row.size,q.min_bytes,q.max_bytes)
            && active(row.created,q.created_after_ms,q.created_before_ms)
            && active(row.modified,q.modified_after_ms,q.modified_before_ms)
    }).collect();
    let desc=q.descending.unwrap_or_default();
    let direction=|order:std::cmp::Ordering| if desc{order.reverse()}else{order};
    let compare_optional=|left:Option<i64>,right:Option<i64>|match(left,right){
        (Some(l),Some(r))=>direction(l.cmp(&r)),(None,Some(_))=>std::cmp::Ordering::Greater,
        (Some(_),None)=>std::cmp::Ordering::Less,(None,None)=>std::cmp::Ordering::Equal
    };
    matched.sort_by(|&i,&j|{
        let l=a.row(i);let r=a.row(j);
        let ord=match q.sort.as_deref().unwrap_or("name"){
            "name"=>direction(a.key(i).cmp(a.key(j))),
            "path"=>direction((a.directory_key(l.parent),a.key(i)).cmp(&(a.directory_key(r.parent),a.key(j)))),
            "size"=>compare_optional(l.size,r.size),"modified"=>compare_optional(l.modified,r.modified),
            "created"=>compare_optional(l.created,r.created),_=>unreachable!()
        };
        ord.then_with(||direction(l.id.cmp(&r.id)))
    });
    let count=matched.len() as u64;
    let (offset,limit)=q.page().unwrap();
    (count,matched.into_iter().skip(offset as usize).take(limit as usize).map(|i|a.row(i).id).collect())
}
fn oracle_check(a:&before::store::Snapshot,b:&after::store::Snapshot,body:&Value){
    let expected=oracle(a,body);
    let right=after::search::run(b,query(body.clone()),&AtomicBool::new(false),Instant::now()+Duration::from_secs(30),|_|Ok(())).unwrap();
    assert_eq!((right["total"].as_u64().unwrap(),right["rows"].as_array().unwrap().iter().map(|v|v["id"].as_i64().unwrap()).collect::<Vec<_>>()),expected,"oracle: {body}");
}
fn rejection(path:&Path, original:&[u8], edit:impl FnOnce(&mut[u8]), resign:bool){
    let mut bytes=original.to_vec();edit(&mut bytes);if resign{sign(&mut bytes)}fs::write(path,&bytes).unwrap();
    let a=before::store::Snapshot::read(File::open(path).unwrap(),false);
    let b=after::store::Snapshot::read(File::open(path).unwrap(),false);
    assert!(a.is_err()&&b.is_err());
}
fn cancellation(a:&before::store::Snapshot,b:&after::store::Snapshot){
    for pre in [true,false] {for deadline in [true,false] {
        let c=AtomicBool::new(pre);let end=if deadline{Instant::now()}else{Instant::now()+Duration::from_secs(5)};
        let body=json!({"name":"не-существует","limit":1});
        let mut pa=false;let mut pb=false;
        let left=before::search::run(a,query(body.clone()),&c,end,|_|{pa=true;c.store(true,Ordering::Relaxed);Ok(())});
        c.store(pre,Ordering::Relaxed);
        let right=after::search::run(b,query(body),&c,end,|_|{pb=true;c.store(true,Ordering::Relaxed);Ok(())});
        assert!(left.is_err()&&right.is_err());assert_eq!(pa,pb);assert_eq!(pa,!pre&&!deadline);
    }}
}
#[derive(Clone,Copy)] struct Sample { first_ms:f64,total_ms:f64,allocs:u64,bytes:u64,reads:u64,read_bytes:u64}
fn sample(f:impl FnOnce(&mut dyn FnMut(&Value)))->Sample{
    let (a,b,r,rb)=(ALLOCS.load(Ordering::Relaxed),BYTES.load(Ordering::Relaxed),mapping::READS.load(Ordering::Relaxed),mapping::BYTES.load(Ordering::Relaxed));
    let start=Instant::now();let mut first_ms=0.;
    f(&mut |v|{std::hint::black_box(v);first_ms=start.elapsed().as_secs_f64()*1000.;});
    Sample{first_ms,total_ms:start.elapsed().as_secs_f64()*1000.,allocs:ALLOCS.load(Ordering::Relaxed)-a,bytes:BYTES.load(Ordering::Relaxed)-b,
        reads:mapping::READS.load(Ordering::Relaxed)-r,read_bytes:mapping::BYTES.load(Ordering::Relaxed)-rb}
}
fn report(samples:&[Sample])->Value{
    let stat=|f:fn(&Sample)->f64|{let mut v:Vec<_>=samples.iter().map(f).collect();v.sort_by(f64::total_cmp);
        json!({"p50":v[(v.len()-1)/2],"p95":v[((v.len()*95).div_ceil(100)-1).min(v.len()-1)]})};
    json!({"first_ms":stat(|s|s.first_ms),"total_ms":stat(|s|s.total_ms),"allocations":stat(|s|s.allocs as f64),"allocated_bytes":stat(|s|s.bytes as f64),
        "snapshot_read_calls":samples.iter().map(|s|s.reads).sum::<u64>(),"snapshot_read_bytes":samples.iter().map(|s|s.read_bytes).sum::<u64>()})
}
fn bench(a:&before::store::Snapshot,b:&after::store::Snapshot, body:&Value, rounds:usize)->Value{
    let mut va=Vec::new();let mut vb=Vec::new();
    let original=||sample(|publish|{
        let result=before::search::run(a,query(body.clone()),&AtomicBool::new(false),Instant::now()+Duration::from_secs(30),|v|{publish(v);Ok(())}).unwrap();
        std::hint::black_box(result);
    });
    let candidate=||sample(|publish|{
        let result=after::search::run(b,query(body.clone()),&AtomicBool::new(false),Instant::now()+Duration::from_secs(30),|v|{publish(v);Ok(())}).unwrap();
        std::hint::black_box(result);
    });
    original();candidate();
    for i in 0..rounds {
        if i%2==0{va.push(original());vb.push(candidate())}else{vb.push(candidate());va.push(original())}
    }
    json!({"rounds":rounds,"before":report(&va),"after":report(&vb)})
}
fn main(){
    let mut args=std::env::args().skip(1);let dir=args.next().unwrap();let n=args.next().map(|x|x.parse().unwrap()).unwrap_or(1_000_000);let rounds=args.next().map(|x|x.parse().unwrap()).unwrap_or(21);
    let folder=Path::new(&dir);fs::create_dir_all(folder).unwrap();
    let small=folder.join("small.fidx");let broken=folder.join("broken.fidx");
    let bytes=snapshot(1003,23);fs::write(&small,&bytes).unwrap();
    let (a,b)=load(&small);
    let mut parity=0;
    for sort in ["name","size","modified","created","path"] {for desc in [false,true] {for offset in [0,5,998,4100] {
        for filter in [json!({}),json!({"name":"данные"}),json!({"name":"échantillon","extension":".TXT"}),json!({"name":"資料","path":"資料"}),json!({"extension":"É","kind":"file","created_after_ms":-3}),json!({"name":"0000000-readme-échantillon-résumé.TXT","exact":true}),json!({"path":"not-found"}),json!({"min_bytes":5,"max_bytes":20,"modified_before_ms":200000})] {
            let mut body=filter;body["sort"]=sort.into();body["descending"]=desc.into();body["offset"]=offset.into();body["limit"]=11.into();
            compare(&a,&b,&body);oracle_check(&a,&b,&body);parity+=1;
        }
    }}}
    cancellation(&a,&b);drop((a,b));
    let start=80+23*8+1003*4+1003*52;
    rejection(&broken,&bytes,|v|v[start+4]=0xff,true);
    rejection(&broken,&bytes,|v|v[v.len()-1]=0xff,true);
    rejection(&broken,&bytes,|v|v[start]^=1,false);
    // Signed invalid directory and extension strings must still fail validation.
    let u32_at=|v:&[u8],i:usize|u32::from_le_bytes(v[i..i+4].try_into().unwrap()) as usize;
    let dir_key=u32_at(&bytes,84);
    let ext=u32_at(&bytes,80+23*8+1003*4+36);
    rejection(&broken,&bytes,|v|v[start+dir_key+4]=0xff,true);
    rejection(&broken,&bytes,|v|v[start+ext+4]=0xff,true);
    // Signed inconsistent order and packed key bounds.
    rejection(&broken,&bytes,|v|put_u32(v,80+23*8,u32::MAX),true);
    rejection(&broken,&bytes,|v|put_i64(v,80+23*8+1003*4,0),true);
    if n==0 {
        println!("qualification: {parity} old/new and independent oracle matches; 7 corrupt rejections; 4 cancellation/deadline cases");
        return
    }
    let large=folder.join("large.fidx");let bytes=snapshot(n,8192.min(n.max(1)));
    let size=bytes.len();fs::write(&large,&bytes).unwrap();drop(bytes);
    let r=mapping::READS.load(Ordering::Relaxed);let rb=mapping::BYTES.load(Ordering::Relaxed);
    let (a,b)=load(&large);
    let loads=json!({"paired_open_reads":mapping::READS.load(Ordering::Relaxed)-r,"paired_open_bytes":mapping::BYTES.load(Ordering::Relaxed)-rb});
    let mut workloads=serde_json::Map::new();
    for (name,body) in [
        ("substring_missing",json!({"name":"not-present","limit":50})),
        ("unicode_substring",json!({"name":"архитектура","limit":50})),
        ("combined_path_extension",json!({"name":"資料","path":"資料","extension":"MD","limit":50})),
        ("extension_only",json!({"extension":"É","limit":50})),
        ("deep_path",json!({"sort":"path","offset":500000,"limit":100})),
        ("deep_size_control",json!({"sort":"size","offset":500000,"limit":100})),
        ("exact_control",json!({"name":"0000000-readme-échantillon-résumé.TXT","exact":true})),
    ]{
        compare(&a,&b,&body);parity+=1;
        let result=bench(&a,&b,&body,rounds);eprintln!("{name}: {}",result);
        workloads.insert(name.to_owned(),result);
    }
    let report=json!({"rows":n,"snapshot_bytes":size,"parity_queries":parity,"independent_oracle_queries":320,"corrupt_rejections":7,"cancellation_deadline_cases":4,"opens":loads,"workloads":workloads});
    fs::write(folder.join("result.json"),serde_json::to_string_pretty(&report).unwrap()).unwrap();
    println!("{report}");
}
