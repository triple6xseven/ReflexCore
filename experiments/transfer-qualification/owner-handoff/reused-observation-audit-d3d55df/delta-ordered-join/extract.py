"""Extract the actual compare path from two supplied copies; no original repo mutation."""
from pathlib import Path
import sys
a,b=map(Path,sys.argv[1:3])
def part(p):
 s=p.read_text()
 return s[s.index('struct Effects {'):s.index('impl BatchRequest {')] + s[s.index('impl Effects {'):s.index('fn valid_name(')] + s[s.index('#[derive(Serialize, Deserialize, PartialEq)]'):s.index('#[derive(Serialize, Deserialize)]\n#[serde(deny_unknown_fields)]\nstruct Checkpoint')] + s[s.index("struct Object<'a>"):s.index('impl Request {')]
here=Path(__file__).parent
out=Path('src');out.mkdir(exist_ok=True)
for name,p in [('before',a),('after',b)]:
 (out/(name+'.rs')).write_text('use super::*;\n'+part(p)+(here/'adapter.rs.txt').read_text())
# Compile the candidate's actual native join regression in the portable crate too.
s=b.read_text();start=s.index('    fn observation(entries:');end=s.index('    #[test]\n    fn exact_names_and_identities',start)
with (out/'after.rs').open('a') as f:f.write('\n#[cfg(test)] mod regression {use super::*;\n'+s[start:end]+'}\n')
(out/'main.rs').write_text((here/'driver.rs.txt').read_text())
