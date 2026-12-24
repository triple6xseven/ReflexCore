"""Reproduce the exact portable semantic resolver and registry metadata.

The original test module uses the full Windows project; this standalone harness
drops only that module and adds pure test adapters. It never invokes an effect.
"""
import argparse,hashlib,pathlib,re
P=pathlib.Path
def digest(b):return hashlib.sha256(b).hexdigest()
WRAPPER='''
pub(super) fn phrases() -> Vec<(Operation,String)> {
    let mut out=Vec::new();
    for skill in SKILLS {
        let Some(v)=vocabulary(skill.operation) else { continue; };
        if skill.operation==Operation::PreviewShelfPng {
            for (frames,names) in [(PNG_EN,v.aliases_en),(PNG_RU,v.aliases_ru)] {
                for frame in frames {for name in names {for punct in ["",".","!","?"] {
                    out.push((skill.operation,format!("{}{}",frame.replace("{item}",name),punct)));
                }}}
            }
        } else {
            for alias in v.aliases_en.iter().chain(v.aliases_ru) {
                for verb in ["find ","show ","list ","найди ","покажи ","выведи ","перечисли ","group ","сгруппируй "] {
                    if (verb=="group "||verb=="сгруппируй ") && skill.operation!=Operation::FindDuplicateContent {continue}
                    for article in ["","the "] {for suffix in [""," in this folder"," here"," в этой папке"," здесь"," тут"] {
                        for punct in ["",".","!","?"] {out.push((skill.operation,format!("{verb}{article}{alias}{suffix}{punct}")));}
                    }}
                }
            }
            for q in v.questions { for punct in ["",".","!","?"] {out.push((skill.operation,format!("{q}{punct}")));}}
        }
    }
    out
}
pub(super) fn negatives() -> Vec<&'static str> {
    SKILLS.iter().filter_map(|s|vocabulary(s.operation)).flat_map(|v|v.negative_examples.iter().copied()).collect()
}
'''
def semantic(path):
    s=path.read_text();i=s.index('\n#[cfg(test)]\nmod tests')
    src=s[:i]
    start=s.index('    if brief.len() > 768',s.index('pub(crate) fn resolve'))
    end=s.index('    let phrase =',start)
    return src+'\npub(super) fn normalized_output(brief:&str)->Option<String>{\n'+s[start:end]+'    Some(text.to_string())\n}\n'+WRAPPER
def registry(path,saved_path):
    s=path.read_text()
    i=s.index('#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]')
    j=s.index('impl Skill {',i)
    types=s[i:j]
    i=s.index('const fn folder_inspection(');j=s.index('pub(crate) fn plan(',i)
    static=s[i:j]
    # Add an inert synthetic duplicate only for the separate ambiguity test;
    # normal build retains all twelve exact real metadata entries.
    pos=static.rindex('];')
    extra='''    #[cfg(feature="duplicate")]
    folder_inspection("test.duplicate", "Synthetic", "synthetic", Operation::FindEmpty),
'''
    static=static[:pos]+extra+static[pos:]
    saved=saved_path.read_text()
    match=re.search(r'(?:pub(?:\([^)]*\))?\s+)?const ID: &str = ("[^"]+");',saved)
    if not match:raise ValueError('saved-text ID missing')
    return 'use serde::Serialize;\nmod saved_text { pub const ID: &str = '+match.group(1)+'; }\n'+types+static
if __name__=='__main__':
    p=argparse.ArgumentParser()
    for flag in ('base','candidate','registry','saved','out'):p.add_argument('--'+flag,type=P,required=True)
    a=p.parse_args()
    for name,file in [('before',a.base),('after',a.candidate),('registry',a.registry)]:
        src=registry(file,a.saved) if name=='registry' else semantic(file)
        out=a.out/f'{name}.rs';out.write_text(src)
        print(name,digest(file.read_bytes()),digest(out.read_bytes()))
