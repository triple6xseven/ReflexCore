# Extraction of exact host-independent decision prefix. Windows APIs are not
# emulated: the fake terminal records whether control reached that boundary.
from pathlib import Path
import sys
s=Path(sys.argv[1]).read_text()
name=s[s.index('fn safe_name('):s.index('pub(super) fn relative(')]
target=s[s.index('pub(super) fn target('):s.index('#[derive(Clone, Copy, Debug, PartialEq, Eq)]')].replace('pub(super) fn target', 'fn target')
body=s[s.index('    fn rename_open_file('):s.index('        let size = std::mem::size_of::<FILE_RENAME_INFO>()')]
body=body.replace('.as_os_str().encode_wide()', '.to_string_lossy().encode_utf16()')
Path('harness.rs').write_text('''use std::{ffi::OsStr, io, path::{Path, PathBuf}};
fn invalid() -> io::Error { io::ErrorKind::InvalidInput.into() }
struct Directory { path: PathBuf }
impl Directory {
 fn local(path: &Path) -> io::Result<Self> {
    // Modeled ordinary, already verified local parent. No host behavior claim.
    if !path.is_absolute() { return Err(invalid()); }
    Ok(Self { path: path.into() })
 }
}
struct StagedFile { path: PathBuf, boundary: Vec<(Vec<u16>, bool)> }
''' + name+target+'\nimpl StagedFile {\n'+body+'''
        self.boundary.push((name, replace));
        Ok(())
    }
}
#[cfg(test)]
mod tests {
 use super::*;
 fn stage(parent: &Path) -> StagedFile { StagedFile {path: parent.join("stage.tmp"), boundary: Vec::new()} }
 #[test]
 fn short_and_long_adjacent_are_admitted() {
    for leaf in ["root".to_string(),"a".repeat(245)] {
      let parent = Path::new("/owned/fixtures").join(leaf);
      let output = parent.join("result.txt");
      let mut s=stage(&parent);
      s.rename_open_file(&output,false).unwrap();
      assert_eq!(s.boundary.len(),1);
      assert_eq!(s.boundary[0].1,false);
      s.rename_open_file(&parent.join("subject-cache.bin"),true).unwrap();
      assert_eq!(s.boundary.len(),2);
      assert_eq!(s.boundary[1].1,true);
    }
 }
 #[test]
 fn long_redirect_and_bad_leaf_are_refused() {
    let parent=Path::new("/owned/fixtures").join("a".repeat(245));
    let mut s=stage(&parent);
    for output in [parent.join("other").join("result.txt"), parent.join("bad. ")] {
      assert!(output.to_string_lossy().encode_utf16().count()>=260);
      assert!(s.rename_open_file(&output,false).is_err());
    }
    assert!(s.boundary.is_empty());
 }
 #[test]
 fn short_redirect_refused_before_native_effect() {
    let parent=Path::new("/owned/fixtures/root");
    let mut s=stage(parent);
    let output=parent.join("other/result.txt");
    assert!(output.to_string_lossy().encode_utf16().count()<260);
    let result=s.rename_open_file(&output,false);
    assert!(result.is_err(), "short redirect reached modeled native boundary {} time(s)",s.boundary.len());
    assert!(s.boundary.is_empty());
 }
 #[test]
 fn short_invalid_leaf_refused_before_native_effect() {
    let parent=Path::new("/owned/fixtures/root");
    let mut s=stage(parent);
    for leaf in ["bad. ","CON.txt","data:alternate"] {
      let output=parent.join(leaf);
      assert!(output.to_string_lossy().encode_utf16().count()<260);
      assert!(s.rename_open_file(&output,false).is_err(),"invalid leaf {leaf} reached modeled native boundary {} time(s)",s.boundary.len());
    }
    assert!(s.boundary.is_empty());
 }
}
''')
