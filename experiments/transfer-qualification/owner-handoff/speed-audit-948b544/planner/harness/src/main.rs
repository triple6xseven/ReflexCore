#![allow(dead_code)]
use std::{alloc::{GlobalAlloc, Layout, System}, sync::atomic::{AtomicUsize, Ordering::Relaxed}, time::Instant};
struct Count;
static CALLS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);
unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self,l:Layout)->*mut u8 {CALLS.fetch_add(1,Relaxed);BYTES.fetch_add(l.size(),Relaxed);System.alloc(l)}
    unsafe fn dealloc(&self,p:*mut u8,l:Layout){System.dealloc(p,l)}
    unsafe fn realloc(&self,p:*mut u8,l:Layout,n:usize)->*mut u8 {
        CALLS.fetch_add(1,Relaxed);BYTES.fetch_add(n,Relaxed);System.realloc(p,l,n)
    }
}
#[global_allocator] static ALLOC:Count=Count;
type Result<T>=std::result::Result<T,Box<dyn std::error::Error>>;
// Only the pure core is tested. The actual Goal validator stays in the unchanged calling module;
// stub functions cannot be called by the qualification.
struct Goal {initial_state:String,goal_state:String,skills:Vec<Skill>}
struct Skill {id:String,from:String,to:String,cost:u32}
fn validate(_: &Goal)->Result<()> { unreachable!("pure plan_edges only") }
#[path="before.rs"] mod before;
#[path="after.rs"] mod after;
type Edge<'a>=(&'a str,&'a str,&'a str,u32);
type Plan=fn(&str,&str,&[Edge<'_>])->Result<Vec<usize>>;
fn check(initial:&str,target:&str,edges:&[Edge<'_>]){
    let a=before::plan_edges(initial,target,edges).map_err(|e|e.to_string());
    let b=after::plan_edges(initial,target,edges).map_err(|e|e.to_string());
    assert_eq!(a,b,"{initial} {target} {edges:?}");
    if let Ok(path)=a {
        let mut state=initial;
        for i in path {assert_eq!(edges[i].1,state);state=edges[i].2;}
        assert_eq!(state,target);
    }
}
fn rnd(seed:&mut u64)->u64 {
    *seed=seed.wrapping_mul(6364136223846793005).wrapping_add(1);
    *seed ^ (*seed>>27)
}
fn controls(){
    // Enumerate all graphs of six directed non-self edges, absent or cost 0/1/2.
    let nodes=["a","b","c"];
    let arcs=[(0,1),(0,2),(1,0),(1,2),(2,0),(2,1)];
    for mut key in 0..4096 {
        let mut edges=Vec::new();
        for (j,(from,to)) in arcs.iter().enumerate(){
            let mark=key%4;key/=4;
            if mark>0 {edges.push((["z","y","x","w","v","u"][j],nodes[*from],nodes[*to],mark as u32-1));}
        }
        for a in nodes { for b in nodes {if a!=b {check(a,b,&edges)}}}
    }
    // Duplicate IDs, parallel equal costs, self-edges, ties between distinct predecessors.
    let nodes=["a","b","c","d","e","f","g"];
    let ids=["","abc","xyz","same","same","a"];
    let mut seed=0x5eed20261224;
    for _ in 0..2048 {
        let count=(rnd(&mut seed)%64) as usize;
        let mut edges=Vec::new();
        for _ in 0..count {
            let id=ids[(rnd(&mut seed)%ids.len() as u64) as usize];
            let from=nodes[(rnd(&mut seed)%nodes.len() as u64) as usize];
            let to=nodes[(rnd(&mut seed)%nodes.len() as u64) as usize];
            let cost=(rnd(&mut seed)%11) as u32;
            edges.push((id,from,to,cost));
        }
        for a in nodes {for b in nodes {if a!=b {check(a,b,&edges)}}}
    }
    let edges=[("z","s","a",0),("q","s","b",0),("z","a","t",7),
               ("a","b","t",7),("a","a","t",7),("a","a","t",7),("","a","s",0)];
    check("s","t",&edges);
    assert_eq!(after::plan_edges("s","t",&edges).unwrap(),[0,4]);
    check("a","a",&[]);
    check("missing","t",&edges);
    check("s","missing",&edges);
    check("s","t",&[("a","s","t",u32::MAX)]);
}
fn measure(f:Plan, initial:&str,target:&str,edges:&[Edge<'_>])->[u64;3]{
    let (a,b)=(CALLS.load(Relaxed),BYTES.load(Relaxed));
    let now=Instant::now();
    let _ = std::hint::black_box(f(std::hint::black_box(initial),std::hint::black_box(target),std::hint::black_box(edges)).map_err(|e|e.to_string()));
    [now.elapsed().as_nanos() as u64,(CALLS.load(Relaxed)-a) as u64,(BYTES.load(Relaxed)-b) as u64]
}
fn bench(size:usize,kind:&str){
    let ids=(0..size).map(|i|format!("skill-{:04}",size-i)).collect::<Vec<_>>();
    let nodes=(0..size+1).map(|i|format!("state-{i:04}")).collect::<Vec<_>>();
    let pairs=(0..size).map(|i|match kind {
        "chain" => (i,i+1,1),
        "wide" => (0,i+1,(i+1) as u32),
        "parallel" => (i/8,i/8+1,1),
        "descending_parallel" => (0,1,(size-i) as u32),
        "mostly_unreachable" => if i==0 {(0,1,1)} else {(i+1,i+1,1)},
        // A connected part with 2-step alternatives and an acyclic forward shortcut.
        _ if i%2==0 => (i/2,i/2+1,1),
        _ => (i/2,i/2+2,3),
    }).collect::<Vec<_>>();
    let edges=pairs.iter().enumerate().map(|(i,&(s,t,c))|(ids[i].as_str(),nodes[s].as_str(),nodes[t].as_str(),c)).collect::<Vec<_>>();
    let target_index = match kind {"parallel"=>size/8,"branching"=>size/2+1,"descending_parallel"|"mostly_unreachable"=>1,_=>size};
    let (initial,target)=(nodes[0].as_str(),nodes[target_index].as_str());
    check(initial,target,&edges);
    let mut old=Vec::new();let mut new=Vec::new();
    for i in 0..101 {
        if i%2==0{old.push(measure(before::plan_edges,initial,target,&edges));new.push(measure(after::plan_edges,initial,target,&edges))}
        else{new.push(measure(after::plan_edges,initial,target,&edges));old.push(measure(before::plan_edges,initial,target,&edges))}
    }
    if kind == "chain" && size == 256 {
        // The old per-state vector architecture fails this generous bound.
        assert!(old.iter().all(|row| row[1] > 128));
        assert!(new.iter().all(|row| row[1] <= 128));
    }
    for k in 0..3 {
        old.sort_by_key(|r|r[k]);new.sort_by_key(|r|r[k]);
        if k==0 {print!("{size},{kind}")}
        print!(",{},{}",old[50][k],new[50][k]);
    }
    println!();
}
fn main(){
    controls();
    println!("# exact route or error equality 110592 generated pairs plus 5 explicit counterexamples");
    println!("edges,topology,old_median_ns,new_median_ns,old_allocations,new_allocations,old_cumulative_bytes,new_cumulative_bytes");
    for size in [32,256,2048] {for kind in ["chain","wide","parallel","branching","descending_parallel","mostly_unreachable"]{bench(size,kind)}}
}
