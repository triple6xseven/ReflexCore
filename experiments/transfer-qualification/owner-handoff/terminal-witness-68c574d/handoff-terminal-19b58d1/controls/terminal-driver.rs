fn run_case(path:&Path, mode:&str)->AgentResult<()> {
    let dir=Directory{path:path.to_path_buf()};
    fs::write(path.join("a"),b"X")?; fs::write(path.join("b"),b"X")?; fs::write(path.join("empty"),b"")?;
    if mode=="appeared" { fs::write(path.join("b"),b"Y")?; }
    if mode=="membership" { fs::write(path.join("c"),b"Y")?; }
    let before=draft_inventory(&dir,path)?;
    let dup=Tool::FindDuplicateContent; let cheap=Tool::FindLargest;
    let (tools,mutate,cancel)=match mode {
        "changed"|"appeared"|"membership"=> (vec![dup,cheap],true,false),
        "unchanged"=> (vec![dup,cheap],false,false),
        "last" => (vec![cheap,dup],false,false),
        "cheap" => (vec![Tool::FindEmpty,cheap],false,false),
        "cancel" => (vec![dup,cheap],false,true),
        _=>return Err("unknown".into())
    };
    let mut findings=Vec::new();let mut last_pins=Vec::new();
    for (i,&tool) in tools.iter().enumerate(){
        let (f,pins)=inspect_pinned(tool,&dir,path,&before,&||false)?;
        assert_eq!(f.groups,oracle(path,tool)?);
        findings.push(f);
        if i+1==tools.len(){last_pins=pins;}else{drop(pins);}
        if i==0 && mutate {
            let b=path.join("b"); let stamp=fs::metadata(&b)?.modified()?;
            fs::write(&b,if mode=="appeared" {b"X"} else {b"Y"})?;
            StdFile::options().write(true).open(&b)?.set_modified(stamp)?;
            assert!(draft_inventory(&dir,path)?==before);
        }
    }
    let old_groups_valid=findings.iter().all(|f| f.groups==oracle(path,f.tool).unwrap());
    let bytes_before=BYTES.with(Cell::get);let reads_before=READS.with(Cell::get);
    let status=terminal_pins(&dir,path,&before,&findings,last_pins,&||cancel);
    let bytes_after=BYTES.with(Cell::get);let reads_after=READS.with(Cell::get);
    let err=match status { Ok(pins)=>{assert_eq!(pins.len(),before.len());for f in &findings{assert_eq!(f.groups,oracle(path,f.tool)?);} "ok".to_string()}, Err(e)=>e.to_string()};
    match mode {
        "changed"|"appeared"|"membership"=> {assert!(!old_groups_valid);assert_eq!(err,"duplicate content changed before returning folder inspection");assert_eq!(bytes_after-bytes_before,if mode=="membership" {3} else {2});}
        "cancel"=>{assert!(old_groups_valid);assert_eq!(err,"folder inspection stopped");assert_eq!(bytes_after-bytes_before,0);}
        "unchanged"=>{assert!(old_groups_valid);assert_eq!(err,"ok");assert_eq!(bytes_after-bytes_before,if mode=="membership" {3} else {2});}
        "last"|"cheap"=>{assert!(old_groups_valid);assert_eq!(err,"ok");assert_eq!(bytes_after-bytes_before,0);}
        _=>unreachable!()
    }
    println!("{mode}|old_current={old_groups_valid}|{err}|extra_bytes={}|extra_reads={}",bytes_after-bytes_before,reads_after-reads_before);
    Ok(())
}
fn main()->AgentResult<()> {
    let base=PathBuf::from(std::env::args().nth(1).ok_or("missing scratch parent")?);
    fs::create_dir(&base)?;
    for mode in ["changed","appeared","membership","unchanged","last","cheap","cancel"] {
        let path=base.join(mode);fs::create_dir(&path)?;
        run_case(&path,mode)?;
    }
    fs::remove_dir_all(base)?;
    Ok(())
}
