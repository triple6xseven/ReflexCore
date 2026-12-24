// Independent presence equivalence for the pinned windows-strings 0.5.1
// BSTR Display's decode_utf16 + replacement and original 2048-scalar clipping.
fn old(wide:&[u16])->&'static str {
    let decoded:String=char::decode_utf16(wide.iter().copied()).map(|r|r.unwrap_or(char::REPLACEMENT_CHARACTER)).collect();
    let clipped:String=decoded.chars().take(2048).collect();
    if clipped.is_empty(){""}else{"[private]"}
}
fn new(wide:&[u16])->&'static str {if wide.is_empty(){""}else{"[private]"}}
fn main(){let mut n=0;let mut check=|u:&[u16]|{assert_eq!(old(u), new(u)); n+=1};check(&[]);for a in 0..=u16::MAX{check(&[a]);for b in [0,1,0x20,0xd7ff,0xd800,0xdbff,0xdc00,0xdfff,0xe000,0xffff]{check(&[a,b]);check(&[b,a]);}}
for len in [2047,2048,2049,4096,4097,65536] {for value in [0,0x20,0xd800,0xdc00,0xffff]{check(&vec![value;len])}}
println!("exact_presence={n}");}
