#!/usr/bin/env python3
"""Extract exact Journal declaration from input; use narrow lock/File stand-ins."""
import argparse
import pathlib
import re

p=argparse.ArgumentParser()
p.add_argument('source',type=pathlib.Path)
p.add_argument('output',type=pathlib.Path)
args=p.parse_args()
match=re.search(r'^pub\(super\) struct Journal \{[^}]+\}',args.source.read_text(),re.M)
assert match, 'Journal declaration missing'
assert set(re.findall(r'^    (\w+):', match.group(), re.M))=={'dir','_lock','head'}, 'Unexpected field contract'
base=pathlib.Path(__file__).parent
args.output.write_text((base/'journal-harness.prefix.rs').read_text()+'\n'+match.group()+'\n'+(base/'journal-harness.suffix.rs').read_text())
