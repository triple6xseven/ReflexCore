"""Contract for the public neural-campaign status command; no model or network required."""
from contextlib import closing
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile


def check_status(binary):
    campaign = "intent-repair-v2"
    with tempfile.TemporaryDirectory() as tmp:
        env = dict(os.environ, LOCALAPPDATA=tmp)
        root = Path(tmp) / "ReflexCore/neural-runtime"
        path = root / "campaign-v2.sqlite"

        def run():
            return subprocess.run([binary, "neural-campaign", "status"], env=env,
                                  capture_output=True, timeout=8)

        def status():
            result = run()
            result.check_returncode()
            return json.loads(result.stdout)

        # The very first status query must not initialize a new user profile.
        assert status() == {"campaign": campaign, "active": None, "provider": None, "charges": []}
        assert not root.exists(), "a status query created the ledger directory"

        # Older ledgers have reservations but not every newer receipt table.
        root.mkdir(parents=True)
        with closing(sqlite3.connect(path)) as writer:
            writer.executescript("""
                CREATE TABLE attempt(id INTEGER PRIMARY KEY, bucket TEXT NOT NULL DEFAULT 'outside',
                    campaign TEXT NOT NULL, profile TEXT NOT NULL, recipe TEXT NOT NULL,
                    status TEXT NOT NULL, seconds INTEGER NOT NULL, generations INTEGER NOT NULL,
                    updates INTEGER NOT NULL, microbatches INTEGER NOT NULL);
                INSERT INTO attempt VALUES(1,'fit_a','intent-repair-v2','p','r','ended',4,1,2,3);
                INSERT INTO attempt VALUES(2,'outside','local-provider','fixture:local','console','unknown',0,0,0,0);
            """)
            expected = {"campaign": campaign, "active": [2, "unknown"],
                        "provider": {"attempt": 2, "client": "console", "model": "fixture:local",
                                     "state": "unknown", "recovery_ticket": None},
                        "charges": [{"bucket": "fit_a", "attempts": 1, "charged_seconds": 4,
                                     "generations": 1, "charged_updates": 2, "charged_microbatches": 3}]}
            original = path.read_bytes()
            assert status() == expected
            assert path.read_bytes() == original, "a status query migrated or modified the database"
            assert writer.execute("PRAGMA journal_mode").fetchone()[0] == "delete"

            # A cooperating writer may hold a RESERVED lock. Readers must still
            # see only its last committed state, without trying to acquire a write lock.
            writer.execute("BEGIN IMMEDIATE")
            writer.execute("UPDATE attempt SET status='ended' WHERE id=2")
            assert status() == expected
            writer.rollback()

            # An actual matching completion receipt remains visible; status itself
            # does not consume, synthesize or otherwise act on that ticket.
            assert writer.execute("PRAGMA journal_mode=WAL").fetchone()[0] == "wal"
            ticket = "a" * 32
            writer.execute("CREATE TABLE console_completion(attempt INTEGER PRIMARY KEY, model TEXT, ticket TEXT)")
            writer.execute("INSERT INTO console_completion VALUES(2, 'fixture:local', ?)", (ticket,))
            writer.commit()
            expected["provider"]["recovery_ticket"] = ticket
            assert status() == expected
            assert status() == expected

        # A present but invalid ledger is not equivalent to an absent ledger.
        path.write_bytes(b"not a sqlite database")
        failed = run()
        assert failed.returncode != 0 and not failed.stdout.strip()
        assert path.read_bytes() == b"not a sqlite database"


if __name__ == "__main__":
    check_status(Path(sys.argv[1]).resolve(strict=True))
