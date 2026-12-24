"""Generate phase wrappers around exact source snippets from the pinned files."""
import pathlib,sys
before,after,out=[pathlib.Path(x) for x in sys.argv[1:]]
b=before.read_text();a=after.read_text()
p=b[b.index('fn private<T>'):b.index('\n#[derive(Serialize',b.index('fn private<T>'))]
i=b.index('        let mut bytes = Sha256::digest(&payload).to_vec();',b.index('pub(super) fn commit'))
j=b.index('        disposition(&stage.file, false)?;',i)
before_phase=b[i:j]
i=a.index('fn verify_envelope(');j=a.index('\npub(super) struct Journal',i)
after_helpers=a[i:j]
i=a.index('        write_envelope(&mut stage.file, &payload)?;',a.index('pub(super) fn commit'))
j=a.index('        disposition(&stage.file, false)?;',i)
after_phase=a[i:j]
# Extract the original exact readback statements separately for real corruption
# injection. Deadline check is kept in the full phase wrappers.
i=before_phase.index('        let mut check = Vec::new();')
j=before_phase.index('        if bytes != check ||',i)
old_read=before_phase[i:j]
# For portable test reuse, expose exact helper from candidate's source without
# altering its body.
after_helpers=after_helpers.replace('fn verify_envelope(', 'pub(super) fn verify_envelope(',1)
header='use super::*;\n'+p+'\n'
body=header+'pub(super) fn full(stage:&mut Stage,payload:&[u8],time:u64,deadline:u64)->Checked<()> {\n'+before_phase+'    Ok(())\n}\n'
body+='pub(super) fn readback(stage:&mut Stage,payload:&[u8])->Checked<()> {\n    let mut bytes = Sha256::digest(&payload).to_vec();\n    bytes.extend_from_slice(&payload);\n'+old_read+'    if bytes != check { return Err(UNAVAILABLE); }\n    Ok(())\n}\n'
(out/'old.rs').write_text(body)
body=header+after_helpers+'\npub(super) fn full(stage:&mut Stage,payload:&[u8],time:u64,deadline:u64)->Checked<()> {\n'+after_phase+'    Ok(())\n}\n'
body+='pub(super) fn readback(stage:&mut Stage,payload:&[u8])->Checked<()> {\n    let checksum: [u8;32] = Sha256::digest(payload).into();\n    verify_envelope(&mut stage.file,&checksum,payload)\n}\n'
# Exact new regression test copied too.
i=a.index('#[cfg(test)]\n#[test]\nfn streamed_envelope_checks')
j=a.index('\n#[cfg(test)]\n#[test]\nfn restart_selects',i)
body+=a[i:j]
(out/'new.rs').write_text(body)
