use std::path::Path;
fn original<'a>(paths:impl IntoIterator<Item=&'a str>)->std::collections::BTreeSet<String>{
    let mut names = std::collections::BTreeSet::new();
    for name in paths {
        names.insert(name.to_string());
        for parent in Path::new(name).ancestors().skip(1) {
            for instruction in ["AGENTS.md", "AGENTS.override.md"] {
                names.insert(
                    parent
                        .join(instruction)
                        .to_string_lossy()
                        .replace(std::path::MAIN_SEPARATOR, "/"),
                );
            }
        }
    }
    names
}
fn observation_names<'a>(
    paths: impl IntoIterator<Item = &'a str>,
) -> std::collections::BTreeSet<String> {
    let mut names = std::collections::BTreeSet::new();
    let mut parents = std::collections::HashSet::new();
    for name in paths {
        names.insert(name.to_owned());
        for parent in Path::new(name).ancestors().skip(1) {
            let spelling = parent.as_os_str();
            if parents.contains(spelling) {
                continue;
            }
            // Bound the memo even when every input has a different parent.
            // Each uncached parent still produces the same names below.
            if parents.len() < 64 {
                parents.insert(spelling);
            }
            for instruction in ["AGENTS.md", "AGENTS.override.md"] {
                names.insert(
                    parent
                        .join(instruction)
                        .to_string_lossy()
                        .replace(std::path::MAIN_SEPARATOR, "/"),
                );
            }
        }
    }
    names
}
fn rng(s:&mut u64)->u64{*s^=*s<<13;*s^=*s>>7;*s^=*s<<17;*s}
fn main(){let mut n=0;let mut s=0x5ae8224039a21f65;let atoms=["",".","..","a","A","a.","b ","file.rs","AGENTS.md","AGENTS.override.md","C:","C:\\","\\?\\UNC","COM1","aux","🫧","a\u{0}b","//","\\\\","\\","/","///"];
 for i in 0..4096 {let count=(rng(&mut s)%192+1)as usize;let mut names=Vec::new();for j in 0..count{let d=(rng(&mut s)%8+1)as usize;let mut path=String::new();for _ in 0..d{path.push_str(atoms[rng(&mut s)as usize%atoms.len()]);path.push_str(["/","//","\\","\\/",""][rng(&mut s)as usize%5]);}if i%3==0{path.push_str(&format!("unique{j}/foo"))}else if i%3==1{path.push_str("same.rs")}names.push(path);}
 assert_eq!(original(names.iter().map(String::as_str)),observation_names(names.iter().map(String::as_str)));names.reverse();assert_eq!(original(names.iter().map(String::as_str)),observation_names(names.iter().map(String::as_str)));n+=2;}
 println!("exact_inventory_pairs={n}");}
