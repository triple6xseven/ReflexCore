import pathlib,sys
source=pathlib.Path(sys.argv[1]); dest=pathlib.Path(sys.argv[2])
for which in ('before','after'):
    text=(source/f'{which}.rs').read_text()
    start=text.index('fn packet_exceeds(' if which=='after' else 'fn compact_packet(')
    tail=text[start:]
    # compact_packet is last function in the pinned source/this one-file patch.
    (dest/f'{which}.rs').write_text('use serde_json::json;\n'+tail.replace('fn compact_packet(', 'pub fn compact_packet(').replace('fn packet_exceeds(', 'pub fn packet_exceeds('))
