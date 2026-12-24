#!/usr/bin/env python3
from pathlib import Path

def lines(path,start,end):
 return '\n'.join(Path(path).read_text().splitlines()[start-1:end])+'\n'

# Exact source slices. Only include PNG/JPEG/WebP decode, scaling and
# receipt verification; no transport, UI, DPAPI, Windows path opener.
media='use super::*;\n'+lines('browser-media.base.rs',26,27)+lines('photo.base.rs',6,47)+lines('photo.base.rs',129,162)
Path('thumbnail-check/src/media.rs').write_text(media)
image=lines('batch.base.rs',83,215)+'}\n'
thumb=lines('thumbnail.rs',3,101)+lines('thumbnail.rs',122,199)+lines('thumbnail.rs',222,263)
Path('thumbnail-check/src/lib.rs').write_text(Path('thumbnail-harness.prefix.rs').read_text()+'\n'+image+'\nmod thumbnail {\n'+thumb+Path('thumbnail-harness.tests.rs').read_text()+'\n}\n')
