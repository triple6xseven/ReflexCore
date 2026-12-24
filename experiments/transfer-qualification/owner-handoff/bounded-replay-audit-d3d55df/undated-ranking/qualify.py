"""Generate a host-only SQLite ranking fixture from the pinned production sources."""
from pathlib import Path
import argparse, re, subprocess

BASE = "d3d55df1daa354382b0588237f1b29afb360080b"
AGENT = "src/file_intelligence/agent.rs"

def generate(repo, out):
    def source(path):
        return subprocess.check_output(["git", "-C", str(repo), "show", f"{BASE}:{path}"]).decode()
    out.mkdir(parents=True, exist_ok=False)
    before = source(AGENT)
    src = out / "src"
    src.mkdir()
    raw = out / "checkout"
    for path in (AGENT, "ui/AgentIndexedSearch.cs"):
        p = raw / path
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_bytes(subprocess.check_output(["git", "-C", str(repo), "show", f"{BASE}:{path}"]))
    subprocess.run(["git", "apply", "--check", str(Path(__file__).with_name("undated-ranking.patch").resolve())], cwd=raw,check=True)
    subprocess.run(["git", "apply", str(Path(__file__).with_name("undated-ranking.patch").resolve())], cwd=raw,check=True)
    after = (raw / AGENT).read_text()
    ui = (raw / "ui/AgentIndexedSearch.cs").read_text()
    guard = ui.split('case "undated"',1)[1].split('break;',1)[0]
    assert 'file == null && result.total == null' in guard and 'pendingReveal' not in guard
    for s in [before, after]:
        assert 'current_time()?;\n    check_preview(&cancel, deadline)?;' in s
        assert 'if final_scope.root_volume != scope.root_volume || final_scope.root_file != scope.root_file' in s
    scan = source("src/file_intelligence/scan_walk.rs")
    assert 'self.files += 1;\n                if observed.size.is_none()' in scan
    win = source("src/file_intelligence/windows.rs")
    assert 'modified: milliseconds(entry.LastWriteTime)' in win
    sqlite = source("src/file_intelligence/store.rs")
    schema = sqlite[sqlite.index('const SCHEMA: &str'):].split('\n";',1)[0]+'\n";'
    constants = '\n'.join(re.findall(r'^const ENTRY_(?:COLUMNS|TABLES):.*;$', source('src/file_intelligence.rs'), re.M))
    assert constants.count('const ENTRY_')==2
    tick = re.search(r'pub\(super\) fn milliseconds\(ticks: i64\).*?\n}', win, re.S)[0].replace('pub(super) ', '')
    epoch = re.search(r'const FILETIME_UNIX_MS:.*?;',win)[0]
    prelude = '''use rusqlite::{Connection,Row,params};
type Result<T> = std::result::Result<T,Box<dyn std::error::Error>>;
struct Entry(i64); struct Scope {id:i64}
fn entry_row(row:&Row, _: &Scope)->rusqlite::Result<Entry>{Ok(Entry(row.get(0)?))}
type Output=(Option<u64>, &'static str, Option<i64>);
'''
    def module(name,s, candidate):
        body = s[s.index('enum LogRank {'):s.index('fn largest_log(')]
        unknown = 'LogRank::UnknownDayMembership=>"undated",' if candidate else ''
        n = 'n' if candidate else 'Some(n)'
        return f'mod {name} {{use super::*;\n{body}\npub fn read(tx:&rusqlite::Transaction)->Result<Output>{{let(n,r)=rank_logs(tx,&Scope{{id:1}},&(10..20))?; let id=if let LogRank::Candidate(Entry(id))=&r{{Some(*id)}}else{{None}};Ok(({n},match r{{{unknown}LogRank::None=>"none",LogRank::Tie=>"tie",LogRank::Unconfirmed=>"unconfirmed",LogRank::Candidate(_)=>"candidate"}},id))}}\n}}\n'
    rust = prelude+schema+'\n'+constants+'\n'+tick+'\n'+epoch+'\n'+module('before',before,False)+module('after',after,True)+Path(__file__).with_name('cases.rs').read_text()
    (src/'main.rs').write_text(rust)
    (out/'Cargo.toml').write_text('[package]\nname="undated-rank-qualification"\nversion="0.1.0"\nedition="2021"\n[dependencies]\nrusqlite={version="=0.43.0",features=["bundled","hooks"]}\n')
if __name__ == "__main__":
    p=argparse.ArgumentParser();p.add_argument('repo',type=Path);p.add_argument('out',type=Path);a=p.parse_args()
    generate(a.repo.resolve(),a.out.resolve())
