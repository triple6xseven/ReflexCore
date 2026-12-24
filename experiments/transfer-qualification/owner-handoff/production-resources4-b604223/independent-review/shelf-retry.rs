use std::io::{self, Read};
type Checked<T> = Result<T, &'static str>; const UNAVAILABLE: &str="unavailable"; fn private<T>(r:io::Result<T>)->Checked<T>{r.map_err(|_|UNAVAILABLE)}
fn verify_envelope(
    source: &mut impl Read,
    checksum: &[u8; 32],
    payload: &[u8],
) -> Checked<()> {
    let mut buffer = [0; 32 * 1024];
    for expected in [checksum.as_slice(), payload] {
        for part in expected.chunks(buffer.len()) {
            let actual = &mut buffer[..part.len()];
            private(source.read_exact(actual))?;
            if actual != part {
                return Err(UNAVAILABLE);
            }
        }
    }
    // read_to_end retried Interrupted as well; do not make a short
    // transient system interruption change the acceptance contract.
    loop {
        match source.read(&mut [0]) {
            Ok(0) => return Ok(()),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            _ => return Err(UNAVAILABLE),
        }
    }
}

fn old(r:&mut impl Read,chk:&[u8;32],payload:&[u8])->Checked<()> {let mut bytes=chk.to_vec();bytes.extend_from_slice(payload);let mut check=Vec::new();private(Read::by_ref(r).take(bytes.len() as u64+1).read_to_end(&mut check))?;if bytes!=check {Err(UNAVAILABLE)}else{Ok(())}}
struct ReadFault<'a>{x:&'a[u8],pos:usize,chunk:usize,next_interrupt:usize,interrupt_every:usize,interrupted_eof:usize,forced_error:Option<usize>,calls:usize}
impl Read for ReadFault<'_>{fn read(&mut self,out:&mut[u8])->io::Result<usize>{self.calls+=1;if self.calls==self.next_interrupt {self.next_interrupt+=self.interrupt_every;return Err(io::ErrorKind::Interrupted.into())};if self.pos==self.x.len()&&self.interrupted_eof>0{self.interrupted_eof-=1;return Err(io::ErrorKind::Interrupted.into())};if self.forced_error.is_some_and(|at|self.pos>=at){return Err(io::ErrorKind::Other.into())};let n=(self.x.len()-self.pos).min(out.len()).min(self.chunk);out[..n].copy_from_slice(&self.x[self.pos..self.pos+n]);self.pos+=n;Ok(n)}}
fn main(){let mut n=0;let mut accepted=0;for len in [0,1,31,32,33,127,128,32767,32768,32769,65536,65537,98304,131073] {let p=(0..len).map(|i|(i%251)as u8).collect::<Vec<_>>();let chk=[0x9a;32];let mut bytes=chk.to_vec();bytes.extend_from_slice(&p);for mode in 0..7 {let mut raw=bytes.clone();match mode{1=>raw.push(0),2=>{raw.pop();},3=>raw[0]^=1,4=>{let i=raw.len()-1;raw[i]^=1},5=>{raw.truncate(raw.len()/2)},_=>{}}for chunk in [1,3,7,31,32,1024,32768,65536]{for interrupted_eof in [0,1,3] {for inject in [false,true] {let fault=if mode==6{Some(raw.len())}else{None};let make=||ReadFault{x:&raw,pos:0,chunk,next_interrupt:if inject{2}else{usize::MAX},interrupt_every:11,interrupted_eof,forced_error:fault,calls:0};let a=old(&mut make(),&chk,&p);let b=verify_envelope(&mut make(),&chk,&p);assert_eq!(a,b,"len={len} mode={mode} chunk={chunk} interrupted_eof={interrupted_eof}");n+=1;accepted+=(a.is_ok())as usize;}}}}}
println!("exact_readback_pairs={n} accepted={accepted} rejected={}",n-accepted);}
