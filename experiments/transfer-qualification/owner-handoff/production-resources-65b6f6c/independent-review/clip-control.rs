mod before;mod after;
use std::hint::black_box;

fn data(w:u32,h:u32,alpha:bool)->Vec<u8>{
    let len=w as usize*h as usize*(3+usize::from(alpha));let mut x=(u64::from(w)<<32)|u64::from(h);
    (0..len).map(|i|{x^=x<<13;x^=x>>7;x^=x<<17;
        if alpha && i%4==3 { match i%7 {0=>0,1=>255,_=>x as u8}} else{x as u8}}).collect()
}
fn exact(w:u32,h:u32,alpha:bool)->usize {
    let v=data(w,h,alpha);let a=before::Pixels::center_rgb(w,h,alpha,&v).unwrap().0;
    let b=after::Pixels::center_rgb(w,h,alpha,&v).unwrap().0;
    assert_eq!(a.len(),b.len());for (i,(x,y)) in a.iter().zip(&b).enumerate(){assert_eq!(x.to_bits(),y.to_bits(),"w={w},h={h},a={alpha},component={i}");}
    a.len()
}
#[repr(C)]struct Timespec{sec:i64,nsec:i64}
unsafe extern "C"{fn clock_gettime(clock:i32,t:*mut Timespec)->i32;}
fn cpu()->f64{let mut t=Timespec{sec:0,nsec:0};assert_eq!(unsafe{clock_gettime(2,&mut t)},0);t.sec as f64*1000.+t.nsec as f64/1e6}
fn bench(w:u32,h:u32,alpha:bool){
    let d=data(w,h,alpha);let old=||{for _ in 0..15{black_box(before::Pixels::center_rgb(black_box(w),h,alpha,black_box(&d)).unwrap());}};
    let new=||{for _ in 0..15{black_box(after::Pixels::center_rgb(black_box(w),h,alpha,black_box(&d)).unwrap());}};
    old();new();let mut a=vec![];let mut b=vec![];
    for i in 0..9{if i%2==0{let t=cpu();old();a.push(cpu()-t);let t=cpu();new();b.push(cpu()-t);}else{let t=cpu();new();b.push(cpu()-t);let t=cpu();old();a.push(cpu()-t);}}
    a.sort_by(f64::total_cmp);b.sort_by(f64::total_cmp);
    println!("{w},{h},{alpha},{:.5},{:.5},{:.5},{:.5}",a[4]/15.,b[4]/15.,a[8]/15.,b[8]/15.);
}
fn main(){
    let mut count=0;let mut n=0;
    for size in 1..=112 {for alpha in [false,true]{
        let extra=size%17;let (w,h)=if size%2==0{(size,size+extra)}else{(size+extra,size)};
        count+=exact(w,h,alpha);n+=1;
    }}
    for (w,h) in [(113,117),(127,130),(200,201),(223,225),(224,224),(224,225),(225,224),(225,225),(227,263),(641,479),(1025,2049),(8192,1012),(1012,8192),(2880,2880),(8192,1),(1,8192)]{for alpha in [false,true]{count+=exact(w,h,alpha);n+=1;}}
    let invalid=[(0,1),(1,0),(8193,1),(1,8193),(8192,8192),(u32::MAX,1),(1,u32::MAX),(1,1)];
    for (w,h) in invalid{assert!(before::Pixels::center_rgb(w,h,true,&[]).is_none());assert!(after::Pixels::center_rgb(w,h,true,&[]).is_none());}
    eprintln!("{} valid cases, {} output f32 bits exact, 8 invalid refused both",n,count);
    println!("width,height,alpha,before_cpu_ms,after_cpu_ms,before_max_batch_mean_ms,after_max_batch_mean_ms");
    for (w,h) in [(111,119),(112,112),(113,113),(223,223),(224,224),(641,479),(1080,1920)]{for a in [false,true]{bench(w,h,a);}}
}
