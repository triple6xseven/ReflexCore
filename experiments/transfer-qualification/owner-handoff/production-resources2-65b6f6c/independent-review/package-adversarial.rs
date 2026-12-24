mod parsers;
use std::io::{self,Read,ErrorKind};
struct Chunk<'a>{bytes:&'a[u8],i:usize,chunk:usize,calls:usize,interrupt:bool,fail_at:Option<usize>}
impl Read for Chunk<'_>{
    fn read(&mut self,out:&mut[u8])->io::Result<usize>{
        self.calls+=1;
        if self.interrupt&&self.calls%13==0{return Err(ErrorKind::Interrupted.into());}
        if self.fail_at.is_some_and(|p|self.i>=p){return Err(ErrorKind::Other.into());}
        let n=out.len().min(self.chunk).min(self.bytes.len()-self.i).min(self.fail_at.map(|p|p.saturating_sub(self.i)).unwrap_or(usize::MAX));
        out[..n].copy_from_slice(&self.bytes[self.i..self.i+n]);self.i+=n;Ok(n)
    }
}
fn projection(data:&[u8],chunk:usize,fail:Option<usize>){
    let mut a=Chunk{bytes:data,i:0,chunk,calls:0,interrupt:true,fail_at:fail};
    let mut b=Chunk{bytes:data,i:0,chunk,calls:0,interrupt:true,fail_at:fail};
    let x=parsers::before_projection(&mut a).map(|p|p.into_iter().map(f32::to_bits).collect::<Vec<_>>());
    let y=parsers::read_projection(&mut b).map(|p|p.into_iter().map(f32::to_bits).collect::<Vec<_>>());
    assert_eq!(x,y,"proj len={} chunk={chunk} fail={fail:?}",data.len());
}
fn vocab(data:&[u8],chunk:usize,fail:Option<usize>){
    let mut a=Chunk{bytes:data,i:0,chunk,calls:0,interrupt:true,fail_at:fail};
    let mut b=Chunk{bytes:data,i:0,chunk,calls:0,interrupt:true,fail_at:fail};
    let x=parsers::before_vocab(&mut a);let y=parsers::read_vocab(&mut b);
    assert_eq!(x,y,"vocab len={} chunk={chunk} fail={fail:?}",data.len());
}
fn main(){
    let mut d=Vec::new();d.extend(112u64.to_le_bytes());d.resize(120,0);
    for i in 0..512*768u32{let bits=match i%7{0=>0x7fc00000+(i&0xffff),1=>0x80000000,2=>0x7f800000,3=>0xff800000,_=>i.wrapping_mul(2654435761)};d.extend(bits.to_le_bytes());}
    let mut p=0;for chunk in [1,3,7,31,8191,32767,32768,32769,65536] {projection(&d,chunk,None);p+=1;}
    for len in [0,7,8,119,120,121,32767,32768,32769,d.len()-1] {projection(&d[..len],257,None);p+=1;}
    for fail in [0,7,119,120,121,32768,d.len()-1,d.len()] {projection(&d,1024,Some(fail));p+=1;}
    let mut bad=d.clone();bad[0]=0;projection(&bad,8192,None);p+=1;
    let mut extra=d.clone();extra.push(9);projection(&extra,8192,None);p+=1;
    let mut q=0;
    let mut long="a".repeat(32767).into_bytes();long.extend(b"\r\n");long.extend("雪🙂\n\n\r\nlast\r".as_bytes());
    let cases:Vec<Vec<u8>>=vec![vec![],b"\n".to_vec(),b"\n\n".to_vec(),b"\r".to_vec(),b"\r\n".to_vec(),b"abc\nabc\r\n\n".to_vec(),"😀\r\n雪\n\rX\n雪".as_bytes().to_vec(),long.clone(),vec![0xff],vec![0xc2],vec![0xe2,0x82,b'\n'],[vec![b'a';32767],vec![0xe2,0x82,0xac,b'\n']].concat()];
    for data in &cases{for chunk in [1,2,3,7,32767,32768,32769] {vocab(data,chunk,None);q+=1}}
    for fail in [0,1,7,32767,32768,long.len()-1,long.len()]{vocab(&long,127,Some(fail));q+=1;}
    println!("{p} exact projection/read/failure cases; {q} vocabulary UTF-8/CRLF/duplicate/failure cases; no real weight files.");
}
