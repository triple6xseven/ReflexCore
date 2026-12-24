# Copy exact production functions plus only minimal compile imports and wrappers.
from pathlib import Path
import sys
root=Path(sys.argv[1])
dest=Path(sys.argv[2])
def extract(text, start, end):
    return text[text.index(start):text.index(end,text.index(start))]
original=(root/'old-experience.rs').read_text()
patched=(root/'src/skill_registry/experience.rs').read_text()
admission=(root/'src/skill_registry/admission.rs').read_text()
norm=extract(admission,'pub(crate) fn normalize_lines(', '\npub(crate) fn trusted_fixture(')
chunks=[extract(s,'fn implementation()','\n#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]') for s in (original,patched)]
for sub in ['valid','missing','modified','crlf']:
    # Local fixture only; exact embedded bytes, except deliberate missing section anchor.
    src=dest/sub/'src'
    (src/'skill_registry').mkdir(parents=True,exist_ok=True)
    (src/'uia_actions').mkdir(exist_ok=True)
    (dest/sub/'tools').mkdir(exist_ok=True)
    for name in ['saved_text.rs','../flow.rs','../local_files.rs','../task_integrity.rs','../observer.rs',
                 '../uia_actions.rs','../uia_actions/session.rs','../../tools/ReflexCore-Fixture.ps1']:
        source=root/'src/skill_registry'/name
        target=src/'skill_registry'/name
        b=source.read_bytes()
        if sub=='missing' and name=='../flow.rs':
            assert b.count(b'struct FlowLock')==1
            b=b.replace(b'struct FlowLock',b'struct MissingFlowLock')
        if sub=='modified' and name=='saved_text.rs':
            b += b'\n// owned synthetic changed code input\n'
        if sub=='crlf':
            b=b.replace(b'\r\n',b'\n').replace(b'\n',b'\r\n')
        target.write_bytes(b)
    for f,chunk in zip(['before.rs','after.rs'],chunks):
        (src/'skill_registry'/f).write_text('use crate::Result;\nuse sha2::{Digest, Sha256};\n'+chunk+
            '\npub(super) fn key()->Result<String>{implementation()}\n')
(dest/'normalize.rs').write_text(norm)
