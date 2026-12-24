from pathlib import Path
import sys
src=Path('task-integrity-base.rs').read_text()
a=src.index('#[derive(' ,src.index('use std::') if 'use std::' in src else 0)
b=src.index('pub(crate) enum Fault')
# Find last derive annotation before exact Fault declaration.
a=src.rfind('#[derive(',0,b)
end=src.index('pub(crate) fn run_id()',b)
fault=src[a:end]
a=src.index('pub(crate) fn fault_of')
b=src.index('// A storage failure blocks success',a)
faultof=src[a:b]
runtime=Path('runtime-patched.rs').read_text()
a=runtime.index('fn verify_postcondition(')
b=runtime.index('pub(super) fn execute(',a)
classify=Path('baseline-classifier.rs.txt').read_text() if sys.argv[1]=='base' else runtime[a:b]
test=Path('qualification-test.rs.txt').read_text()
preamble='''use std::{fmt,error::Error};
type Result<T> = std::result::Result<T,Box<dyn Error>>;
mod task_integrity {
    use super::*;
'''
Path('portable.rs').write_text(preamble+fault+faultof+'}\nuse task_integrity::Fault;\n'+classify+'\n#[cfg(test)] mod tests {\n use super::*;\n'+test+'\n}\n')
