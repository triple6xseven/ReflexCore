//! Offline numeric parity scorer for Study34. No permission, IO, state or actions.
#![no_std]
#![forbid(unsafe_code)]
pub const TERMS:usize=25;
pub const NAMES:[&str;9]=["abcd","abdc","bacd","badc","cdab","cdba","dcab","dcba","none"];
const ORDER:[[usize;4];8]=[[0,1,2,3],[0,1,3,2],[1,0,2,3],[1,0,3,2],[2,3,0,1],[2,3,1,0],[3,2,0,1],[3,2,1,0]];
pub const SCHEMA:&str="study34-read-order-25x2-v1";
#[derive(Clone,Copy,Debug)]pub struct View {pub features:[f64;8],pub costs:[u8;4],pub eligible:[bool;2],pub budget:u8,pub settled:bool}
#[derive(Clone,Copy,Debug,PartialEq)]pub struct Estimate{pub completion:f64,pub cost:f64}
impl Estimate {pub fn utility(self)->f64{self.completion-self.cost}}
#[derive(Clone,Copy,Debug)]pub struct Model<'a>{pub schema:&'a str,pub profile:&'a str,pub w0:[f64;TERMS],pub w1:[f64;TERMS]}
pub struct Frozen<'a>(&'a Model<'a>);
#[derive(Clone,Copy,PartialEq,Eq,Debug)]pub enum Error {Model,Input,Plan,Arithmetic,Gate}
pub fn load<'a>(candidate:&'a Model<'a>,trusted:&Model<'_>)->Result<Frozen<'a>,Error>{
    if candidate.schema!=SCHEMA||trusted.schema!=SCHEMA||candidate.profile.is_empty()||candidate.profile.len()>128||
        candidate.profile!=trusted.profile||candidate.w0.iter().chain(&candidate.w1).zip(trusted.w0.iter().chain(&trusted.w1))
          .any(|(x,y)|!x.is_finite()||x.to_bits()!=y.to_bits()){return Err(Error::Model)}
    Ok(Frozen(candidate))
}
fn valid(x:View)->bool{
    matches!(x.budget,4|7)&& x.features.iter().all(|v|v.is_finite()&& (0.0..=1.0).contains(v))&&
      x.costs.iter().all(|v|(1..=3).contains(v))
}
pub fn feasible(x:View,p:usize)->bool{
    if !valid(x){return false}
    if p==8{return true}
    let Some(o)=ORDER.get(p)else{return false};
    !x.settled&&x.eligible[o[0]/2]&&x.costs[o[0]]+x.costs[o[1]]<=x.budget
}
fn basis(x:View,p:usize)->Result<[f64;TERMS],Error>{
    if p>=8||!feasible(x,p){return Err(Error::Plan)}
    let o=ORDER[p];let a=o[0]/2;let b=1-a;let f=&x.features[a*4..a*4+4];let s=&x.features[b*4..b*4+4];
    let [k0,k1,k2,k3]=o.map(|i|x.costs[i]);let bgt=x.budget;
    let flag=|x:bool| if x{1.}else{0.};
    Ok([1.,f[0],f[1],f[2],f[3],s[0],s[1],s[2],s[3],
       f64::from(k0)/3.,f64::from(k1)/3.,f64::from(k2)/3.,f64::from(k3)/3.,f64::from(bgt)/7.,
       flag(o[0]%2==0),flag(o[2]%2==0),flag(x.eligible[b]),flag(k0+k2+k3<=bgt),flag(k0+k1+k2+k3<=bgt),
       f64::from(k0+k1)/8.,f64::from(k2+k3)/8.,f[1]*(1.-f[2]),s[1]*(1.-s[2]),f[0]*f[2],flag(k0.min(k1)+k2+k3<=bgt)])
}
// Ordered Neumaier compensated sum, matching Python 3.12 finite products.
fn dot(w:&[f64;TERMS],b:&[f64;TERMS])->Result<f64,Error>{
    let(mut s,mut c)=(0.0_f64,0.0_f64);
    for i in 0..TERMS{let v=w[i]*b[i];let t=s+v;c+=if s.abs()>=v.abs(){(s-t)+v}else{(v-t)+s};s=t;}
    let v=if c==0.{s}else{s+c};if v.is_finite()&&c.is_finite(){Ok(v)}else{Err(Error::Arithmetic)}
}
pub fn score(m:&Frozen<'_>,x:View,p:usize)->Result<Estimate,Error>{
    if !valid(x){return Err(Error::Input)}
    if p==8{return Ok(Estimate{completion:0.,cost:0.})}
    let b=basis(x,p)?;
    let clamp=|v:f64,hi:f64| if v<=0.{0.}else if v>=hi{hi}else{v};
    Ok(Estimate{completion:clamp(dot(&m.0.w0,&b)?,1.),cost:clamp(dot(&m.0.w1,&b)?,f64::from(x.budget)/8.)})
}
pub fn point(m:&Frozen<'_>,x:View)->Result<usize,Error>{
    if !valid(x){return Err(Error::Input)} let mut best=8;let mut current=score(m,x,best)?;
    for p in 0..8{if feasible(x,p){let e=score(m,x,p)?;
        if e.utility()>current.utility()||(e.utility()==current.utility()&&(e.cost<current.cost||(e.cost==current.cost&&p<best))){best=p;current=e}
    }}
    Ok(best)
}
// The fixed plan, learned profile, target budget calibration and independently
// sealed declaration are supplied by the existing owner. This is shadow only.
pub fn conservative(m:&Frozen<'_>,x:View,fixed:usize,residual:f64,margin:Option<f64>)->Result<usize,Error>{
    if !valid(x)||!feasible(x,fixed)||!residual.is_finite()||residual<0.{return Err(Error::Gate)}
    let Some(mg)=margin else{return Ok(fixed)};
    if !mg.is_finite()||mg<0.||!(residual+mg).is_finite(){return Err(Error::Gate)}
    let p=point(m,x)?;
    let delta=score(m,x,p)?.utility()-score(m,x,fixed)?.utility();
    Ok(if delta>residual+mg{p}else{fixed})
}
#[cfg(test)]
mod tests{
    use super::*;
    fn m()->Model<'static>{Model{schema:SCHEMA,profile:"owned-test",w0:[0.;TERMS],w1:[0.;TERMS]}}
    fn x()->View{View{features:[0.5;8],costs:[1,3,2,3],eligible:[true,true],budget:4,settled:false}}
    #[test]fn no_unaffordable_or_unauthorized_pair(){let a=x();assert!(feasible(a,0));assert!(!feasible(a,4));let b=View{eligible:[false,true],..a};assert!(!feasible(b,0));assert!(feasible(b,8));}
    #[test]fn settled_and_bad_view(){let a=m();let f=load(&a,&a).unwrap();assert_eq!(point(&f,View{settled:true,..x()}),Ok(8));assert_eq!(point(&f,View{features:[f64::NAN;8],..x()}),Err(Error::Input));}
    #[test]fn profile_and_weights_pinned(){let a=m();let mut b=a;b.w0[1]=0.1;assert!(load(&b,&a).is_err());b=a;b.profile="other";assert!(load(&b,&a).is_err());}
    #[test]fn compensated(){let mut a=[0.;TERMS];a[0]=1e16;a[1]=1.;a[2]=-1e16;assert_eq!(dot(&a,&[1.;TERMS]),Ok(1.));}
    #[test]fn deterministic_ties_and_gate(){let a=m();let f=load(&a,&a).unwrap();assert_eq!(point(&f,x()),Ok(0));assert_eq!(conservative(&f,x(),8,0.,Some(0.)),Ok(8));assert_eq!(conservative(&f,x(),8,0.,None),Ok(8));assert_eq!(conservative(&f,x(),4,0.,Some(0.)),Err(Error::Gate));}
    #[test]fn clamping(){let mut a=m();a.w0[0]=100.;a.w1[0]=100.;let f=load(&a,&a).unwrap();assert_eq!(score(&f,x(),0),Ok(Estimate{completion:1.,cost:0.5}));}
}
