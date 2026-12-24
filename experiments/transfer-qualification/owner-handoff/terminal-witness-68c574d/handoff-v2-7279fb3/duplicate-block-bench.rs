use std::{alloc::{GlobalAlloc, Layout,System}, sync::atomic::{AtomicUsize,Ordering::Relaxed}, fs::{self,File},cell::Cell,collections::BTreeMap,error::Error,path::Path,io::{self,Read},time::Instant};
static LIVE:AtomicUsize=AtomicUsize::new(0); static PEAK:AtomicUsize=AtomicUsize::new(0); static ALLOCS:AtomicUsize=AtomicUsize::new(0);
struct Count; #[global_allocator] static A:Count=Count;
unsafe impl GlobalAlloc for Count{
 unsafe fn alloc(&self,l:Layout)->*mut u8{let p=System.alloc(l);if !p.is_null(){let n=LIVE.fetch_add(l.size(),Relaxed)+l.size();PEAK.fetch_max(n,Relaxed);ALLOCS.fetch_add(1,Relaxed);}p}
 unsafe fn dealloc(&self,p:*mut u8,l:Layout){LIVE.fetch_sub(l.size(),Relaxed);System.dealloc(p,l)}
 unsafe fn realloc(&self,p:*mut u8,l:Layout,n:usize)->*mut u8{let q=System.realloc(p,l,n);if !q.is_null(){let old=LIVE.fetch_sub(l.size(),Relaxed)-l.size(); LIVE.fetch_add(n,Relaxed);PEAK.fetch_max(old+n,Relaxed);ALLOCS.fetch_add(1,Relaxed);}q}
}
struct Candidate{name:String,bytes:u64}
const MAX_INPUT_BYTES:u64=1024*1024;
type AgentResult<T>=Result<T,Box<dyn Error>>;
fn bounded(file: File, limit: u64) -> io::Result<Vec<u8>> {
    let mut b = Vec::new();
    file.take(limit + 1).read_to_end(&mut b)?;
    if b.len() as u64 > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(b)
}
fn old(
    files: &[Candidate],
    pins: &[File],
    cancelled: &impl Fn() -> bool,
) -> AgentResult<Vec<Vec<String>>> {
    let mut sizes: BTreeMap<u64, Vec<usize>> = BTreeMap::new();
    for (i, file) in files.iter().enumerate() {
        if file.bytes > 0 {
            sizes.entry(file.bytes).or_default().push(i);
        }
    }
    let mut found = Vec::new();
    for (size, indices) in sizes.into_iter().filter(|(_, group)| group.len() > 1) {
        if size > MAX_INPUT_BYTES {
            return Err("equal-size candidates exceed the one MiB comparison limit".into());
        }
        let mut contents: BTreeMap<Vec<u8>, Vec<String>> = BTreeMap::new();
        for index in indices {
            if cancelled() {
                return Err("folder inspection stopped".into());
            }
            let bytes = bounded(pins[index].try_clone()?, size)?;
            if bytes.len() as u64 != size {
                return Err("file changed before content comparison".into());
            }
            contents
                .entry(bytes)
                .or_default()
                .push(files[index].name.clone());
        }
        found.extend(contents.into_values().filter(|group| group.len() > 1));
    }
    found.sort();
    Ok(found)
}
fn new(
    files: &[Candidate],
    pins: &[File],
    cancelled: &impl Fn() -> bool,
) -> AgentResult<Vec<Vec<String>>> {
    let mut sizes: BTreeMap<u64, Vec<usize>> = BTreeMap::new();
    for (i, file) in files.iter().enumerate() {
        if file.bytes > 0 {
            sizes.entry(file.bytes).or_default().push(i);
        }
    }
    let mut found = Vec::new();
    for (size, indices) in sizes.into_iter().filter(|(_, group)| group.len() > 1) {
        if size > MAX_INPUT_BYTES {
            return Err("equal-size candidates exceed the one MiB comparison limit".into());
        }
        // Refine equality classes by exact byte blocks. Even after a file's
        // class becomes unique, consume it to EOF: late IO/size errors matter.
        const BLOCK: usize = 32 * 1024;
        let width = BLOCK.min(size as usize);
        let n = indices.len();
        let mut blocks = vec![0u8; width * n];
        let mut classes = vec![0usize; n];
        let mut next = vec![0usize; n];
        let mut order: Vec<usize> = (0..n).collect();
        // Source checked Stop once per whole file. Poll before a read would
        // cross that same byte budget, not once per block per file.
        let mut until_check = 0usize;
        let mut remaining = size as usize;
        while remaining != 0 {
            let count = width.min(remaining);
            for (slot, &index) in indices.iter().enumerate() {
                if until_check < count {
                    if cancelled() { return Err("folder inspection stopped".into()); }
                    until_check = size as usize;
                }
                until_check -= count;
                let mut file = &pins[index];
                let block = &mut blocks[slot * width..slot * width + count];
                if let Err(e) = file.read_exact(block) {
                    if e.kind() == io::ErrorKind::UnexpectedEof {
                        return Err("file changed before content comparison".into());
                    }
                    return Err(e.into());
                }
            }
            let key = |slot: usize| (classes[slot], &blocks[slot * width..slot * width + count]);
            order.sort_unstable_by(|&a, &b| key(a).cmp(&key(b)));
            let mut class = 0;
            next[order[0]] = class;
            for pair in order.windows(2) {
                if key(pair[0]) != key(pair[1]) { class += 1; }
                next[pair[1]] = class;
            }
            std::mem::swap(&mut classes, &mut next);
            remaining -= count;
        }
        if cancelled() { return Err("folder inspection stopped".into()); }
        next.fill(0);
        for &class in &classes { next[class] += 1; }
        let mut groups = vec![Vec::new(); n];
        for (slot, &index) in indices.iter().enumerate() {
            let mut file = &pins[index];
            let mut extra = [0u8; 1];
            loop {
                match file.read(&mut extra) {
                    Ok(0) => break,
                    Ok(_) => return Err(io::Error::from(io::ErrorKind::InvalidData).into()),
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) => return Err(e.into()),
                }
            }
            if next[classes[slot]] > 1 {
                groups[classes[slot]].push(files[index].name.clone());
            }
        }
        found.extend(groups.into_iter().filter(|group| group.len() > 1));
    }
    found.sort();
    Ok(found)
}
fn physical(root:&Path,payloads:&[Vec<u8>],lens:Option<&[u64]>,mode:bool,cancel_at:Option<usize>)->(Result<Vec<Vec<String>>,String>,usize,usize,u128,usize){
 let files: Vec<_>=payloads.iter().enumerate().map(|(i,d)|Candidate{name:format!("file{i:02}"),bytes:lens.map_or(d.len() as u64,|l|l[i])}).collect();
 let pins:Vec<_>=files.iter().map(|f|File::open(root.join(&f.name)).unwrap()).collect();
 let calls=Cell::new(0);let cancel=||{let k=calls.get()+1;calls.set(k);cancel_at==Some(k)};
 let start=LIVE.load(Relaxed);PEAK.store(start,Relaxed);let a=ALLOCS.load(Relaxed);
 let now=Instant::now();let value=(if mode {new} else {old})(&files,&pins,&cancel).map_err(|e|e.to_string());let elapsed=now.elapsed().as_nanos();
 (value,PEAK.load(Relaxed)-start,ALLOCS.load(Relaxed)-a,elapsed,calls.get())
}
fn make(root:&Path,ds:&[Vec<u8>]){for(i,d)in ds.iter().enumerate(){fs::write(root.join(format!("file{i:02}")),d).unwrap();}}
fn oracle(root:&Path,n:usize)->Vec<Vec<String>>{let mut map=BTreeMap::<Vec<u8>,Vec<String>>::new();for i in 0..n{let name=format!("file{i:02}");let b=fs::read(root.join(&name)).unwrap();if !b.is_empty(){map.entry(b).or_default().push(name);}}let mut g:Vec<_>=map.into_values().filter(|v|v.len()>1).collect();g.sort();g}
fn main(){
 let root=std::env::temp_dir().join(format!("cost38files-{}",std::process::id()));fs::create_dir(&root).unwrap();let m=MAX_INPUT_BYTES as usize;let mut cases=0;
 for size in [0,1,7,32767,32768,32769,65535,65536,65537,m] {for n in [2,3,7,16] {for mode in 0..3{
 let ds:Vec<Vec<u8>>=(0..n).map(|i|{let mut d=vec![42u8;size];if size>0{let pos=if mode==0{0}else{size-1};d[pos]=if mode==2{(i%3)as u8}else{i as u8};}d}).collect();make(&root,&ds);let want=oracle(&root,n);
 for f in [false,true] {let (r,..)=physical(&root,&ds,None,f,None);assert_eq!(r.unwrap(),want);}
 cases+=1;
 }}}
 println!("matched_fixture_cases {cases}");
 for(name,n,mode)in [("pair_unique",2,0),("pair_equal",2,1),("sixteen_unique_early",16,0),("sixteen_unique_late",16,2),("sixteen_equal",16,1),("sixteen_four_sets",16,3)]{
 let ds:Vec<_>=(0..n).map(|i|{let mut d=vec![42;m];if mode==0{d[0]=i as u8;}else if mode==2{d[m-1]=i as u8;}else if mode==3{d[m-1]=(i%4) as u8;} d}).collect();make(&root,&ds);let want=oracle(&root,n);let mut ts=[vec![],vec![]];let mut bytes=[0,0];let mut alloc=[0,0];let mut stops=[0,0];
 for k in 0..21 {for j in 0..2{let idx=(j+k)%2;let(r,p,a,t,c)=physical(&root,&ds,None,idx==1,None);assert_eq!(r.unwrap(),want);if k>0{ts[idx].push(t);}bytes[idx]=p;alloc[idx]=a;stops[idx]=c;}}
 for x in &mut ts{x.sort();}
 println!("{name}: old/new peak {:?}; allocations {:?}; median_ns {}/{}; cancel_checks {:?}",bytes,alloc,ts[0][10],ts[1][10],stops);
 }
 let ds=vec![vec![3;32768],vec![3;32768]];make(&root,&ds);
 for len in [32767,32769,MAX_INPUT_BYTES+1]{let a=physical(&root,&ds,Some(&[len,len]),false,None).0.unwrap_err();let b=physical(&root,&ds,Some(&[len,len]),true,None).0.unwrap_err();assert_eq!(a,b);}
 for mode in [false,true]{assert!(physical(&root,&ds,None,mode,Some(1)).0.unwrap_err().contains("stopped"));}
 assert!(physical(&root,&ds,None,true,Some(3)).0.unwrap_err().contains("stopped"));

 let mixed=vec![vec![],vec![],b"same".to_vec(),vec![7;32769],b"same".to_vec(),vec![1;m+1],vec![8;32769],vec![7;32769],b"else".to_vec()];
 make(&root,&mixed);
 let expect=oracle(&root,mixed.len());assert_eq!(expect,vec![vec!["file02","file04"],vec!["file03","file07"]]);for mode in [false,true] {assert_eq!(physical(&root,&mixed,None,mode,None).0.unwrap(),expect);}
 // A distinguishable first block must not hide a later IO/length failure.
 let g=vec![vec![1;90000],vec![2;90000],vec![3;89999]];make(&root,&g);
 let a=physical(&root,&g,Some(&[90000;3]),false,None).0.unwrap_err();let b=physical(&root,&g,Some(&[90000;3]),true,None).0.unwrap_err();assert_eq!(a,b);
 let over=vec![vec![1;90000],vec![2;90000],vec![3;90001]];make(&root,&over);
 let a=physical(&root,&over,Some(&[90000;3]),false,None).0.unwrap_err();let b=physical(&root,&over,Some(&[90000;3]),true,None).0.unwrap_err();assert_eq!(a,b);
 fs::remove_dir_all(&root).unwrap();println!("length/cancellation/mixed_groups/late_size_controls pass");
}
