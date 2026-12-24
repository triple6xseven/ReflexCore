"""Extract the exact inspected source functions to an isolated portable harness."""
from pathlib import Path
import sys
if len(sys.argv)!=4:raise SystemExit('usage: extract.py BASELINE_RS CANDIDATE_RS OUTPUT_SRC')
out=Path(sys.argv[3]);out.mkdir()
fixture=Path(__file__).with_name('fixture.rs.txt')
(out/'main.rs').write_bytes(fixture.read_bytes())
for suffix,filename in zip(('before','after'),sys.argv[1:3]):
    code=Path(filename).read_text()
    prefix=code[code.index('struct DirectoryRow'):code.index('pub(super) fn apply(')]
    prefix=prefix.replace('fn expand_events(', 'pub(super) fn expand_events(')
    if suffix=='after':prefix+=code[code.index('fn check_cancel('):code.index('fn prior_children(')]
    (out/(suffix+'.rs')).write_text('use super::*;\nuse std::collections::BTreeMap;\n'+prefix)
