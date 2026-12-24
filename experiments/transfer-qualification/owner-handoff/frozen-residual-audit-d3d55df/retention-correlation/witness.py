#!/usr/bin/env python3
"""Paired SQLite replay of actual Dev Context v4+ observation SQL.
Usage: python3 witness.py ORIGINAL_DEV_CONTEXT_RS CANDIDATE_DEV_CONTEXT_RS
No Git operations. All rows synthetic and in memory. Uses production schema,
unique-index, keyed/unkeyed INSERT, retention, and resume-query statements.
"""
import re
import sqlite3
import sys
import time
from pathlib import Path


class Observer:
    def __init__(self, path):
        source = Path(path).read_text()
        self.keyed = self.sql(source, 'INSERT OR IGNORE INTO observation(')
        self.unkeyed = self.sql(source, 'INSERT INTO observation(tree,session,component,revision,event) SELECT')
        self.trim = self.sql(source, 'WITH expired(id) AS MATERIALIZED (' if 'WITH expired(id) AS MATERIALIZED' in source else 'DELETE FROM observation WHERE id IN (')
        self.unmatched_keyed = self.sql(source, 'SELECT EXISTS(SELECT 1 FROM observation s WHERE')
        self.latest_unkeyed = self.sql(source, 'SELECT event FROM observation WHERE tree=?1 AND session=?2 AND component=?3 AND call_key IS NULL')
        self.db = sqlite3.connect(':memory:')
        self.db.executescript(self.sql(source, 'CREATE TABLE IF NOT EXISTS intent('))
        self.db.executescript(self.sql(source, 'ALTER TABLE observation ADD COLUMN call_key TEXT;'))

    @staticmethod
    def sql(source, prefix):
        start = source.index('"' + prefix) + 1
        end = source.index('"', start)
        return source[start:end]

    def record(self, event, key=None, tree='tree', session='session', component='bridge', revision='rev'):
        args = (tree, session, component, revision, event)
        with self.db:
            if key is not None:
                self.db.execute(self.keyed, (*args, key))
            else:
                self.db.execute(self.unkeyed, args)
            self.db.execute(self.trim)

    def unresolved(self, tree='tree', session='session', component='bridge'):
        pending = set()
        for op in ('mutation', 'build', 'test'):
            args = (tree, session, component, op+'-started', op+'-returned')
            last = self.db.execute(self.latest_unkeyed, args).fetchone()
            keyed, = self.db.execute(self.unmatched_keyed, args).fetchone()
            if keyed or (last and last[0].endswith('-started')):
                pending.add(op)
        return pending

    def flood(self, n, offset=0):
        for i in range(offset, offset+n):
            self.record('turn-ended', revision=f'ordinary-{i}')

    def rows(self, key):
        return self.db.execute('SELECT event FROM observation WHERE call_key=? ORDER BY id', (key,)).fetchall()

    def count(self):
        return self.db.execute('SELECT COUNT(*) FROM observation').fetchone()[0]


def suite(path):
    report = {}
    def check(name, actual, expected):
        report[name] = (actual == expected, actual, expected)

    a = Observer(path)
    a.record('build-returned','k')
    a.record('build-started','k')
    check('reordered before retention', a.unresolved(), set())
    a.flood(1023)
    check('reordered at cutoff', a.unresolved(), set())
    check('reordered pair removed once return leaves', a.rows('k'), [])
    a.flood(2, 1023)
    check('reordered remains resolved later', a.unresolved(), set())
    check('reordered capacity restored', a.count(), 1024)

    b = Observer(path)
    b.record('build-started','k')
    b.record('build-returned','k')
    b.flood(1023)
    check('normal order keeps latest return', b.rows('k'), [('build-returned',)])
    b.record('build-started','k')  # late duplicate after earlier start expired
    check('late duplicate after its start already pruned', b.unresolved(), set())
    b.flood(2, 1023)
    check('late duplicate pair removed with return', b.rows('k'), [])
    check('no second compaction resurrection', b.unresolved(), set())
    check('late duplicate capacity restored', b.count(), 1024)

    c = Observer(path)
    c.record('test-started','pending')
    c.record('build-started','pending')
    c.record('mutation-started','pending-other-session', session='other')
    c.record('mutation-returned','pending-other-session', session='session')
    c.record('test-returned','pending', component='mcp')
    c.record('test-returned','pending', tree='foreign')
    c.record('build-returned','pending')
    c.flood(1027)
    check('distinct event roles remain separate', c.unresolved(), {'test'})
    check('no cross-session correlation', c.unresolved(session='other'), {'mutation'})
    check('no cross-component/foreign-tree correlation', c.rows('pending'), [('test-started',)])
    c.record('test-returned','pending')
    check('ordinary true return clears pending', c.unresolved(), set())
    c.flood(1025, 1027)
    check('actual pending remains retained amid churn', c.unresolved(session='other'), {'mutation'})
    check('resolved rows bounded; 1 genuine pending extra', c.count(), 1025)

    d = Observer(path)
    d.record('test-returned')
    d.record('test-started')
    d.flood(1025)
    check('unkeyed chronology must not falsely correlate', d.unresolved(), {'test'})
    d.record('test-returned')
    check('unkeyed terminal resolves class', d.unresolved(), set())
    d.flood(1025, 1025)
    check('unkeyed compaction remains bounded', d.count(), 1024)
    e = Observer(path)
    e.record('test-started','only-pending')
    e.record('build-started','normal-pair')
    e.record('build-returned','normal-pair')
    e.record('build-returned','normal-pair')
    check('duplicate return still idempotent', e.rows('normal-pair'), [('build-started',), ('build-returned',)])
    e.flood(1023)
    check('normal pair does not change current pending', e.unresolved(), {'test'})
    return report


if __name__ == '__main__':
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    reports = []
    print('SQLite', sqlite3.sqlite_version)
    for tag, path in zip(('before', 'after'), sys.argv[1:]):
        begin = time.monotonic()
        result = suite(path)
        reports.append(result)
        print(f'{tag}: {sum(v[0] for v in result.values())}/{len(result)}; elapsed {time.monotonic()-begin:.3f}s (fixture, not product benchmark)')
        for name, (passed, actual, expected) in result.items():
            if not passed:
                print(f' FAIL {name}: observed={actual!r}, expected={expected!r}')
    assert reports[0].keys() == reports[1].keys()
    assert any(not row[0] for row in reports[0].values()), 'Counterexample did not reproduce'
    assert all(row[0] for row in reports[1].values()), 'Patch did not preserve the contract'
