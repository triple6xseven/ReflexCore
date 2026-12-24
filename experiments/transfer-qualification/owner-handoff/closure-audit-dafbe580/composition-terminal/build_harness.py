"""Generate standalone source from exact audited implementation sections.
Only I/O adapter/fixture stubs reside in harness_prefix/suffix. The entire
execute_owned_copy function, Plan::check/boundary, stop check, constants and
receipt fields come from the supplied source (serde derive removed in harness).
"""
from pathlib import Path
import sys, hashlib
root=Path(__file__).parent
src=Path(sys.argv[1]).read_text()
def section(start,end):
    at=src.index(start); stop=src.index(end,at+len(start));return src[at:stop]
def function(start):
    at=src.index(start)
    # All selected functions have balanced braces. Scope includes nested Rust
    # blocks and uses no unmatched braces in strings.
    brace=src.index("{",at)
    # The signature for boundary includes no braces; verify exact unique.
    depth=0
    for i,c in enumerate(src[brace:],brace):
        if c=="{":depth+=1
        if c=="}":
            depth-=1
            if depth==0:return src[at:i+1]
    raise ValueError(start)
boundary=section("#[derive(Clone, Copy, PartialEq, Debug)]\nenum Boundary","// Present only for approved")
receipt=section("#[derive(Default, serde::Serialize)]\npub(crate) struct OwnedCopyReceipt","pub(crate) fn execute_owned_copy")
receipt=receipt.replace("#[derive(Default, serde::Serialize)]","#[derive(Default, Debug)]")
constants=section('const OWNED_COPY_NAME:','fn check_stop_since')
exec_fn=section("pub(crate) fn execute_owned_copy(", "#[cfg(test)]\n#[test]\nfn guarded_owned_copy")
print((root/'harness_prefix.rs').read_text())
print(boundary)
print(receipt)
print(constants)
print(function("fn check_stop_since("))
print("impl Plan {")
print(function("    fn boundary("))
print(function("    fn check(&self, index: usize)"))
print("}")
print(exec_fn)
print((root/'harness_suffix.rs').read_text())
