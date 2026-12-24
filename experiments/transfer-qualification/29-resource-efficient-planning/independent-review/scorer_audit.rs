use portable_model_abi::{Case,Model,Reference,ORDERS,MODEL_SCHEMA,features,linear};
use prepared_portable_scorer::{PreparedPanel,Channel};
use inplace_portable_scorer::InplacePanel;
use std::hint::black_box;
use std::time::Instant;

struct Rng(u64);
impl Rng {
    fn next(&mut self)->u64{self.0^=self.0<<13;self.0^=self.0>>7;self.0^=self.0<<17;self.0}
    fn val(&mut self,k:usize)->f64{
        match k {
            0=>(self.next()%2001) as f64/100.-10.,
            1=>match self.next()%6 {0=>64.,1=>-64.,2=>-0.,3=>0.,4=>f64::from_bits(1),_=>1.0},
            _=>0.,
        }
    }
}
fn cases()->Vec<Case>{
    let mut r=Rng(0x2912_2026_fa29);
    (0..256).map(|id|{
        let graph=std::array::from_fn(|i| (0..i).filter(|_| if id%16==0{false}else if id%16==1{true}else{r.next()%7<(id%8)}).map(|j|j as u8).collect::<Vec<_>>());
        let clo=portable_model_abi::closures(&graph).unwrap();
        let scope=clo[5]|clo[6]|clo[7];
        let mut obs:Vec<_>=(0..8u8).filter(|&j| scope&(1<<j)!=0).collect();
        obs.sort_by_key(|&j|(std::cmp::Reverse([5,6,7].iter().filter(|&&g|clo[g]&(1<<j)!=0).count()),j));
        let observed=if id%2==0{vec![]}else{obs.into_iter().take(2).map(|j|(j,r.next()%2==0)).collect()};
        let weights=if id%13==0{[1;3]}else if id%7==0{[u32::MAX,u32::MAX-1,1]}else{std::array::from_fn(|_| (r.next()%10+1) as u32)};
        Case{id,graph,weights,cap:(id%8+1) as u8,prior:std::array::from_fn(|_|r.next()%2==0),observed,reference:std::array::from_fn(|i|Reference{order:ORDERS[i],features:[0.;22],base:0.,residual:0.,scratch:0.})}
    }).collect()
}
fn models(k:usize)->(Model,[[f64;22];5]){
    let mut r=Rng((k+1) as u64*99217);
    let base=Model{schema:MODEL_SCHEMA.to_string(),input_weights:std::array::from_fn(|_|std::array::from_fn(|_|r.val(k))),hidden_bias:std::array::from_fn(|_|r.val(k)),output_weights:std::array::from_fn(|_|r.val(k)),output_bias:r.val(k)};
    let w=std::array::from_fn(|_| std::array::from_fn(|_|r.val(k)));
    (base,w)
}
fn old(b:&Model, w:&[[f64;22];5],c:&Case)->portable_model_abi::Result<([[f64;22];6],[[f64;6];6])>{
    let mut xx=[[0.;22];6];let mut ss=[[0.;6];6];
    for (i,o) in ORDERS.iter().enumerate(){
        let x=features(c,*o)?;xx[i]=x;
        let s=b.score(&x)?;ss[i][0]=s;
        for j in 0..5{let z=linear(&w[j],&x)?;ss[i][j+1]=if j==4{z}else{s+z};}
    }
    Ok((xx,ss))
}
fn channels(w:&[[f64;22];5])->[Channel<'_>;5]{[Channel::Residual(&w[0]),Channel::Residual(&w[1]),Channel::Residual(&w[2]),Channel::Residual(&w[3]),Channel::Scratch(&w[4])]}
#[repr(C)]struct Timespec{sec:i64,nsec:i64}
unsafe extern "C"{fn clock_gettime(clock:i32,t:*mut Timespec)->i32;}
fn cpu()->f64{let mut t=Timespec{sec:0,nsec:0};assert_eq!(unsafe{clock_gettime(2,&mut t)},0);t.sec as f64*1000.+t.nsec as f64/1e6}
fn timed(f:impl FnOnce())->[f64;2]{let w=Instant::now();let c=cpu();f();[cpu()-c,w.elapsed().as_secs_f64()*1000.]}
fn main(){
    if let Some(path)=std::env::args().nth(1){
        let raw=portable_model_abi::read_bounded(std::path::Path::new(&path)).unwrap();
        let digest=portable_model_abi::sha(&raw);
        assert_eq!(digest,std::env::args().nth(2).unwrap());
        let panel:portable_model_abi::Panel=serde_json::from_slice(&raw).unwrap();
        let p=InplacePanel::new(&panel.base,[Channel::Residual(&panel.residual),Channel::Scratch(&panel.scratch)]).unwrap();
        for c in &panel.cases{
            let z=p.score_case(c).unwrap();
            for (i,&o) in ORDERS.iter().enumerate(){
                let x=features(c,o).unwrap();
                let b=panel.base.score(&x).unwrap();
                let rr=b+linear(&panel.residual,&x).unwrap();
                let ss=linear(&panel.scratch,&x).unwrap();
                assert_eq!(z.base[i].to_bits(),b.to_bits());assert_eq!(z.channels[i][0].to_bits(),rr.to_bits());assert_eq!(z.channels[i][1].to_bits(),ss.to_bits());
                assert_eq!(b.to_bits(),c.reference[i].base.to_bits());assert_eq!(rr.to_bits(),c.reference[i].residual.to_bits());assert_eq!(ss.to_bits(),c.reference[i].scratch.to_bits());
                for j in 0..22{assert_eq!(x[j].to_bits(),z.features[i][j].to_bits());assert_eq!(x[j].to_bits(),c.reference[i].features[j].to_bits());}
            }
        }
        eprintln!("Actual panel {} cases, {} scalar scores, {} features all bit exact to old and Python",panel.cases.len(),panel.cases.len()*18,panel.cases.len()*6*22);
    }
    let cases=cases();let mut checked=0;
    for k in 0..3{
        let (b,w)=models(k);let p=InplacePanel::new(&b,channels(&w)).unwrap();let prepared=PreparedPanel::new(&b,channels(&w)).unwrap();
        for c in &cases{
            let (x,s)=old(&b,&w,c).unwrap();let y=p.score_case(c).unwrap();assert!(prepared_portable_scorer::bit_equal(&prepared.score_case(c).unwrap(),&y));
            for i in 0..6{
                for j in 0..22{assert_eq!(x[i][j].to_bits(),y.features[i][j].to_bits());}
                assert_eq!(s[i][0].to_bits(),y.base[i].to_bits());
                for j in 0..5{assert_eq!(s[i][j+1].to_bits(),y.channels[i][j].to_bits());}
            }
            let picks: [usize;6]=std::array::from_fn(|j|(1..6).fold(0,|best,i| if s[i][j]>s[best][j]{i}else{best}));
            assert_eq!(picks[0],y.picks().0);assert_eq!(&picks[1..],&y.picks().1);checked+=36;
        }
        let c=&cases[3];
        let mut bad=c.clone();bad.graph[0].push(0);assert!(old(&b,&w,&bad).is_err());assert!(p.score_case(&bad).is_err());
        let mut bad=c.clone();bad.observed.reverse();assert!(old(&b,&w,&bad).is_err());assert!(p.score_case(&bad).is_err());
        let mut bad=c.clone();bad.observed=vec![(99,true),(1,false)];assert!(old(&b,&w,&bad).is_err());assert!(p.score_case(&bad).is_err());
        let mut bad=c.clone();bad.cap=0;assert!(old(&b,&w,&bad).is_err());assert!(p.score_case(&bad).is_err());
    }
    let (b,w)=models(0);let p=InplacePanel::new(&b,channels(&w)).unwrap();let prepared=PreparedPanel::new(&b,channels(&w)).unwrap();
    let before=||{for _ in 0..12{for c in &cases{black_box(prepared.score_case(black_box(c)).unwrap());}}};
    let after=||{for _ in 0..12{for c in &cases{black_box(p.score_case(black_box(c)).unwrap());}}};
    before();after();let mut a=vec![];let mut z=vec![];
    for i in 0..9{if i%2==0{a.push(timed(before));z.push(timed(after));}else{z.push(timed(after));a.push(timed(before));}}
    println!("{{\"cases\":{},\"score_bit_checks\":{},\"feature_bit_checks\":{},\"decision_checks\":{},\"cases_per_round\":{},\"before_cpu_wall_ms\":{:?},\"after_cpu_wall_ms\":{:?}}}",cases.len(),checked,cases.len()*3*6*22,cases.len()*3*6,cases.len()*12,a,z);
}
