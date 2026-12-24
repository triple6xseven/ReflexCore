//! Research-only fixed-frame planner. No external actions or stored model.
use std::io::{self, Read, Write};
use bounded_marginal::{Input, score};
const N:usize=40;
const M:usize=72;
fn process(f:&[u8;N])->[u8;M] {
    let mut r=[0u8;M];
    r[..4].copy_from_slice(b"RFR1");
    r[4..12].copy_from_slice(&f[4..12]);
    r[12]=1; r[13]=255;
    if &f[..4]!=b"RFX1" || f[37..].iter().any(|&v|v!=0) || f[36]>1 || f[35]&!f[34]!=0 {return r;}
    let mut parents=[0;8];parents.copy_from_slice(&f[12..20]);
    let weights=std::array::from_fn(|i|u32::from_le_bytes(f[20+i*4..24+i*4].try_into().unwrap()) as u64);
    let input=Input{parents,weights,cap:f[32],prior:f[33],observed_mask:f[34],observed_values:f[35],impute_only:f[36]!=0};
    if let Ok(s)=score(&input) {
        r[12]=0;
        r[13]=s.best as u8;
        r[16..24].copy_from_slice(&(s.denominator as u64).to_le_bytes());
        for (i,n) in s.numerators.iter().enumerate(){r[24+i*8..32+i*8].copy_from_slice(&n.to_le_bytes());}
    }
    r
}
fn serve(mut input:impl Read,mut output:impl Write)->io::Result<()>{
    let mut frame=[0u8;N];
    loop{
        match input.read(&mut frame[..1]) {
            Ok(0)=>return Ok(()),
            Ok(1)=>{},
            Ok(_)=>unreachable!(),
            Err(e) if e.kind()==io::ErrorKind::Interrupted=>continue,
            Err(e)=>return Err(e),
        }
        input.read_exact(&mut frame[1..])?;
        output.write_all(&process(&frame))?;output.flush()?;
    }
}
fn main(){
    if serve(io::stdin().lock(),io::stdout().lock()).is_err(){std::process::exit(2)}
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn truncated_refused(){let mut o=Vec::new();assert!(serve(&[0u8;39][..],&mut o).is_err());assert!(o.is_empty());}
    #[test]fn malformed_is_explicit_and_no_partial_result(){let mut o=Vec::new();serve(&[0u8;40][..],&mut o).unwrap();assert_eq!(o.len(),72);assert_eq!(&o[..4],b"RFR1");assert_eq!(&o[12..14],&[1,255]);assert!(o[14..].iter().all(|&x|x==0));}
    #[test]fn eof_no_output(){let mut o=Vec::new();serve(&[][..],&mut o).unwrap();assert!(o.is_empty());}
}
