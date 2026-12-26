// Independent direct reopening, no use of candidate observations, pins, or groups.
// Work for this oracle is not charged to the separate unverified-control runs.
fn oracle(path:&Path,tool:Tool)->AgentResult<Vec<Vec<String>>> {
 let mut sizes=BTreeMap::new();for e in fs::read_dir(path)?{let e=e?;sizes.insert(e.file_name().into_string().map_err(|_|"fixture name")?,e.metadata()?.len());}
 let mut result=Vec::new();match tool{
 Tool::FindDuplicateContent=>{let mut n_by_size=BTreeMap::new();for &n in sizes.values(){*n_by_size.entry(n).or_insert(0usize)+=1;}
 let mut by_bytes=BTreeMap::new();for(name,size)in sizes{if size>0&&n_by_size[&size]>1{by_bytes.entry(fs::read(path.join(&name))?).or_insert_with(Vec::new).push(name);}}
 result=by_bytes.into_values().filter(|g|g.len()>1).collect();},
 other=>{let limit=if other==Tool::FindEmpty{0}else{sizes.values().copied().max().unwrap_or(0)};for(name,n)in sizes{if n==limit{result.push(vec![name]);}}}}
 result.sort();Ok(result)
}
fn wire(f:&Finding)->String{let mut s=String::new();for g in &f.groups{write!(s,"[{}]",g.join(",")).unwrap();}s}
fn main()->AgentResult<()> {let args:Vec<_>=std::env::args().collect();let folder=PathBuf::from(&args[1]);let root=Directory{path:folder.clone()};
 let cheap=match args[2].as_str(){"E"=>Tool::FindEmpty,"L"=>Tool::FindLargest,_=>return Err("bad cheap tool".into())};let dup=Tool::FindDuplicateContent;
 let pair=if args[3]=="D"{[dup,cheap]}else{[cheap,dup]};let verify=args[4]=="verify";
 let t=Instant::now();let rows=draft_inventory(&root,&folder)?;let mut stats=Vec::new();let mut findings=Vec::new();let mut last_pins=Vec::new();for (i,&tool) in pair.iter().enumerate(){
 assert!(draft_inventory(&root,&folder)?==rows);
 let (finding,pins)=inspect_pinned(tool,&root,&folder,&rows,&||false)?;assert_eq!(finding.tool,tool);
 let inspect_ns=t.elapsed().as_nanos();let bytes=BYTES.with(Cell::get);let reads=READS.with(Cell::get);
 if verify{assert_eq!(finding.groups,oracle(&folder,tool)?);}
 let verified_ns=t.elapsed().as_nanos();stats.push((inspect_ns,verified_ns,bytes,reads,wire(&finding)));findings.push(finding);if i==1{last_pins=pins;}else{drop(pins);}}
 let _publication_pins=terminal_pins(&root,&folder,&rows,&findings,last_pins,&||false)?;
 assert!(draft_inventory(&root,&folder)?==rows);let final_ns=t.elapsed().as_nanos();
 println!("{}|{}|{}|{}|{}|{}|{}|{}|{}",stats[0].0,stats[0].1,stats[0].2,BYTES.with(Cell::get),READS.with(Cell::get),final_ns,if pair[0]==dup {stats[0].1}else{stats[1].1},stats[0].4,stats[1].4);Ok(())}
