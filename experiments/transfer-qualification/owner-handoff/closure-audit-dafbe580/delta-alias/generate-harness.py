import pathlib,sys
source=pathlib.Path(sys.argv[1]).read_text()
metadata=source[source.index('#[derive(Serialize, Deserialize, PartialEq)]'):source.index('#[derive(Serialize, Deserialize)]\n#[serde(deny_unknown_fields)]\nstruct Checkpoint')]
compare=source[source.index('// File IDs are meaningful only within'):source.index('impl Request {')]
tests=source[source.index('    fn observation(entries:'):source.index('    #[test]\n    fn unidentified_aliases_cannot_prove_addition_removal_or_batch_attribution')]
test=pathlib.Path('qualification-test.rs.txt').read_text()
preamble='''#![allow(dead_code)]
use serde::{Deserialize,Serialize};
use serde_json::{json,Value as Json};
use std::collections::{BTreeMap,BTreeSet,HashMap};
type Result<T> = std::result::Result<T,Box<dyn std::error::Error>>;
const MAX_PREVIEW_BYTES:usize=8*1024*1024;
const MAX_PAGE:u32=200;
// Only compare's optional Batch attribution is stubbed for this no-Batch
// qualification. No Windows, scanner, index writer, real filesystem.
struct Effects { binding:String, files:BTreeMap<String,()> }
impl Effects { fn matches(&self,_:&str,_:&Metadata)->bool{false} }
'''
pathlib.Path('harness/src/lib.rs').write_text(preamble+metadata+compare+'#[cfg(test)]\nmod tests{\n use super::*;\n'+tests+test+'\n}')
