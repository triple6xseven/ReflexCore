"""Source-extracted Linux smoke, using POSIX fixture ownership/identity seam."""
from pathlib import Path
import sys,subprocess,hashlib
root=Path(__file__).parent
src=Path(sys.argv[1]).read_text()
assert 'fn terminal_pins(' in src
# Exact operation functions. Cut at derive before Preview; no serde/model in host seam.
block=src[src.index('fn duplicates('):src.index('#[derive(Deserialize)]\n#[serde(deny_unknown_fields)]\nstruct Preview')]
target=root/'terminal-host.rs'
target.write_text((root/'portable-shim.rs').read_text()+'\n'+block+'\n'+(root/'terminal-driver.rs').read_text())
cmd=sys.argv[2:]; exe=root/'terminal-host'
subprocess.run(cmd+['-O','--edition','2021',str(target),'-o',str(exe)],check=True)
subprocess.run([str(exe),str(root/'fixture-run')],check=True)
