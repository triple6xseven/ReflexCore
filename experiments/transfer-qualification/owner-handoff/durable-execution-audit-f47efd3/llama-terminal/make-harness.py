from pathlib import Path
import sys
src=Path('task-integrity-base.rs').read_text()
start=src.rfind('#[derive(',0,src.index('pub(crate) enum Fault'))
end=src.index('pub(crate) fn run_id()',start)
fault=src[start:end]
a=src.index('pub(crate) fn with_evidence<T>')
b=src.index('pub(crate) fn write_goal_receipt',a)
preserve=src[a:b]
s=Path('llama-patched.rs').read_text()
a=s.index('fn terminal_reply<T>')
b=s.index('pub(crate) fn inspect(',a)
reply=Path('baseline-terminal.rs.txt').read_text() if sys.argv[1]=='base' else s[a:b]
src2=Path('llama-base.rs').read_text()
a=src2.index('fn classify(bytes:')
b=src2.index('pub(crate) fn inspect(',a)
classifier=src2[a:b]
a=src2.index('    #[test]\n    fn bounded_strict_choices')
b=src2.index('    #[test]\n    fn identity_stop',a)
original_test=src2[a:b]
tests=Path('qualification-tests.rs.txt').read_text()
preamble='''use std::{fmt,error::Error};
type Result<T> = std::result::Result<T,Box<dyn Error>>;
mod task_integrity {use super::*;
'''
Path('portable.rs').write_text(preamble+fault+preserve+'}\n'+reply+classifier+'\n#[cfg(test)] mod tests {\n use super::*;\n'+original_test+tests+'\n}')
