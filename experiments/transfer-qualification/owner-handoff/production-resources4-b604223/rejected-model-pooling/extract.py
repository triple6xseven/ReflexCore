"""Extract exact API functions from rejected source candidates; no mutation."""
from pathlib import Path
r=Path(__file__).resolve().parent
for name in ('before','after','after-close'):
    s=(r/f'{name}.ps1').read_text()
    a=s.index('function Api(') if name=='before' else s.index('# Read-only inventory requests') if name=='after' else s.index('# Reuse only the Watch')
    b=s.index('function Models(',a)
    (r/f'{name}-api.ps1').write_text(s[a:b])
