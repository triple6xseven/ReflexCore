"""Generate harness from pinned source and exact projection/vocab helpers."""
from pathlib import Path
import sys
d=Path(__file__).resolve().parent
s=(d/'before.rs').read_text()
a=(d/'after-projection.rs').read_text()
b=(d/('after-vocab.rs' if len(sys.argv)>1 and sys.argv[1]=='line' else 'after-chunk.rs')).read_text()
v=(d/'verify-sha256.rs.txt').read_text()
# Extract exact original projection and vocab parse expressions.
p=s[s.index('                let mut data = Vec::with_capacity(bytes as usize);'):s.index('            }\n            pins.push')]
p=p.replace('                projection = data[120..]', '                let projection = data[120..]')
text='''use std::{io::Read,fs::File,collections::HashMap};
type Checked<T>=Result<T,&'static str>;
const MISSING:&str="Subject matching unavailable. Install or repair the verified local image model.";
pub fn read_projection_before(reader:&mut impl Read)->Checked<Vec<f32>>{
    let bytes=1572984u64;
'''+p+'\nOk(projection)\n}\n'
p=s[s.index('        let vocab = vocab\n'):s.index('        check()?;\n        // Never cycle')]
text+='pub fn vocab_before(mut reader:impl Read)->Checked<HashMap<Box<str>,i64>>{\nlet mut vocab=String::new();\nreader.read_to_string(&mut vocab).map_err(|_|MISSING)?;\n'+p+'Ok(vocab)\n}\n'
for source,name,stop in [(a,'read_projection','pub(crate) struct Package'),(b,'read_vocab','pub(crate) struct Package')]:
    p=source[source.index('fn '+name):source.index(stop,source.index('fn '+name))]
    if name=='read_projection' and 'fn read_vocab' in p:p=p[:p.index('fn read_vocab')]
    text+='pub '+p
text+=v
start=a.index('    #[test]\n    fn pinned_projection_decoder_retains_exact_bits_and_length_bound()')
end=a.index('    #[test]', start+12)
text+='\n#[cfg(test)] mod production_test { use super::*;\n'+a[start:end]+'}\n'
(d/'harness'/'src'/'extracted.rs').write_text(text)
