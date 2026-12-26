mod dev_context {
  pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
  fn git(args: &[&str]) -> Result<Vec<u8>> {
    let result = std::process::Command::new("git").args(args).output()?;
    if !result.status.success() { return Err("Repository observation unavailable".into()); }
    Ok(result.stdout)
  }
  mod engineering_memory {
    use super::{git, Result};
    pub(super) mod repository_knowledge;
    pub(super) fn valid_topic(topic: &str) -> bool {
       !topic.is_empty() && topic.len() <= 64 && topic.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b,b'-'|b'_'))
    }
    fn ancestry(base:&str,head:&str)->bool {
       std::process::Command::new("git").args(["merge-base","--is-ancestor",base,head]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok_and(|s|s.success())
    }
  }
  pub fn lookup(scope:&str, query:&str)->Result<Vec<serde_json::Value>> {
    let head=String::from_utf8(git(&["rev-parse","HEAD"])?)?;
    let common=String::from_utf8(git(&["rev-parse","--path-format=absolute","--git-common-dir"])?)?;
    engineering_memory::repository_knowledge::lookup(std::path::Path::new(common.trim()), head.trim(),scope,query,true)
  }
}
fn main()->dev_context::Result<()> {
    let v=std::env::args().skip(1).collect::<Vec<_>>();
    if v.len()!=2 || !matches!(v[0].as_str(),"bridge"|"mcp"|"universal"){return Err("scope and query required".into())}
    println!("{}",serde_json::to_string(&dev_context::lookup(&v[0],&v[1])?)?);
    Ok(())
}
