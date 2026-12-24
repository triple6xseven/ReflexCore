use std::io::{self,BufRead};
use scorer::{View,Model,load,score,point,conservative,feasible,SCHEMA,TERMS};
fn bits(s:&str)->f64{f64::from_bits(u64::from_str_radix(s,16).unwrap())}
fn main(){
    let mut lines=io::stdin().lock().lines();
    let w=lines.next().unwrap().unwrap();let weights:Vec<_>=w.split_whitespace().map(bits).collect();
    assert_eq!(weights.len(),TERMS*2);
    let a=Model{schema:SCHEMA,profile:"frozen-study34-review",w0:weights[..TERMS].try_into().unwrap(),w1:weights[TERMS..].try_into().unwrap()};
    let m=load(&a,&a).unwrap();
    for line in lines{
      let l=line.unwrap();let t:Vec<_>=l.split_whitespace().collect();assert_eq!(t.len(),19);
      let x=View{budget:t[0].parse().unwrap(),eligible:[t[1]=="1",t[2]=="1"],settled:t[3]=="1",
          costs:core::array::from_fn(|i|t[4+i].parse().unwrap()),features:core::array::from_fn(|i|bits(t[8+i]))};
      let fixed=t[16].parse().unwrap();let residual=bits(t[17]);let margin=if t[18]=="none"{None}else{Some(bits(t[18]))};
      let p=point(&m,x).unwrap();let c=conservative(&m,x,fixed,residual,margin).unwrap();
      print!("{p} {c}");
      for i in 0..9{if feasible(x,i){let v=score(&m,x,i).unwrap();print!(" {:016x} {:016x}",v.completion.to_bits(),v.cost.to_bits())}else{print!(" - -")}}
      println!();
    }
}
