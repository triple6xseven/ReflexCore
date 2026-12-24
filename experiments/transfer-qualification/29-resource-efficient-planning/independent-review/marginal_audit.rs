use bounded_marginal::{Input,score,Scores,Error};
use serde::Deserialize;
use std::hint::black_box;
#[derive(Deserialize)]
struct Expected{numerators:[i64;6],denominator:i64,pick:usize}
#[derive(Deserialize)]
struct Case{id:u64,graph:[Vec<u8>;8],weights:[u64;3],cap:u8,prior:[bool;8],observed:Vec<(u8,bool)>,exact:Expected,impute:Expected}
fn input(c:&Case)->Input{
    let mut parents=[0;8];let mut prior=0;let mut obs=0;let mut values=0;
    for (i,p) in c.graph.iter().enumerate(){for &j in p{assert!((j as usize)<i);assert_eq!(parents[i]&(1<<j),0);parents[i]|=1<<j}}
    for (i,&v) in c.prior.iter().enumerate(){if v{prior|=1<<i}}
    for &(i,v) in &c.observed{assert_eq!(obs&(1<<i),0);obs|=1<<i;if v{values|=1<<i}}
    Input{parents,weights:c.weights,cap:c.cap,prior,observed_mask:obs,observed_values:values,impute_only:false}
}
fn expect(s:Scores,e:&Expected){assert_eq!(s.numerators,e.numerators);assert_eq!(s.denominator,e.denominator);assert_eq!(s.best,e.pick)}
#[repr(C)]struct Timespec{sec:i64,nsec:i64}
unsafe extern "C"{fn clock_gettime(clock:i32,t:*mut Timespec)->i32;}
fn cpu()->f64{let mut t=Timespec{sec:0,nsec:0};assert_eq!(unsafe{clock_gettime(2,&mut t)},0);t.sec as f64*1000.+t.nsec as f64/1e6}
fn main(){
 let p=std::env::args().nth(1).expect("panel");let rows:Vec<Case>=serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap();
 let mut panel=vec![];let mut extremes=0;let mut negative=0;let mut ties=0;
 for c in &rows{let mut x=input(c);let actual=score(&x).unwrap_or_else(|e|panic!("case {}: {e:?}",c.id));expect(actual,&c.exact);negative+=actual.numerators.iter().filter(|&&q|q<0).count();ties+=usize::from(actual.numerators.iter().filter(|&&q|q==actual.numerators[actual.best]).count()>1);extremes+=usize::from(c.weights.contains(&(u32::MAX as u64)));
 panel.push(x);x.impute_only=true;expect(score(&x).unwrap(),&c.impute);}
 let x=Input{parents:[0;8],weights:[1;3],cap:1,prior:0,observed_mask:0,observed_values:0,impute_only:false};
 for w in [0,u32::MAX as u64+1,u64::MAX]{let mut y=x;y.weights[0]=w;assert_eq!(score(&y),Err(Error::InvalidWeight));}
 for cap in [0,9,255]{let mut y=x;y.cap=cap;assert_eq!(score(&y),Err(Error::InvalidCap));}
 for i in 0..8{let mut y=x;y.parents[i]=1<<i;assert_eq!(score(&y),Err(Error::InvalidGraph));}
 for (o,v) in [(1<<5,0),((1<<5)|1,0),((1<<5)|(1<<6),1<<7),((1<<5)|(1<<6)|(1<<7),0)]{let mut y=x;y.observed_mask=o;y.observed_values=v;assert_eq!(score(&y),Err(Error::InvalidObservation));}
 let trial=||{for _ in 0..100{for i in &panel{black_box(score(black_box(i)).unwrap());}}};trial();let mut times=vec![];for _ in 0..7{let t=cpu();trial();times.push(cpu()-t);}
 println!("{{\"cases\":{},\"full_score_checks\":{},\"decision_checks\":{},\"max_weight_cases\":{},\"negative_numerators\":{},\"tied_max_cases\":{},\"negative_controls\":18,\"cpu_ms_per_38400\":{:?}}}",rows.len(),rows.len()*12,rows.len()*2,extremes,negative,ties,times);
}
