from pathlib import Path
d=Path(__file__).resolve().parent
s=(d/'after.cs').read_text()
a=s.index('        const int ToolResponseChars');b=s.index('        void Call(',a)
q=(d/'qualify.cs').read_text().replace('/* METHODS */',s[a:b])
(d/'generated.cs').write_text(q)
