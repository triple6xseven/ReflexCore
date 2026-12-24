"""Extract the production SHA loop. Provide a counting Read+Seek around a generated file."""
from pathlib import Path
import sys
source,subject,dest=map(Path,sys.argv[1:])
h=Path(__file__).parent
text=source.read_text()
begin=text.index("pub(crate) fn verify_sha256(")
end=text.index("pub(super) fn open(path:",begin)
digest=text[begin:end]
rank=subject.read_text()
new="pub(crate) fn verify_sha256_readback(" in digest
if new:
    assert "job.publication_while(miss.then_some(BYTE_LIMIT)" in rank and "if let Some(data) = encoded_input {" in rank
    bridge="verify_sha256_readback(file, bytes, sha, BAD, miss.then_some(cap), check)"
else:
    # The full source bound is exercised at the caller; older loop's second
    # read has no Stop check and includes its own length comparison.
    a=rank.index("let mut data = Vec::with_capacity(job.bytes as usize);")
    b=rank.index("active(stop)?;",a)
    access=rank[a:b].strip().replace("job.bytes","bytes").replace("unavailable.push(&job.id);","").replace("continue;","return Err(BAD);")
    bridge="verify_sha256(file,bytes,sha,BAD,check)?; if !miss {return Ok(None)} if bytes > cap {return Err(BAD)}\n"+access+"\nOk(Some(data))"
out=(h/"fixture.rs.txt").read_text().replace("/*sha_loop*/",digest).replace("/*rank_bridge*/",bridge)
dest.write_text(out)
