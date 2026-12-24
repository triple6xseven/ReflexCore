// Host portability seam: use actual Linux directory entries and metadata
// rather than Windows GetFileInformationByHandleEx records. The tested
// materialization/guards and recursive scan walker are source-extracted.
pub struct Entries {fd:File,reader:Option<fs::ReadDir>}
impl Entries{
    pub fn new(fd:File)->Self{Self{fd,reader:None}}
    pub fn handle(&self)->&File{&self.fd}
    pub fn next(&mut self,path:&Path)->io::Result<Option<Child>>{
        if self.reader.is_none(){self.reader=Some(host::read_dir(path)?)}
        loop {
            let Some(entry)=self.reader.as_mut().unwrap().next().transpose()? else{return Ok(None)};
            let name=match entry.file_name().into_string(){Ok(s)=>s,Err(_)=>return Ok(Some(Child::Skipped))};
            let metadata=match host::metadata(&entry.path()){Ok(m)=>m,Err(_)=>return Ok(Some(Child::Skipped))};
            let raw=Native::capture(&metadata);
            host::maybe_replace(path,&name)?;
            if let Some(child)=native(name,raw)?{return Ok(Some(child))}
        }
    }
}
pub fn open_directory(path:&Path)->io::Result<File>{host::open_directory(path)}
