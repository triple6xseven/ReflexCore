"""Compile the exact managed receipt consumer without WPF, not Studio."""
from pathlib import Path
import hashlib,sys
source,target=map(Path,sys.argv[1:3])
b=source.read_bytes()
assert hashlib.sha1(f'blob {len(b)}\0'.encode()+b).hexdigest()=='0b24100b512e9767c27f22773155d3d7a1dc14c0'
s=b.decode();s=s[:s.index('public sealed partial class StudioWindow')]
s='\n'.join(line for line in s.splitlines() if not line.startswith('using System.Windows') and not line.startswith('using Forms ='))
target.write_text(s+'\n')
