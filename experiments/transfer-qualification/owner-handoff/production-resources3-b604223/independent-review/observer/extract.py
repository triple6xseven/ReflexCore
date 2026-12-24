import pathlib,re,sys
source=pathlib.Path(sys.argv[1]); dest=pathlib.Path(sys.argv[2])
for which in ('before','after'):
    text=(source/f'{which}.rs').read_text()
    text,n=re.subn(r'#\[link\(name\s*=\s*"user32"\)\]\nunsafe extern "system" \{.*?\n\}', 'use crate::provider::{EnumWindows, IsWindowVisible, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, GetWindowRect, GetForegroundWindow};', text, count=1,flags=re.S)
    assert n==1
    text,n=re.subn(r'#\[link\(name\s*=\s*"dwmapi"\)\]\nunsafe extern "system" \{.*?\n\}', 'use crate::provider::DwmGetWindowAttribute;', text,count=1,flags=re.S)
    assert n==1 and '#[link' not in text
    (dest/f'{which}.rs').write_text(text)
