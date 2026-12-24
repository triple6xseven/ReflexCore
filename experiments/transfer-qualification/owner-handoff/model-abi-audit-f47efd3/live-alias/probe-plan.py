import sqlite3,time
from pathlib import Path
queries={k:Path(k+'.sql').read_text() for k in ['prior','targeted','targeted-cte']}
schema=Path('store.base.rs').read_text().split('const SCHEMA: &str = "',1)[1].split('";',1)[0]
c=sqlite3.connect(':memory:');c.executescript(schema);c.executescript('''
CREATE INDEX entry_parent_extension ON entry(scope,parent,extension);
CREATE INDEX entry_directory_parent ON entry(parent);
INSERT INTO scope(id,root,generation,files,dirs,skipped,coverage,scanned_ms,elapsed_ms,logical) VALUES(1,'root1',1,0,0,0,'complete',1,0,0),(2,'root2',1,0,0,0,'complete',1,0,0);
INSERT INTO directory(id,scope,relative,path_key) VALUES(1,1,'tiny','tiny'),(2,1,'quiet','quiet'),(3,1,'wide','wide'),(4,1,'empty','empty'),(5,1,'tiny\\nested','tiny\\nested'),(6,1,'tiny-other','tiny-other'),(7,2,'tiny','tiny');
INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,attributes,file_id) VALUES(1,1,'a','A','BIN',0,0,'alias'),(1,2,'b','B','BIN',0,0,'alias'),(1,5,'n','N','BIN',0,0,'nested'),(1,2,'p','P','BIN',0,0,'nested'),(1,6,'x','X','BIN',0,0,'adjacent'),(1,2,'y','Y','BIN',0,0,'adjacent'),(2,7,'other','OTHER','BIN',0,0,'lonely'),(1,1,'lonely','LONELY','BIN',0,0,'lonely');
''')
c.executemany("INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,attributes,file_id,size) VALUES(1,?,?,?,'BIN',0,0,?,?)",((3 if i<249990 else 2,f'f{i}',f'F{i}',f'id{i:08}',i%103) for i in range(999990)))
c.commit();print('entries',c.execute('select count(*) from entry').fetchone()[0]);print('SQLite',sqlite3.sqlite_version)
for tree in ['tiny','empty','wide','quiet']:
 args=(1,1,tree,tree+'\\',tree+']',2049)
 expected=None
 for name in ['prior','targeted','targeted-cte']:
  q=queries[name];plan=c.execute('EXPLAIN QUERY PLAN '+q,args).fetchall(); t=time.perf_counter(); result=c.execute(q,args).fetchall(); ms=(time.perf_counter()-t)*1000
  if expected is None: expected=set(result)
  assert expected==set(result),(tree,name,result[:5],expected)
  print(tree,name,round(ms,2),len(result),[r[-1] for r in plan])
