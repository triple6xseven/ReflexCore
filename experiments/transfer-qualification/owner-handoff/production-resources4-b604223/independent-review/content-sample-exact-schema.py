"""Independent exact SQL-row comparison for benign owned in-memory fixtures."""
import sqlite3,random,time,statistics,json
r=random.Random(631271)
SCHEMA='''
CREATE TABLE scope(
  id INTEGER PRIMARY KEY AUTOINCREMENT, root TEXT NOT NULL UNIQUE,
  root_volume TEXT, root_file TEXT, generation INTEGER NOT NULL,
  files INTEGER NOT NULL, dirs INTEGER NOT NULL, skipped INTEGER NOT NULL,
  coverage TEXT NOT NULL CHECK(coverage IN ('complete','partial')),
  scanned_ms INTEGER NOT NULL, elapsed_ms INTEGER NOT NULL,
  logical INTEGER NOT NULL, previous_logical INTEGER
);
CREATE TABLE directory(
  id INTEGER PRIMARY KEY, scope INTEGER NOT NULL REFERENCES scope(id) ON DELETE CASCADE,
  relative TEXT NOT NULL, path_key TEXT NOT NULL,
  logical INTEGER NOT NULL DEFAULT 0, files INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX directory_scope ON directory(scope);
CREATE TABLE entry(
  id INTEGER PRIMARY KEY, scope INTEGER NOT NULL REFERENCES scope(id) ON DELETE CASCADE,
  parent INTEGER NOT NULL REFERENCES directory(id) ON DELETE CASCADE,
  name TEXT NOT NULL, name_key TEXT NOT NULL, extension TEXT NOT NULL,
  is_directory INTEGER NOT NULL, size INTEGER, created INTEGER, modified INTEGER,
  attributes INTEGER NOT NULL, file_id TEXT
);
CREATE INDEX entry_name ON entry(scope, name_key);
CREATE INDEX entry_size ON entry(scope, size DESC);
CREATE INDEX entry_directory_parent ON entry(parent);'''
COLS='e.id,e.name,d.relative,e.is_directory,e.extension,e.size,e.created,e.modified,e.attributes,e.file_id,d.relative'
TABLES='FROM entry e JOIN directory d ON d.id=e.parent AND d.scope=e.scope'
def old(db,scope):return db.execute(f"SELECT {COLS} {TABLES} WHERE e.scope=? AND NOT e.is_directory AND e.extension IN ('TXT','MD') ORDER BY e.id LIMIT ?",(scope,17)).fetchall()
def collect(db,scope,tables,cutoff):
    bound=' AND e.id<?2' if cutoff is not None else ''
    return db.execute(f"SELECT {COLS} {tables} WHERE e.scope=?1 AND NOT e.is_directory AND e.extension IN ('TXT','MD'){bound} ORDER BY e.id LIMIT ?3",(scope,cutoff,17)).fetchall()
def candidate(db,scope,files):
    if files>=4096:
        row=db.execute('SELECT id FROM entry ORDER BY id LIMIT 1 OFFSET ?', (8192,)).fetchone();cutoff=row[0] if row else None
        prefix=collect(db,scope,'FROM entry e NOT INDEXED CROSS JOIN directory d ON d.id=e.parent AND d.scope=e.scope',cutoff)
        if cutoff is None or len(prefix)==17:return prefix
        if db.execute("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='index' AND name='entry_parent_extension')").fetchone()[0]:
            return collect(db,scope,'FROM entry e INDEXED BY entry_parent_extension CROSS JOIN directory d ON d.id=e.parent AND d.scope=e.scope',None)
    return collect(db,scope,TABLES,None)

def fixture(n,style,index):
    db=sqlite3.connect(':memory:');db.executescript(SCHEMA)
    db.executemany("INSERT INTO scope(id,root,generation,files,dirs,skipped,coverage,scanned_ms,elapsed_ms,logical) VALUES (?, ?,1,0,0,0,'complete',1,1,1)",((i,'owned'+str(i)) for i in range(1,4)))
    db.executemany('INSERT INTO directory(id,scope,relative,path_key) VALUES(?,?,?,?)',((i,i%3+1,'dir'+str(i),'dir'+str(i)) for i in range(1,64)))
    entries=[]
    for i in range(n):
        scope=1 if style=='dense' else 1+(i%3) if style!='foreign_prefix' else (2 if i<8192 else 1)
        if style=='late': ext='TXT' if i>n-35 else 'PNG'
        elif style=='absent':ext='PNG'
        elif style=='dense': ext='TXT'
        else: ext=r.choice(['TXT','MD','PNG','txt','Md',''])
        parent=next((x for x in range(1,64) if x%3+1==scope),0)
        if i%11==0:parent=(parent+1)%64
        if i%17==0:parent=9999
        # All rows are owned synthetic; sparse signed IDs and invalid join rows are intentional.
        eid=(i-n//3)*1001+7
        entries.append((eid,scope,parent,str(i),str(i),ext,i%13==0,i%1000,1,1,32,None))
    db.executemany('INSERT INTO entry VALUES(?,?,?,?,?,?,?,?,?,?,?,?)',entries)
    if index:db.execute('CREATE INDEX entry_parent_extension ON entry(scope,parent,extension)')
    return db

controls=0
for n in [0,1,17,4095,4096,8191,8192,8193,8210,16391]:
  for style in ['dense','late','absent','mixed','foreign_prefix']:
    for index in [False,True]:
      db=fixture(n,style,index)
      for scope in [1,2,3,4]:
        for files in [0,4095,4096,16391]:
          assert old(db,scope)==candidate(db,scope,files), (n,style,index,scope,files);controls+=1
      db.close()
print(json.dumps({'exact_raw_row_pairs':controls,'sqlite_version':sqlite3.sqlite_version}))
# Test worst-case sparse prefix on own indexed table. Separate process CPU not native device.
for style in ['dense','late','absent','foreign_prefix']:
  db=fixture(32768,style,True); assert old(db,1)==candidate(db,1,32768)
  b=[[],[]]
  for k in range(11):
    for arm in [0,1] if k%2==0 else [1,0]:
      t=time.process_time_ns()
      for _ in range(30):
        (old(db,1) if arm==0 else candidate(db,1,32768))
      b[arm].append((time.process_time_ns()-t)/30)
  print(json.dumps({'style':style,'input_rows':32768,'old_cpu_ns_median':statistics.median(b[0]),'candidate_cpu_ns_median':statistics.median(b[1]),'old_range':[min(b[0]),max(b[0])],'candidate_range':[min(b[1]),max(b[1])]}))
  db.close()
