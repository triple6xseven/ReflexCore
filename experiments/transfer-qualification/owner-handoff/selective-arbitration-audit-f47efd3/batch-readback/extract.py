"""Generate src/lib.rs from the unchanged, identified production digest functions."""
import sys
from pathlib import Path
s=Path(sys.argv[1]).read_text()
body=s[s.index('fn digest_reader('):s.index('fn process(')]
candidate='fn digest_while(' in body
adaptor='digest_while(reader, length, || if stop { active(&reader_stop) } else { Ok(()) })' if candidate else 'digest_reader(reader, length)'
Path('src/lib.rs').write_text(Path('prefix.rs.txt').read_text()+body+'''
fn run(reader: &mut File, length:u64, stop:bool) -> Checked<String> {
    let reader_stop = reader.stop.clone();
    '''+adaptor+'''
}
'''+Path('tests.rs.txt').read_text())
